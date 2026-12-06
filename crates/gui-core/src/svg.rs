//! SVG icons: a small SVG subset parsed once, rasterized on demand into a white alpha mask
//! (`Image`) that the renderer tints with any color. That is how line-icon sets such as Lucide
//! work: draw them with `currentColor`, color them from the style.
//!
//! Supported: `svg` (viewBox, width, height), `g` (inherited presentation attributes), `path`
//! (all commands incl. arcs), `rect` (rx/ry), `circle`, `ellipse`, `line`, `polyline`,
//! `polygon`; `fill`, `stroke`, `stroke-width`, `fill-rule`, `fill-opacity`, `stroke-opacity`,
//! `opacity`, `stroke-dasharray`. Colors are ignored (an icon is a mask): `none` turns a paint
//! off, anything else (`currentColor`, `#000`, `url(#g)`) paints solid.
//! Also: `transform` (matrix / translate / scale / rotate / skewX / skewY, on any element),
//! `<use>` of any element or `<symbol>` with an id (x / y, nested transforms), and linear /
//! radial gradients as *alpha ramps*: a gradient fill or stroke fades the mask by its
//! `stop-opacity` (stop colors are ignored like every color).
//! Not supported (skipped): masks, clip paths, text, CSS `style`; stroke joins and caps are
//! always round.

use crate::Image;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug)]
enum Seg {
    M(f32, f32),
    L(f32, f32),
    C(f32, f32, f32, f32, f32, f32),
    Z,
}

#[derive(Clone, Debug)]
struct Shape {
    path: Vec<Seg>,
    /// gradient alpha ramps (`fill="url(#g)"`) and what they need to be placed
    fill_grad: Option<Arc<Grad>>,
    stroke_grad: Option<Arc<Grad>>,
    /// the shape's transform and bounding box (user space), for gradient placement
    xf: Affine,
    bbox: [f32; 4],
    fill: bool,
    even_odd: bool,
    fill_opacity: f32,
    stroke: bool,
    stroke_width: f32,
    stroke_opacity: f32,
    dash: Vec<f32>,
}

struct Parsed {
    /// viewBox: x, y, w, h
    vb: [f32; 4],
    /// the size the file asks for (width/height, else the viewBox), in px
    size: (f32, f32),
    shapes: Vec<Shape>,
}

/// `[a, b, c, d, e, f]`: x' = a x + c y + e, y' = b x + d y + f (the SVG matrix order).
type Affine = [f32; 6];
const IDENTITY: Affine = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `a` then `b` applied after it: the transform of a child inside a parent is `mul(parent, own)`.
fn mul(a: &Affine, b: &Affine) -> Affine {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

fn apply_xf(m: &Affine, x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// A `transform="..."` list, applied left to right as written.
fn parse_transform(v: &str) -> Affine {
    let mut out = IDENTITY;
    let mut rest = v;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().trim_start_matches(',').trim();
        let Some(close) = rest[open..].find(')') else {
            break;
        };
        let args: Vec<f32> = rest[open + 1..open + close]
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse().ok())
            .collect();
        rest = &rest[open + close + 1..];
        let a = |i: usize| args.get(i).copied();
        let t: Affine = match (name, args.len()) {
            ("matrix", 6) => [args[0], args[1], args[2], args[3], args[4], args[5]],
            ("translate", 1 | 2) => [1.0, 0.0, 0.0, 1.0, args[0], a(1).unwrap_or(0.0)],
            ("scale", 1 | 2) => [args[0], 0.0, 0.0, a(1).unwrap_or(args[0]), 0.0, 0.0],
            ("rotate", 1 | 3) => {
                let (s, c) = args[0].to_radians().sin_cos();
                let (cx, cy) = (a(1).unwrap_or(0.0), a(2).unwrap_or(0.0));
                // translate(c) rotate translate(-c)
                [c, s, -s, c, cx - c * cx + s * cy, cy - s * cx - c * cy]
            }
            ("skewX", 1) => [1.0, 0.0, args[0].to_radians().tan(), 1.0, 0.0, 0.0],
            ("skewY", 1) => [1.0, args[0].to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
            _ => continue,
        };
        out = mul(&out, &t);
    }
    out
}

/// An alpha ramp: the opacity of a gradient's stops along its axis.
#[derive(Debug)]
struct Grad {
    radial: bool,
    /// linear: x1 y1 x2 y2; radial: cx cy r (unused)
    geom: [f32; 4],
    /// coordinates are fractions of the shape's bounding box (the default)
    bbox_units: bool,
    xf: Affine,
    /// (offset, alpha), sorted
    stops: Vec<(f32, f32)>,
}

impl Grad {
    fn alpha(&self, t: f32) -> f32 {
        let (first, last) = (self.stops.first(), self.stops.last());
        let (Some(f), Some(l)) = (first, last) else {
            return 1.0;
        };
        if t <= f.0 {
            return f.1;
        }
        if t >= l.0 {
            return l.1;
        }
        for w in self.stops.windows(2) {
            if t <= w[1].0 {
                let span = (w[1].0 - w[0].0).max(1e-6);
                return w[0].1 + (w[1].1 - w[0].1) * (t - w[0].0) / span;
            }
        }
        l.1
    }
}

type RasterCache = Mutex<HashMap<(u32, u32, i32), Image>>;

/// A parsed SVG. Cheap to clone (shared); rasterized sizes are cached inside.
#[derive(Clone)]
pub struct Icon {
    parsed: Arc<Parsed>,
    cache: Arc<RasterCache>,
}

impl std::fmt::Debug for Icon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Icon {}x{} ({} shapes)",
            self.parsed.size.0,
            self.parsed.size.1,
            self.parsed.shapes.len()
        )
    }
}

/// Rotation is quantized to this many degrees when rasterized (a spinner cycles through
/// 360 / STEP cached frames).
const ROTATE_STEP: f32 = 5.0;

impl Icon {
    /// Parse SVG text.
    pub fn from_svg(svg: &str) -> Result<Icon, String> {
        let parsed = parse(svg)?;
        Ok(Icon {
            parsed: Arc::new(parsed),
            cache: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    /// The size the file declares (`width`/`height`, else the viewBox), in logical px.
    pub fn size(&self) -> (f32, f32) {
        self.parsed.size
    }

    /// The icon as a white alpha mask of `w` x `h` device pixels, rotated by `rotate_deg`
    /// around its center (rounded to 5 degrees). Cached per size and rotation.
    pub fn raster(&self, w: u32, h: u32, rotate_deg: f32) -> Image {
        let (w, h) = (w.clamp(1, 2048), h.clamp(1, 2048));
        let step = (rotate_deg / ROTATE_STEP).round() as i32;
        let step = step.rem_euclid((360.0 / ROTATE_STEP) as i32);
        let key = (w, h, step);
        if let Some(img) = self.cache.lock().unwrap().get(&key) {
            return img.clone();
        }
        let rgba = render(&self.parsed, w, h, step as f32 * ROTATE_STEP);
        let img = Image::from_rgba(w, h, rgba).expect("sized buffer");
        let mut cache = self.cache.lock().unwrap();
        if cache.len() >= 192 {
            cache.clear(); // sizes change with the window scale / animated sizes: stay bounded
        }
        cache.insert(key, img.clone());
        img
    }
}

// ------------------------------------------------------------------ registry

thread_local! {
    static STATIC: std::cell::RefCell<HashMap<(usize, usize), Icon>> = Default::default();
    static NAMED: std::cell::RefCell<HashMap<String, Icon>> = Default::default();
}

/// Parse a `&'static str` SVG once and reuse it on every call (safe to call from `view()`):
/// `icon_svg(include_str!("house.svg"))`. A file that fails to parse is reported on stderr
/// and gives an icon that draws nothing.
pub fn icon_svg(svg: &'static str) -> Icon {
    let key = (svg.as_ptr() as usize, svg.len());
    if let Some(i) = STATIC.with(|m| m.borrow().get(&key).cloned()) {
        return i;
    }
    let icon = Icon::from_svg(svg).unwrap_or_else(|e| {
        eprintln!("gui: bad SVG icon: {e}");
        Icon::from_svg("<svg viewBox=\"0 0 24 24\"/>").expect("empty icon parses")
    });
    STATIC.with(|m| m.borrow_mut().insert(key, icon.clone()));
    icon
}

/// Add an icon to the bundle under `name` (replaces a previous one): do it once at startup,
/// then use `icon_named(name)`.
pub fn register_icon(name: impl Into<String>, svg: &str) -> Result<(), String> {
    let icon = Icon::from_svg(svg)?;
    NAMED.with(|m| m.borrow_mut().insert(name.into(), icon));
    Ok(())
}

/// An icon registered with `register_icon`.
pub fn icon_named(name: &str) -> Option<Icon> {
    NAMED.with(|m| m.borrow().get(name).cloned())
}

// ------------------------------------------------------------------ parsing

#[derive(Clone)]
struct Style {
    fill: bool,
    stroke: bool,
    stroke_width: f32,
    even_odd: bool,
    fill_opacity: f32,
    stroke_opacity: f32,
    opacity: f32,
    dash: Vec<f32>,
    xf: Affine,
    /// `url(#id)` paints (the mask uses the gradient's alpha ramp)
    fill_ref: Option<String>,
    stroke_ref: Option<String>,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            fill: true,
            stroke: false,
            stroke_width: 1.0,
            even_odd: false,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            opacity: 1.0,
            dash: Vec::new(),
            xf: IDENTITY,
            fill_ref: None,
            stroke_ref: None,
        }
    }
}

fn url_ref(v: &str) -> Option<String> {
    let r = v.strip_prefix("url(")?;
    let r = r[..r.find(')')?].trim().trim_matches(['"', '\'']);
    Some(r.strip_prefix('#')?.to_string())
}

impl Style {
    fn apply(&mut self, k: &str, v: &str) {
        let v = v.trim();
        let paint = |v: &str| !matches!(v, "none" | "transparent");
        let num = |v: &str| v.trim_end_matches("px").trim().parse::<f32>().ok();
        match k {
            "fill" => {
                self.fill = paint(v);
                self.fill_ref = url_ref(v);
            }
            "stroke" => {
                self.stroke = paint(v);
                self.stroke_ref = url_ref(v);
            }
            "transform" => self.xf = mul(&self.xf, &parse_transform(v)),
            "stroke-width" => {
                if let Some(n) = num(v) {
                    self.stroke_width = n.max(0.0)
                }
            }
            "fill-rule" => self.even_odd = v == "evenodd",
            "fill-opacity" => self.fill_opacity = num(v).unwrap_or(1.0).clamp(0.0, 1.0),
            "stroke-opacity" => self.stroke_opacity = num(v).unwrap_or(1.0).clamp(0.0, 1.0),
            "opacity" => self.opacity = num(v).unwrap_or(1.0).clamp(0.0, 1.0),
            "stroke-dasharray" => {
                let d: Vec<f32> = v
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| s.parse().ok())
                    .collect();
                self.dash = if d.iter().all(|&x| x >= 0.0) && d.iter().sum::<f32>() > 0.0 {
                    d
                } else {
                    Vec::new()
                };
            }
            _ => {}
        }
    }
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn fattr(attrs: &[(String, String)], name: &str) -> f32 {
    attr(attrs, name)
        .and_then(|v| v.trim_end_matches("px").trim().parse().ok())
        .unwrap_or(0.0)
}

fn parse_attrs(s: &str) -> Vec<(String, String)> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let ks = i;
        while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() && b[i] != b'/' {
            i += 1;
        }
        let key = s[ks..i].to_string();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                out.push((key, s[vs..i.min(b.len())].to_string()));
                i += 1;
            }
        } else if !key.is_empty() {
            out.push((key, String::new()));
        }
    }
    out
}

/// The tag starting at `svg[i]` (a '<' that is not a comment / declaration): its inside (without
/// the angle brackets) and the index after it. Quoted '>' do not end it.
fn tag_at(svg: &str, i: usize) -> Result<(&str, usize), String> {
    let rest = &svg[i..];
    let tb = rest.as_bytes();
    let mut j = 1;
    let mut quote = 0u8;
    while j < tb.len() {
        let c = tb[j];
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == b'"' || c == b'\'' {
            quote = c;
        } else if c == b'>' {
            break;
        }
        j += 1;
    }
    if j >= tb.len() {
        return Err("unterminated tag".into());
    }
    Ok((&rest[1..j], i + j + 1))
}

/// Skip a comment / declaration / processing instruction at `svg[i]`; None if there is none.
fn skip_misc(svg: &str, i: usize) -> Option<usize> {
    let rest = &svg[i..];
    if rest.starts_with("<!--") {
        Some(i + rest.find("-->").map_or(rest.len(), |e| e + 3))
    } else if rest.starts_with("<?") || rest.starts_with("<!") {
        Some(i + rest.find('>').map_or(rest.len(), |e| e + 1))
    } else {
        None
    }
}

fn split_tag(tag: &str) -> (&str, Vec<(String, String)>, bool) {
    let name_end = tag
        .find(|c: char| c.is_whitespace() || c == '/')
        .unwrap_or(tag.len());
    (
        &tag[..name_end],
        parse_attrs(&tag[name_end..]),
        tag.ends_with('/'),
    )
}

/// End index of the element opened by the tag that ended at `after` (including its close tag).
fn element_end(svg: &str, name: &str, after: usize) -> usize {
    let mut depth = 1;
    let mut i = after;
    while let Some(rel) = svg[i..].find('<') {
        i += rel;
        if let Some(n) = skip_misc(svg, i) {
            i = n;
            continue;
        }
        let Ok((tag, next)) = tag_at(svg, i) else {
            break;
        };
        i = next;
        if let Some(close) = tag.strip_prefix('/') {
            if close.trim() == name {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
        } else {
            let (n, _, self_closing) = split_tag(tag);
            if n == name && !self_closing {
                depth += 1;
            }
        }
    }
    svg.len()
}

/// Everything `<use>` and gradient paints refer to by id, found before drawing starts (a
/// reference may come before its definition).
#[derive(Default)]
struct Defs {
    /// element id -> its source range
    elements: HashMap<String, (usize, usize)>,
    grads: HashMap<String, Arc<Grad>>,
}

fn collect_defs(svg: &str) -> Defs {
    let mut d = Defs::default();
    let mut raw: HashMap<String, (bool, Vec<(String, String)>, Vec<(f32, f32)>)> = HashMap::new();
    let mut i = 0;
    while let Some(rel) = svg[i..].find('<') {
        i += rel;
        if let Some(n) = skip_misc(svg, i) {
            i = n;
            continue;
        }
        let Ok((tag, next)) = tag_at(svg, i) else {
            break;
        };
        let start = i;
        i = next;
        if tag.starts_with('/') {
            continue;
        }
        let (name, attrs, self_closing) = split_tag(tag);
        let id = attr(&attrs, "id").map(str::to_string);
        if matches!(name, "linearGradient" | "radialGradient") {
            let end = if self_closing {
                i
            } else {
                element_end(svg, name, i)
            };
            let mut stops = Vec::new();
            let mut k = i;
            while k < end {
                let Some(rel) = svg[k..end].find('<') else {
                    break;
                };
                k += rel;
                if let Some(n) = skip_misc(svg, k) {
                    k = n;
                    continue;
                }
                let Ok((t, n)) = tag_at(svg, k) else { break };
                k = n;
                let (sn, sa, _) = split_tag(t);
                if sn == "stop" {
                    let mut off = attr(&sa, "offset").unwrap_or("0").trim().to_string();
                    let pct = off.ends_with('%');
                    if pct {
                        off.pop();
                    }
                    let off: f32 = off.parse().unwrap_or(0.0);
                    let off = if pct { off / 100.0 } else { off };
                    let mut op = attr(&sa, "stop-opacity")
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(1.0f32);
                    if let Some(st) = attr(&sa, "style") {
                        for kv in st.split(';') {
                            if let Some(("stop-opacity", v)) =
                                kv.split_once(':').map(|(a, b)| (a.trim(), b.trim()))
                            {
                                op = v.parse().unwrap_or(op);
                            }
                        }
                    }
                    stops.push((off.clamp(0.0, 1.0), op.clamp(0.0, 1.0)));
                }
            }
            if let Some(id) = id {
                raw.insert(id, (name == "radialGradient", attrs, stops));
            }
            i = end;
            continue;
        }
        if let Some(id) = id {
            let end = if self_closing {
                i
            } else {
                element_end(svg, name, i)
            };
            d.elements.insert(id, (start, end));
        }
    }
    // resolve: stops inherited through href, attributes with their defaults
    for (id, (radial, attrs, stops)) in &raw {
        let mut stops = stops.clone();
        let mut hops = 0;
        let mut cur = attr(attrs, "href").or_else(|| attr(attrs, "xlink:href"));
        while stops.is_empty() && hops < 8 {
            let Some(r) = cur.and_then(|h| h.strip_prefix('#')) else {
                break;
            };
            let Some((_, a2, s2)) = raw.get(r) else { break };
            stops = s2.clone();
            cur = attr(a2, "href").or_else(|| attr(a2, "xlink:href"));
            hops += 1;
        }
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let frac = |name: &str, default: f32| -> f32 {
            attr(attrs, name).map_or(default, |v| {
                let v = v.trim();
                match v.strip_suffix('%') {
                    Some(p) => p.parse::<f32>().unwrap_or(default * 100.0) / 100.0,
                    None => v.parse().unwrap_or(default),
                }
            })
        };
        let bbox_units = attr(attrs, "gradientUnits") != Some("userSpaceOnUse");
        let geom = if *radial {
            [frac("cx", 0.5), frac("cy", 0.5), frac("r", 0.5), 0.0]
        } else {
            [
                frac("x1", 0.0),
                frac("y1", 0.0),
                frac("x2", 1.0),
                frac("y2", 0.0),
            ]
        };
        d.grads.insert(
            id.clone(),
            Arc::new(Grad {
                radial: *radial,
                geom,
                bbox_units,
                xf: attr(attrs, "gradientTransform").map_or(IDENTITY, parse_transform),
                stops,
            }),
        );
    }
    d
}

struct Walk<'a> {
    full: &'a str,
    defs: Defs,
    vb: Option<[f32; 4]>,
    size: Option<(f32, f32)>,
    shapes: Vec<Shape>,
    stack: Vec<Style>,
    saw_svg: bool,
    /// nesting of `<use>` being expanded (limits cycles)
    use_depth: u32,
}

fn parse(svg: &str) -> Result<Parsed, String> {
    let mut w = Walk {
        full: svg,
        defs: collect_defs(svg),
        vb: None,
        size: None,
        shapes: Vec::new(),
        stack: vec![Style::default()],
        saw_svg: false,
        use_depth: 0,
    };
    w.walk(0, svg.len())?;
    if !w.saw_svg {
        return Err("no <svg> element".into());
    }
    let (vb, size) = match (w.vb, w.size) {
        (Some(v), Some(s)) => (v, s),
        (Some(v), None) => (v, (v[2], v[3])),
        (None, Some(s)) => ([0.0, 0.0, s.0, s.1], s),
        (None, None) => return Err("svg has neither viewBox nor width/height".into()),
    };
    Ok(Parsed {
        vb,
        size,
        shapes: w.shapes,
    })
}

fn bounds(path: &[Seg]) -> [f32; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut add = |x: f32, y: f32| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    };
    for s in path {
        match *s {
            Seg::M(x, y) | Seg::L(x, y) => add(x, y),
            Seg::C(a, b, c, d, e, f) => {
                add(a, b);
                add(c, d);
                add(e, f);
            }
            Seg::Z => {}
        }
    }
    if x0 > x1 {
        return [0.0; 4];
    }
    [x0, y0, x1 - x0, y1 - y0]
}

impl Walk<'_> {
    /// Interpret the elements in `full[from..to]`.
    fn walk(&mut self, from: usize, to: usize) -> Result<(), String> {
        let svg = &self.full[..to];
        let mut i = from;
        while let Some(rel) = svg[i..].find('<') {
            i += rel;
            if let Some(n) = skip_misc(svg, i) {
                i = n;
                continue;
            }
            let (tag, next) = tag_at(svg, i)?;
            i = next;
            if let Some(name) = tag.strip_prefix('/') {
                if matches!(name.trim(), "g" | "svg" | "symbol") && self.stack.len() > 1 {
                    self.stack.pop();
                }
                continue;
            }
            let (name, attrs, self_closing) = split_tag(tag);
            let in_use = self.use_depth > 0;

            // definitions: not drawn where they stand (only `<use>` draws them)
            let hidden = matches!(
                name,
                "defs"
                    | "clipPath"
                    | "mask"
                    | "linearGradient"
                    | "radialGradient"
                    | "pattern"
                    | "style"
                    | "title"
                    | "desc"
                    | "metadata"
            ) || (name == "symbol" && !in_use);
            if hidden {
                if !self_closing {
                    i = element_end(svg, name, i);
                }
                continue;
            }

            let mut st = self.stack.last().cloned().unwrap_or_default();
            for (k, v) in &attrs {
                st.apply(k, v);
            }
            match name {
                "svg" | "g" | "symbol" => {
                    if name == "svg" && !self.saw_svg {
                        self.saw_svg = true;
                        if let Some(v) = attr(&attrs, "viewBox") {
                            let n: Vec<f32> = v
                                .split(|c: char| c == ',' || c.is_whitespace())
                                .filter(|s| !s.is_empty())
                                .filter_map(|s| s.parse().ok())
                                .collect();
                            if n.len() == 4 && n[2] > 0.0 && n[3] > 0.0 {
                                self.vb = Some([n[0], n[1], n[2], n[3]]);
                            }
                        }
                        let (w, h) = (fattr(&attrs, "width"), fattr(&attrs, "height"));
                        if w > 0.0 && h > 0.0 {
                            self.size = Some((w, h));
                        }
                    }
                    if !self_closing {
                        self.stack.push(st);
                    }
                }
                "use" => {
                    let target = attr(&attrs, "href")
                        .or_else(|| attr(&attrs, "xlink:href"))
                        .and_then(|h| h.strip_prefix('#'));
                    let range = target.and_then(|t| self.defs.elements.get(t).copied());
                    if let (Some((a, b)), true) = (range, self.use_depth < 8) {
                        let t = [1.0, 0.0, 0.0, 1.0, fattr(&attrs, "x"), fattr(&attrs, "y")];
                        st.xf = mul(&st.xf, &t);
                        let saved = std::mem::replace(&mut self.stack, vec![st]);
                        self.use_depth += 1;
                        let r = self.walk(a, b);
                        self.use_depth -= 1;
                        self.stack = saved;
                        r?;
                    }
                }
                _ => {
                    let d = match name {
                        "path" => attr(&attrs, "d").unwrap_or("").to_string(),
                        "rect" => rect_path(&attrs),
                        "circle" => {
                            let r = fattr(&attrs, "r");
                            ellipse_path(fattr(&attrs, "cx"), fattr(&attrs, "cy"), r, r)
                        }
                        "ellipse" => ellipse_path(
                            fattr(&attrs, "cx"),
                            fattr(&attrs, "cy"),
                            fattr(&attrs, "rx"),
                            fattr(&attrs, "ry"),
                        ),
                        "line" => format!(
                            "M{} {}L{} {}",
                            fattr(&attrs, "x1"),
                            fattr(&attrs, "y1"),
                            fattr(&attrs, "x2"),
                            fattr(&attrs, "y2")
                        ),
                        "polyline" | "polygon" => {
                            let pts = attr(&attrs, "points").unwrap_or("");
                            let n: Vec<&str> = pts
                                .split(|c: char| c == ',' || c.is_whitespace())
                                .filter(|s| !s.is_empty())
                                .collect();
                            let mut s = String::new();
                            for (k, p) in n.chunks_exact(2).enumerate() {
                                s.push_str(if k == 0 { "M" } else { "L" });
                                s.push_str(&format!("{} {}", p[0], p[1]));
                            }
                            if name == "polygon" {
                                s.push('Z');
                            }
                            s
                        }
                        _ => continue,
                    };
                    if d.is_empty() {
                        continue;
                    }
                    let path = parse_path(&d)?;
                    if path.is_empty() || !(st.fill || st.stroke) || st.opacity <= 0.0 {
                        continue;
                    }
                    // the path stays in its own user space (gradients are placed there); the
                    // transform is applied at render time, before the viewBox mapping
                    let bbox = bounds(&path);
                    let det = (st.xf[0] * st.xf[3] - st.xf[1] * st.xf[2]).abs().sqrt();
                    let lin = if det > 0.0 { det } else { 1.0 };
                    let grad = |r: &Option<String>| {
                        r.as_ref().and_then(|id| self.defs.grads.get(id).cloned())
                    };
                    self.shapes.push(Shape {
                        path,
                        fill_grad: grad(&st.fill_ref),
                        stroke_grad: grad(&st.stroke_ref),
                        xf: st.xf,
                        bbox,
                        fill: st.fill,
                        even_odd: st.even_odd,
                        fill_opacity: st.fill_opacity * st.opacity,
                        stroke: st.stroke && st.stroke_width > 0.0,
                        stroke_width: st.stroke_width * lin,
                        stroke_opacity: st.stroke_opacity * st.opacity,
                        dash: st.dash.iter().map(|d| d * lin).collect(),
                    });
                }
            }
        }
        Ok(())
    }
}

fn rect_path(a: &[(String, String)]) -> String {
    let (x, y, w, h) = (
        fattr(a, "x"),
        fattr(a, "y"),
        fattr(a, "width"),
        fattr(a, "height"),
    );
    if w <= 0.0 || h <= 0.0 {
        return String::new();
    }
    let (mut rx, mut ry) = (fattr(a, "rx"), fattr(a, "ry"));
    if attr(a, "rx").is_none() {
        rx = ry;
    }
    if attr(a, "ry").is_none() {
        ry = rx;
    }
    let (rx, ry) = (rx.clamp(0.0, w / 2.0), ry.clamp(0.0, h / 2.0));
    if rx <= 0.0 || ry <= 0.0 {
        return format!("M{x} {y}H{}V{}H{x}Z", x + w, y + h);
    }
    format!(
        "M{} {y}H{}A{rx} {ry} 0 0 1 {} {}V{}A{rx} {ry} 0 0 1 {} {}H{}A{rx} {ry} 0 0 1 {x} {}V{}A{rx} {ry} 0 0 1 {} {y}Z",
        x + rx,
        x + w - rx,
        x + w,
        y + ry,
        y + h - ry,
        x + w - rx,
        y + h,
        x + rx,
        y + h - ry,
        y + ry,
        x + rx,
    )
}

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> String {
    if rx <= 0.0 || ry <= 0.0 {
        return String::new();
    }
    format!(
        "M{} {cy}A{rx} {ry} 0 1 0 {} {cy}A{rx} {ry} 0 1 0 {} {cy}Z",
        cx - rx,
        cx + rx,
        cx - rx
    )
}

struct Cursor<'a> {
    b: &'a [u8],
    i: usize,
}

impl Cursor<'_> {
    fn skip(&mut self) {
        while self.i < self.b.len()
            && (self.b[self.i].is_ascii_whitespace() || self.b[self.i] == b',')
        {
            self.i += 1;
        }
    }
    fn eof(&mut self) -> bool {
        self.skip();
        self.i >= self.b.len()
    }
    fn number(&mut self) -> Option<f32> {
        self.skip();
        let s = self.i;
        let b = self.b;
        let mut i = s;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let mut digits = false;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits = true;
        }
        if i < b.len() && b[i] == b'.' {
            i += 1;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
                digits = true;
            }
        }
        if !digits {
            return None;
        }
        if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
            let mut k = i + 1;
            if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
                k += 1;
            }
            if k < b.len() && b[k].is_ascii_digit() {
                while k < b.len() && b[k].is_ascii_digit() {
                    k += 1;
                }
                i = k;
            }
        }
        self.i = i;
        std::str::from_utf8(&b[s..i]).ok()?.parse().ok()
    }
    /// arc flags are single characters and may be glued to what follows ("0 01-1 1")
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        match self.b.get(self.i) {
            Some(b'0') => {
                self.i += 1;
                Some(false)
            }
            Some(b'1') => {
                self.i += 1;
                Some(true)
            }
            _ => None,
        }
    }
}

fn parse_path(d: &str) -> Result<Vec<Seg>, String> {
    let mut p = Cursor {
        b: d.as_bytes(),
        i: 0,
    };
    let mut out = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let mut last_c: Option<(f32, f32)> = None;
    let mut last_q: Option<(f32, f32)> = None;
    let mut cmd = 0u8;
    let bad = || format!("bad path data: {d:?}");
    while !p.eof() {
        let c = p.b[p.i];
        if c.is_ascii_alphabetic() {
            cmd = c;
            p.i += 1;
            if cmd == b'z' || cmd == b'Z' {
                out.push(Seg::Z);
                x = sx;
                y = sy;
                last_c = None;
                last_q = None;
                continue;
            }
        } else if cmd == 0 || cmd == b'z' || cmd == b'Z' {
            return Err(bad());
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        let mut n = || p.number().ok_or_else(bad);
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (nx, ny) = (n()? + ox, n()? + oy);
                out.push(Seg::M(nx, ny));
                (x, y, sx, sy) = (nx, ny, nx, ny);
                cmd = if rel { b'l' } else { b'L' };
                last_c = None;
                last_q = None;
            }
            b'L' => {
                let (nx, ny) = (n()? + ox, n()? + oy);
                out.push(Seg::L(nx, ny));
                (x, y) = (nx, ny);
                last_c = None;
                last_q = None;
            }
            b'H' => {
                let nx = n()? + ox;
                out.push(Seg::L(nx, y));
                x = nx;
                last_c = None;
                last_q = None;
            }
            b'V' => {
                let ny = n()? + oy;
                out.push(Seg::L(x, ny));
                y = ny;
                last_c = None;
                last_q = None;
            }
            b'C' => {
                let (x1, y1, x2, y2, nx, ny) = (
                    n()? + ox,
                    n()? + oy,
                    n()? + ox,
                    n()? + oy,
                    n()? + ox,
                    n()? + oy,
                );
                out.push(Seg::C(x1, y1, x2, y2, nx, ny));
                last_c = Some((x2, y2));
                last_q = None;
                (x, y) = (nx, ny);
            }
            b'S' => {
                let (x2, y2, nx, ny) = (n()? + ox, n()? + oy, n()? + ox, n()? + oy);
                let (x1, y1) = last_c.map_or((x, y), |(cx, cy)| (2.0 * x - cx, 2.0 * y - cy));
                out.push(Seg::C(x1, y1, x2, y2, nx, ny));
                last_c = Some((x2, y2));
                last_q = None;
                (x, y) = (nx, ny);
            }
            b'Q' | b'T' => {
                let (qx, qy) = if cmd.to_ascii_uppercase() == b'Q' {
                    (n()? + ox, n()? + oy)
                } else {
                    last_q.map_or((x, y), |(cx, cy)| (2.0 * x - cx, 2.0 * y - cy))
                };
                let (nx, ny) = (n()? + ox, n()? + oy);
                out.push(Seg::C(
                    x + 2.0 / 3.0 * (qx - x),
                    y + 2.0 / 3.0 * (qy - y),
                    nx + 2.0 / 3.0 * (qx - nx),
                    ny + 2.0 / 3.0 * (qy - ny),
                    nx,
                    ny,
                ));
                last_q = Some((qx, qy));
                last_c = None;
                (x, y) = (nx, ny);
            }
            b'A' => {
                let (rx, ry, rot) = (n()?, n()?, n()?);
                drop(n);
                let large = p.flag().ok_or_else(bad)?;
                let sweep = p.flag().ok_or_else(bad)?;
                let (nx, ny) = (
                    p.number().ok_or_else(bad)? + ox,
                    p.number().ok_or_else(bad)? + oy,
                );
                arc(&mut out, x, y, rx, ry, rot, large, sweep, nx, ny);
                (x, y) = (nx, ny);
                last_c = None;
                last_q = None;
            }
            _ => return Err(bad()),
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn arc(
    out: &mut Vec<Seg>,
    x0: f32,
    y0: f32,
    rx: f32,
    ry: f32,
    rot_deg: f32,
    large: bool,
    sweep: bool,
    x: f32,
    y: f32,
) {
    if x0 == x && y0 == y {
        return;
    }
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 {
        out.push(Seg::L(x, y));
        return;
    }
    let phi = rot_deg.to_radians();
    let (sp, cp) = phi.sin_cos();
    let (dx2, dy2) = ((x0 - x) / 2.0, (y0 - y) / 2.0);
    let (x1p, y1p) = (cp * dx2 + sp * dy2, -sp * dx2 + cp * dy2);
    let lambda = (x1p / rx).powi(2) + (y1p / ry).powi(2);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let coef = sign * (num / den).max(0.0).sqrt();
    let (cxp, cyp) = (coef * rx * y1p / ry, -coef * ry * x1p / rx);
    let cx = cp * cxp - sp * cyp + (x0 + x) / 2.0;
    let cy = sp * cxp + cp * cyp + (y0 + y) / 2.0;
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let (ux, uy) = ((x1p - cxp) / rx, (y1p - cyp) / ry);
    let (vx, vy) = ((-x1p - cxp) / rx, (-y1p - cyp) / ry);
    let theta = ang(1.0, 0.0, ux, uy);
    let mut dtheta = ang(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= std::f32::consts::TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += std::f32::consts::TAU;
    }
    let n = (dtheta.abs() / std::f32::consts::FRAC_PI_2 - 1e-4)
        .ceil()
        .max(1.0) as usize;
    let delta = dtheta / n as f32;
    let t = 4.0 / 3.0 * (delta / 4.0).tan();
    let map = |ux: f32, uy: f32| {
        (
            cx + rx * ux * cp - ry * uy * sp,
            cy + rx * ux * sp + ry * uy * cp,
        )
    };
    for k in 0..n {
        let a1 = theta + k as f32 * delta;
        let a2 = a1 + delta;
        let (s1, c1) = a1.sin_cos();
        let (s2, c2) = a2.sin_cos();
        let p1 = map(c1 - t * s1, s1 + t * c1);
        let p2 = map(c2 + t * s2, s2 - t * c2);
        let p3 = if k + 1 == n { (x, y) } else { map(c2, s2) };
        out.push(Seg::C(p1.0, p1.1, p2.0, p2.1, p3.0, p3.1));
    }
}

// ------------------------------------------------------------------ rasterizing

struct Poly {
    pts: Vec<(f32, f32)>,
    closed: bool,
}

/// Path in device px (after the viewBox transform and rotation), curves flattened.
fn flatten(path: &[Seg], map: &impl Fn(f32, f32) -> (f32, f32)) -> Vec<Poly> {
    let mut polys: Vec<Poly> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    let mut start = (0.0, 0.0);
    let flush = |cur: &mut Vec<(f32, f32)>, closed: bool, polys: &mut Vec<Poly>| {
        if cur.len() > 1 {
            polys.push(Poly {
                pts: std::mem::take(cur),
                closed,
            });
        } else {
            cur.clear();
        }
    };
    for s in path {
        match *s {
            Seg::M(x, y) => {
                flush(&mut cur, false, &mut polys);
                start = map(x, y);
                cur.push(start);
            }
            Seg::L(x, y) => {
                if cur.is_empty() {
                    cur.push(start);
                }
                cur.push(map(x, y));
            }
            Seg::C(x1, y1, x2, y2, x, y) => {
                if cur.is_empty() {
                    cur.push(start);
                }
                let p0 = *cur.last().unwrap();
                let (p1, p2, p3) = (map(x1, y1), map(x2, y2), map(x, y));
                let d = |a: (f32, f32), b: (f32, f32)| {
                    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
                };
                let len = d(p0, p1) + d(p1, p2) + d(p2, p3);
                let n = ((len / 1.5).ceil() as usize).clamp(4, 64);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    let (a, b, c, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    cur.push((
                        a * p0.0 + b * p1.0 + c * p2.0 + e * p3.0,
                        a * p0.1 + b * p1.1 + c * p2.1 + e * p3.1,
                    ));
                }
            }
            Seg::Z => {
                let first = cur.first().copied();
                flush(&mut cur, true, &mut polys);
                if let Some(f) = first {
                    start = f;
                }
            }
        }
    }
    flush(&mut cur, false, &mut polys);
    polys
}

fn dash(polys: Vec<Poly>, pattern: &[f32], scale: f32) -> Vec<Poly> {
    let pat: Vec<f32> = if pattern.len() % 2 == 1 {
        pattern.iter().chain(pattern).map(|v| v * scale).collect()
    } else {
        pattern.iter().map(|v| v * scale).collect()
    };
    let total: f32 = pat.iter().sum();
    if total <= 0.0 {
        return polys;
    }
    let mut out = Vec::new();
    for poly in polys {
        let mut pts = poly.pts;
        if poly.closed {
            pts.push(pts[0]);
        }
        let (mut idx, mut left, mut on) = (0usize, pat[0], true);
        let mut cur: Vec<(f32, f32)> = vec![pts[0]];
        for w in pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
            let mut pos = 0.0;
            while len - pos > left {
                pos += left;
                let t = pos / len;
                let p = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                if on {
                    cur.push(p);
                    out.push(Poly {
                        pts: std::mem::take(&mut cur),
                        closed: false,
                    });
                } else {
                    cur = vec![p];
                }
                on = !on;
                idx = (idx + 1) % pat.len();
                left = pat[idx].max(1e-3);
            }
            left -= len - pos;
            if on {
                cur.push(b);
            }
        }
        if on && cur.len() > 1 {
            out.push(Poly {
                pts: cur,
                closed: false,
            });
        }
    }
    out
}

fn render(p: &Parsed, w: u32, h: u32, rotate_deg: f32) -> Vec<u8> {
    let [vx, vy, vw, vh] = p.vb;
    let s = (w as f32 / vw).min(h as f32 / vh);
    let (ox, oy) = ((w as f32 - vw * s) / 2.0, (h as f32 - vh * s) / 2.0);
    let (sr, cr) = rotate_deg.to_radians().sin_cos();
    let (mx, my) = (vx + vw / 2.0, vy + vh / 2.0);
    let map = |x: f32, y: f32| {
        let (dx, dy) = (x - mx, y - my);
        let (rx, ry) = (dx * cr - dy * sr + mx, dx * sr + dy * cr + my);
        ((rx - vx) * s + ox, (ry - vy) * s + oy)
    };
    let (wu, hu) = (w as usize, h as usize);
    let mut total = vec![0.0f32; wu * hu];
    for shape in &p.shapes {
        // user space -> (the shape's transform) -> viewBox / rotation -> device px
        let sm = |x: f32, y: f32| {
            let (a, b) = apply_xf(&shape.xf, x, y);
            map(a, b)
        };
        let polys = flatten(&shape.path, &sm);
        if shape.fill {
            let mut cov = vec![0.0f32; wu * hu];
            fill(&polys, shape.even_odd, wu, hu, &mut cov);
            if let Some(g) = &shape.fill_grad {
                ramp(g, shape, &map, wu, &mut cov);
            }
            union(&mut total, &cov, shape.fill_opacity);
        }
        if shape.stroke {
            let polys = if shape.dash.is_empty() {
                polys
            } else {
                dash(polys, &shape.dash, s)
            };
            let mut cov = vec![0.0f32; wu * hu];
            stroke(&polys, shape.stroke_width * s * 0.5, wu, hu, &mut cov);
            if let Some(g) = &shape.stroke_grad {
                ramp(g, shape, &map, wu, &mut cov);
            }
            union(&mut total, &cov, shape.stroke_opacity);
        }
    }
    let mut rgba = Vec::with_capacity(wu * hu * 4);
    for a in total {
        rgba.extend_from_slice(&[255, 255, 255, (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8]);
    }
    rgba
}

/// Multiply `cov` (row width `w`) by the gradient's alpha at each pixel center.
fn ramp(g: &Grad, shape: &Shape, map: &impl Fn(f32, f32) -> (f32, f32), w: usize, cov: &mut [f32]) {
    // gradient coordinates -> gradientTransform -> bounding box -> shape transform -> pixels
    let [bx, by, bw, bh] = shape.bbox;
    let chain = |x: f32, y: f32| {
        let (x, y) = apply_xf(&g.xf, x, y);
        let (x, y) = if g.bbox_units {
            (bx + x * bw, by + y * bh)
        } else {
            (x, y)
        };
        let (x, y) = apply_xf(&shape.xf, x, y);
        map(x, y)
    };
    let t_at: Box<dyn Fn(f32, f32) -> f32> = if g.radial {
        let c = chain(g.geom[0], g.geom[1]);
        let e = chain(g.geom[0] + g.geom[2], g.geom[1]);
        let r = ((e.0 - c.0).powi(2) + (e.1 - c.1).powi(2)).sqrt().max(1e-4);
        Box::new(move |x, y| ((x - c.0).powi(2) + (y - c.1).powi(2)).sqrt() / r)
    } else {
        let p0 = chain(g.geom[0], g.geom[1]);
        let p1 = chain(g.geom[2], g.geom[3]);
        let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        Box::new(move |x, y| ((x - p0.0) * dx + (y - p0.1) * dy) / len2)
    };
    for (i, c) in cov.iter_mut().enumerate() {
        if *c > 0.0 {
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            *c *= g.alpha(t_at(x, y));
        }
    }
}

fn union(total: &mut [f32], cov: &[f32], opacity: f32) {
    for (t, c) in total.iter_mut().zip(cov) {
        let c = c.clamp(0.0, 1.0) * opacity;
        *t = 1.0 - (1.0 - *t) * (1.0 - c);
    }
}

/// Scanline fill, 5 sub-scanlines per pixel row, exact horizontal coverage.
fn fill(polys: &[Poly], even_odd: bool, w: usize, h: usize, cov: &mut [f32]) {
    const SS: usize = 5;
    let mut edges: Vec<((f32, f32), (f32, f32))> = Vec::new();
    for p in polys {
        let n = p.pts.len();
        if n < 2 {
            continue;
        }
        for i in 0..n {
            let (a, b) = (p.pts[i], p.pts[(i + 1) % n]);
            if a.1 != b.1 {
                edges.push((a, b)); // implicitly closed, like SVG fills
            }
        }
    }
    let mut xs: Vec<(f32, i32)> = Vec::new();
    for row in 0..h {
        let line = &mut cov[row * w..(row + 1) * w];
        for sub in 0..SS {
            let sy = row as f32 + (sub as f32 + 0.5) / SS as f32;
            xs.clear();
            for &(a, b) in &edges {
                let (lo, hi, dir) = if a.1 < b.1 { (a, b, 1) } else { (b, a, -1) };
                if lo.1 <= sy && sy < hi.1 {
                    let t = (sy - lo.1) / (hi.1 - lo.1);
                    xs.push((lo.0 + (hi.0 - lo.0) * t, dir));
                }
            }
            xs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut wind = 0;
            for k in 0..xs.len().saturating_sub(1) {
                wind += xs[k].1;
                let inside = if even_odd {
                    (k + 1) % 2 == 1
                } else {
                    wind != 0
                };
                if inside {
                    span(line, xs[k].0, xs[k + 1].0, 1.0 / SS as f32);
                }
            }
        }
    }
}

fn span(line: &mut [f32], xa: f32, xb: f32, weight: f32) {
    let (xa, xb) = (xa.max(0.0), xb.min(line.len() as f32));
    if xb <= xa {
        return;
    }
    let (i0, i1) = (xa.floor() as usize, (xb.ceil() as usize).min(line.len()));
    for i in i0..i1 {
        let l = xa.max(i as f32);
        let r = xb.min(i as f32 + 1.0);
        if r > l {
            line[i] += (r - l) * weight;
        }
    }
}

/// Round-capped, round-joined stroke: coverage from the distance to the nearest segment.
fn stroke(polys: &[Poly], hw: f32, w: usize, h: usize, cov: &mut [f32]) {
    for p in polys {
        let n = p.pts.len();
        let segs = if p.closed { n } else { n - 1 };
        for i in 0..segs {
            let (a, b) = (p.pts[i], p.pts[(i + 1) % n]);
            let pad = hw + 1.0;
            let x0 = ((a.0.min(b.0) - pad).floor().max(0.0)) as usize;
            let x1 = ((a.0.max(b.0) + pad).ceil().min(w as f32)) as usize;
            let y0 = ((a.1.min(b.1) - pad).floor().max(0.0)) as usize;
            let y1 = ((a.1.max(b.1) + pad).ceil().min(h as f32)) as usize;
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = dx * dx + dy * dy;
            for y in y0..y1 {
                for x in x0..x1 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let t = if len2 > 0.0 {
                        (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let d = ((px - a.0 - dx * t).powi(2) + (py - a.1 - dy * t).powi(2)).sqrt();
                    let c = (hw + 0.5 - d).clamp(0.0, 1.0);
                    let o = &mut cov[y * w + x];
                    if c > *o {
                        *o = c;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(img: &Image, x: u32, y: u32) -> u8 {
        img.rgba[((y * img.width + x) * 4 + 3) as usize]
    }

    const SQUARE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
        <!-- a comment with <tags> -->
        <rect x="2" y="2" width="6" height="6"/></svg>"#;

    #[test]
    fn fills_a_rect_with_antialiased_edges() {
        let icon = Icon::from_svg(SQUARE).unwrap();
        assert_eq!(icon.size(), (10.0, 10.0));
        let img = icon.raster(100, 100, 0.0);
        assert_eq!(alpha(&img, 50, 50), 255);
        assert_eq!(alpha(&img, 5, 5), 0);
        assert_eq!(alpha(&img, 19, 50), 0);
        assert_eq!(alpha(&img, 20, 50), 255);
        // white mask: only alpha varies
        assert_eq!(&img.rgba[(50 * 100 + 50) * 4..][..3], &[255, 255, 255]);
        // a half-covered pixel column is partial
        let half = icon.raster(5, 5, 0.0); // 2x2 -> 3x3 box at 0.5 px per unit: edges at 1.0..4.0
        assert!(alpha(&half, 2, 2) > 200);
    }

    #[test]
    fn strokes_follow_the_line_and_honor_fill_none() {
        let svg = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M3 12h18"/></svg>"#;
        let img = Icon::from_svg(svg).unwrap().raster(48, 48, 0.0);
        assert_eq!(alpha(&img, 24, 24), 255); // on the line (y 22..26 px)
        assert_eq!(alpha(&img, 24, 10), 0);
        assert_eq!(alpha(&img, 24, 40), 0);
        // round cap: just past x=3 (6px) still covered, far outside is not
        assert!(alpha(&img, 5, 24) > 0);
        assert_eq!(alpha(&img, 1, 24), 0);
    }

    #[test]
    fn arcs_and_circles_render_round() {
        let svg = r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8"/>
            <path d="M0 0a1 1 0 01 1 1" fill="none"/></svg>"#;
        let img = Icon::from_svg(svg).unwrap().raster(48, 48, 0.0);
        assert_eq!(alpha(&img, 24, 24), 255);
        assert_eq!(alpha(&img, 24, 8), 255); // top of the circle: (12, 4) -> y=8
        assert_eq!(alpha(&img, 5, 5), 0); // corner outside the circle
    }

    #[test]
    fn evenodd_makes_holes_and_nonzero_does_not() {
        let d = "M0 0H10V10H0Z M3 3H7V7H3Z";
        let eo = format!(r#"<svg viewBox="0 0 10 10"><path fill-rule="evenodd" d="{d}"/></svg>"#);
        let img = Icon::from_svg(&eo).unwrap().raster(20, 20, 0.0);
        assert_eq!(alpha(&img, 10, 10), 0);
        assert_eq!(alpha(&img, 2, 2), 255);
        let nz = format!(r#"<svg viewBox="0 0 10 10"><path d="{d}"/></svg>"#);
        assert_eq!(
            Icon::from_svg(&nz).unwrap().raster(20, 20, 0.0).rgba[(10 * 20 + 10) * 4 + 3],
            255
        );
    }

    #[test]
    fn rotation_moves_pixels_and_is_cached() {
        let svg = r#"<svg viewBox="0 0 10 10"><rect x="0" y="4" width="10" height="2"/></svg>"#;
        let icon = Icon::from_svg(svg).unwrap();
        let flat = icon.raster(40, 40, 0.0);
        let up = icon.raster(40, 40, 90.0);
        assert_eq!(alpha(&flat, 3, 20), 255);
        assert_eq!(alpha(&flat, 20, 3), 0);
        assert_eq!(alpha(&up, 3, 20), 0);
        assert_eq!(alpha(&up, 20, 3), 255);
        assert_eq!(
            icon.raster(40, 40, 360.0).id,
            flat.id,
            "360 is the same frame as 0"
        );
        assert_eq!(icon.raster(40, 40, 90.0).id, up.id, "cached");
    }

    #[test]
    fn transforms_move_scale_and_rotate() {
        let svg = |t: &str| {
            format!(
                r#"<svg viewBox="0 0 20 20"><rect width="4" height="4" transform="{t}"/></svg>"#
            )
        };
        let at = |t: &str, x: u32, y: u32| {
            alpha(&Icon::from_svg(&svg(t)).unwrap().raster(20, 20, 0.0), x, y)
        };
        assert_eq!(at("", 2, 2), 255);
        assert_eq!(at("translate(10 10)", 2, 2), 0);
        assert_eq!(at("translate(10 10)", 12, 12), 255);
        assert_eq!(at("scale(2)", 6, 6), 255);
        assert_eq!(at("scale(2)", 9, 9), 0);
        // a quarter turn about the origin sends (2,2) to (-2,2): off the canvas
        assert_eq!(at("rotate(90)", 2, 2), 0);
        assert_eq!(at("rotate(90 10 10)", 17, 2), 255);
    }

    #[test]
    fn nested_transforms_compose() {
        let svg = r#"<svg viewBox="0 0 20 20"><g transform="translate(10 0)"><g transform="translate(0 10)"><rect width="4" height="4"/></g></g></svg>"#;
        let img = Icon::from_svg(svg).unwrap().raster(20, 20, 0.0);
        assert_eq!(alpha(&img, 12, 12), 255);
        assert_eq!(alpha(&img, 2, 2), 0);
    }

    #[test]
    fn use_draws_a_defined_element_again() {
        let svg = r##"<svg viewBox="0 0 20 20"><defs><rect id="b" width="4" height="4"/></defs><use href="#b"/><use href="#b" x="10" y="10"/></svg>"##;
        let img = Icon::from_svg(svg).unwrap().raster(20, 20, 0.0);
        assert_eq!(alpha(&img, 2, 2), 255);
        assert_eq!(alpha(&img, 12, 12), 255);
        assert_eq!(alpha(&img, 8, 8), 0);
        // the definition itself is not drawn where it stands
        let only_defs =
            r#"<svg viewBox="0 0 20 20"><defs><rect id="b" width="4" height="4"/></defs></svg>"#;
        let img = Icon::from_svg(only_defs).unwrap().raster(20, 20, 0.0);
        assert_eq!(alpha(&img, 2, 2), 0);
    }

    #[test]
    fn use_cycles_terminate() {
        let svg = r##"<svg viewBox="0 0 20 20"><g id="a"><use href="#a"/><rect width="2" height="2"/></g><use href="#a"/></svg>"##;
        assert!(Icon::from_svg(svg).is_ok());
    }

    #[test]
    fn gradients_fade_the_mask() {
        let svg = r##"<svg viewBox="0 0 20 20"><defs><linearGradient id="g"><stop offset="0" stop-opacity="1"/><stop offset="1" stop-opacity="0"/></linearGradient></defs><rect width="20" height="20" fill="url(#g)"/></svg>"##;
        let img = Icon::from_svg(svg).unwrap().raster(20, 20, 0.0);
        let (l, m, r) = (alpha(&img, 0, 10), alpha(&img, 10, 10), alpha(&img, 19, 10));
        assert!(l > 230, "{l}");
        assert!((100..160).contains(&m), "{m}");
        assert!(r < 25, "{r}");
    }

    #[test]
    fn radial_gradients_fade_outward() {
        let svg = r##"<svg viewBox="0 0 20 20"><defs><radialGradient id="g"><stop offset="0" stop-opacity="1"/><stop offset="1" stop-opacity="0"/></radialGradient></defs><rect width="20" height="20" fill="url(#g)"/></svg>"##;
        let img = Icon::from_svg(svg).unwrap().raster(20, 20, 0.0);
        assert!(alpha(&img, 10, 10) > 230);
        assert!(alpha(&img, 10, 2) < alpha(&img, 10, 6));
        assert_eq!(alpha(&img, 0, 0), 0);
    }

    #[test]
    fn dashes_leave_gaps() {
        let svg = r##"<svg viewBox="0 0 20 4" fill="none" stroke="#000" stroke-width="2" stroke-dasharray="4 4"><path d="M0 2H20"/></svg>"##;
        let img = Icon::from_svg(svg).unwrap().raster(20, 4, 0.0);
        // pixels are 1 unit: dash 0..4, gap 4..8 (round caps add 1 each side)
        assert_eq!(alpha(&img, 1, 2), 255);
        assert_eq!(alpha(&img, 6, 2), 0);
        assert_eq!(alpha(&img, 9, 2), 255);
    }

    #[test]
    fn bad_input_is_an_error_not_a_panic() {
        assert!(Icon::from_svg("not svg").is_err());
        assert!(Icon::from_svg("<svg viewBox=\"0 0 1 1\"><path d=\"M1\"/></svg>").is_err());
        assert!(Icon::from_svg("<svg viewBox=\"0 0 1 1\"").is_err());
        assert!(Icon::from_svg("<svg/>").is_err());
    }

    #[test]
    fn registry_caches_and_names() {
        let a = icon_svg(SQUARE);
        let b = icon_svg(SQUARE);
        assert!(Arc::ptr_eq(&a.parsed, &b.parsed));
        register_icon("sq", SQUARE).unwrap();
        assert!(icon_named("sq").is_some() && icon_named("nope").is_none());
    }

    #[test]
    fn number_parsing_handles_compact_forms() {
        let p = parse_path("M1.5.5-2e1-1l.5.5").unwrap();
        assert_eq!(p.len(), 3);
        match (p[0], p[1], p[2]) {
            (Seg::M(a, b), Seg::L(c, d), Seg::L(e, f)) => {
                assert_eq!((a, b), (1.5, 0.5));
                assert_eq!((c, d), (-20.0, -1.0));
                assert_eq!((e, f), (-19.5, -0.5)); // relative to the previous point
            }
            other => panic!("{other:?}"),
        }
    }

    /// Dump every icon in $ICON_DIR as `<name>.rgba` (96x96) into $ICON_OUT: run by hand.
    #[test]
    #[ignore]
    fn dump_icons() {
        let (Ok(dir), Ok(out)) = (std::env::var("ICON_DIR"), std::env::var("ICON_OUT")) else {
            return;
        };
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "svg") {
                let icon = Icon::from_svg(&std::fs::read_to_string(&p).unwrap())
                    .unwrap_or_else(|e| panic!("{p:?}: {e}"));
                let img = icon.raster(96, 96, 0.0);
                let name = p.file_stem().unwrap().to_string_lossy().to_string();
                std::fs::write(format!("{out}/{name}.rgba"), &*img.rgba).unwrap();
            }
        }
    }
}
