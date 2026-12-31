//! Drawing: turns the canvas state into draw commands. Only what is on screen is emitted
//! (nodes and wires outside the view are skipped), and zoomed far out, nodes are plain boxes.

use gui_core::{Color, Corners, DrawCmd, FontId, Point, Rect, rgb};

use crate::canvas::{Canvas, Drag, FONT, Hit, LINE_H, Popup, TEXT_PAD, text_width};
use crate::edit::NumRef;
use crate::graph::{Dir, Field, Node, Port, SocketType};
use crate::popup;
use crate::status::Status;
use crate::view::{self, HEADER, PORT_R};

/// Below this zoom nodes are drawn as boxes without text or sockets.
const LOD_ZOOM: f32 = 0.35;

/// Colors of the editor.
#[derive(Clone, Debug)]
pub struct Style {
    /// canvas background
    pub bg: Color,
    /// grid dots
    pub grid: Color,
    /// node body
    pub node: Color,
    /// node outline
    pub node_border: Color,
    /// header when the node has no color of its own
    pub header: Color,
    /// title and labels
    pub text: Color,
    /// value text
    pub muted: Color,
    /// selection outline and box
    pub select: Color,
    /// value bar background
    pub bar: Color,
    /// value bar fill
    pub bar_fill: Color,
    /// node shadow
    pub shadow: Color,
    /// socket colors by `SocketType.0`, wrapping around
    pub types: Vec<Color>,
    /// socket color of [`SocketType::ANY`]
    pub any: Color,
}

impl Style {
    /// Colors taken from the current theme.
    pub fn themed() -> Style {
        let p = gui_widgets::theme::palette();
        Style {
            bg: p.surface_deep,
            grid: p.border.with_alpha(0.5),
            node: p.surface,
            node_border: p.border_hi,
            header: p.surface_hi,
            text: p.text,
            muted: p.muted,
            select: p.accent,
            bar: p.surface_deep,
            bar_fill: p.accent.with_alpha(0.45),
            shadow: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.35,
            },
            types: vec![
                rgb(0xa1a1a1),
                rgb(0x6fa8dc),
                rgb(0x9a7fd1),
                rgb(0x6cc08b),
                rgb(0xe0a458),
                rgb(0xd9728a),
            ],
            any: rgb(0x8a8a8a),
        }
    }

    /// The color of a socket type.
    pub fn type_color(&self, t: SocketType) -> Color {
        if t == SocketType::ANY || self.types.is_empty() {
            self.any
        } else {
            self.types[t.0 as usize % self.types.len()]
        }
    }
}

/// Text width while painting: no measurer is lent here, so it is an estimate (the caret and
/// click positions are measured in events, where one is).
fn text_w(s: &str, size: f32) -> f32 {
    text_width(s, size)
}

fn pt(p: (f32, f32)) -> Point {
    Point { x: p.0, y: p.1 }
}

fn quad(
    out: &mut Vec<DrawCmd>,
    r: (f32, f32, f32, f32),
    color: Color,
    radius: Corners,
    bw: f32,
    bc: Color,
) {
    out.push(DrawCmd::Rect {
        rect: Rect {
            x: r.0,
            y: r.1,
            w: r.2,
            h: r.3,
        },
        color,
        radius,
        border_width: bw,
        border_color: bc,
    });
}

fn label(out: &mut Vec<DrawCmd>, x: f32, cy: f32, s: &str, size: f32, color: Color) {
    out.push(DrawCmd::Text {
        pos: Point {
            x,
            y: cy - size * 0.62,
        },
        text: s.to_owned(),
        size,
        color,
        font: FontId::DEFAULT,
    });
}

fn overlaps(a: (f32, f32, f32, f32), view: Rect) -> bool {
    a.0 < view.x + view.w && a.0 + a.2 > view.x && a.1 < view.y + view.h && a.1 + a.3 > view.y
}

fn wire(out: &mut Vec<DrawCmd>, c: &[(f32, f32); 4], width: f32, color: Color, origin: (f32, f32)) {
    let n = view::segments(c);
    let mut prev = c[0];
    for k in 1..=n {
        let q = view::bezier_at(c, k as f32 / n as f32);
        out.push(DrawCmd::Line {
            from: pt((origin.0 + prev.0, origin.1 + prev.1)),
            to: pt((origin.0 + q.0, origin.1 + q.1)),
            width,
            color,
        });
        prev = q;
    }
}

fn bbox(c: &[(f32, f32); 4]) -> (f32, f32, f32, f32) {
    let x0 = c.iter().map(|p| p.0).fold(f32::MAX, f32::min);
    let x1 = c.iter().map(|p| p.0).fold(f32::MIN, f32::max);
    let y0 = c.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let y1 = c.iter().map(|p| p.1).fold(f32::MIN, f32::max);
    (x0, y0, x1 - x0, y1 - y0)
}

/// Draw the canvas into `rect`, appending to `out`.
pub fn paint(c: &Canvas, st: &Style, rect: Rect, out: &mut Vec<DrawCmd>) {
    let o = (rect.x, rect.y);
    let z = c.view.zoom;
    // the canvas' own space starts at (0,0): `local` is the visible window in that space
    let local = Rect {
        x: 0.0,
        y: 0.0,
        w: rect.w,
        h: rect.h,
    };
    out.push(DrawCmd::Rect {
        rect,
        color: st.bg,
        radius: Corners::all(0.0),
        border_width: 0.0,
        border_color: st.bg,
    });
    grid(c, st, rect, out);

    // wires, under the nodes
    let hot = match c.hover {
        Hit::Link(l) => Some(l),
        _ => None,
    };
    let lw = (2.0 * z).clamp(1.2, 3.5);
    for l in c.graph().links() {
        let Some(cp) = c.wire(*l) else { continue };
        let bb = bbox(&cp);
        if !overlaps(
            (bb.0 - lw, bb.1 - lw, bb.2 + 2.0 * lw, bb.3 + 2.0 * lw),
            local,
        ) {
            continue;
        }
        let ty = c
            .graph()
            .socket(l.from)
            .map(|s| s.ty)
            .unwrap_or(SocketType::ANY);
        let col = if hot == Some(*l) {
            st.select
        } else {
            st.type_color(ty)
        };
        wire(
            out,
            &cp,
            if hot == Some(*l) { lw + 1.0 } else { lw },
            col,
            o,
        );
    }

    let lod = z < LOD_ZOOM;
    for n in c.graph().nodes() {
        let (x, y) = c.view.to_screen(n.pos);
        let (w, h) = (n.width * z, view::node_h(n) * z);
        if !overlaps((x - 8.0, y - 8.0, w + 16.0, h + 16.0), local) {
            continue;
        }
        node(c, st, n, o, lod, out);
    }

    // the link being dragged, and the box
    match &c.drag {
        Drag::Link { from, at, snap } => {
            if let Some(n) = c.graph().node(from.node) {
                let a = c.view.to_screen(view::port_pos(n, *from));
                let b = match snap.and_then(|p| c.graph().node(p.node).map(|m| (m, p))) {
                    Some((m, p)) => c.view.to_screen(view::port_pos(m, p)),
                    None => *at,
                };
                let cp = if from.dir == Dir::Out {
                    view::bezier(a, b, z)
                } else {
                    view::bezier(b, a, z)
                };
                let ty = c
                    .graph()
                    .socket(*from)
                    .map(|s| s.ty)
                    .unwrap_or(SocketType::ANY);
                let col = st.type_color(ty);
                wire(
                    out,
                    &cp,
                    lw,
                    if snap.is_some() {
                        col
                    } else {
                        col.lerp(st.bg, 0.4)
                    },
                    o,
                );
            }
        }
        Drag::Box { start, at, .. } => {
            let (x0, y0) = (start.0.min(at.0), start.1.min(at.1));
            let r = (
                o.0 + x0,
                o.1 + y0,
                (start.0 - at.0).abs(),
                (start.1 - at.1).abs(),
            );
            quad(
                out,
                r,
                st.select.with_alpha(0.12),
                Corners::all(0.0),
                1.0,
                st.select,
            );
        }
        _ => {}
    }
    if c.depth() > 0 {
        let mut crumbs = vec!["Root".to_string()];
        crumbs.extend(c.path_titles());
        let text = format!("{}    Tab: back", crumbs.join("  \u{203a}  "));
        let fs = 13.0;
        let w = text_w(&text, fs) + 20.0;
        quad(
            out,
            (o.0 + 12.0, o.1 + 12.0, w, 26.0),
            st.node.with_alpha(0.9),
            Corners::all(6.0),
            1.0,
            st.node_border,
        );
        label(out, o.0 + 22.0, o.1 + 25.0, &text, fs, st.text);
    }
    popups(c, st, o, out);
}

fn grid(c: &Canvas, st: &Style, rect: Rect, out: &mut Vec<DrawCmd>) {
    let mut step = 24.0 * c.view.zoom;
    while step < 14.0 {
        step *= 5.0;
    }
    let ox = c.view.pan.0.rem_euclid(step);
    let oy = c.view.pan.1.rem_euclid(step);
    let d = 1.6;
    let mut y = oy;
    while y < rect.h {
        let mut x = ox;
        while x < rect.w {
            quad(
                out,
                (rect.x + x - d * 0.5, rect.y + y - d * 0.5, d, d),
                st.grid,
                Corners::all(0.0),
                0.0,
                st.grid,
            );
            x += step;
        }
        y += step;
    }
}

fn node(c: &Canvas, st: &Style, n: &Node, o: (f32, f32), lod: bool, out: &mut Vec<DrawCmd>) {
    let z = c.view.zoom;
    // graph point -> painted px (the canvas origin is added here, once)
    let at = |p: (f32, f32)| {
        let s = c.view.to_screen(p);
        (s.0 + o.0, s.1 + o.1)
    };
    let (x, y) = at(n.pos);
    let (w, h) = (n.width * z, view::node_h(n) * z);
    let sel = c.selection().contains(&n.id);

    if n.reroute {
        let ty = n.outputs.first().map(|s| s.ty).unwrap_or(SocketType::ANY);
        let r = (w.min(h) * 0.5).max(3.0);
        quad(
            out,
            (x + w * 0.5 - r, y + h * 0.5 - r, r * 2.0, r * 2.0),
            st.type_color(ty),
            Corners::all(r),
            if sel { 2.0 } else { 1.0 },
            if sel { st.select } else { st.node },
        );
        return;
    }

    let rad = (6.0 * z).max(1.0);
    if !lod {
        out.push(DrawCmd::Shadow {
            rect: Rect {
                x,
                y: y + 3.0 * z,
                w,
                h,
            },
            color: st.shadow,
            radius: rad,
            blur: 10.0 * z,
        });
    }
    let status = if c.depth() == 0 { c.status(n.id) } else { None };
    let (border, bw) = if sel {
        (st.select, 2.0)
    } else {
        match status {
            Some(Status::Failed(_)) => (ERROR, 2.0),
            Some(Status::Blocked(_)) => (BLOCKED, 1.5),
            _ => (st.node_border, 1.0),
        }
    };
    quad(out, (x, y, w, h), st.node, Corners::all(rad), bw, border);
    let hh = HEADER * z;
    let head = n.color.unwrap_or(st.header);
    quad(
        out,
        (
            x + 1.0,
            y + 1.0,
            w - 2.0,
            if n.collapsed { h - 2.0 } else { hh - 1.0 },
        ),
        head,
        Corners {
            tl: rad,
            tr: rad,
            br: if n.collapsed { rad } else { 0.0 },
            bl: if n.collapsed { rad } else { 0.0 },
        },
        0.0,
        head,
    );
    if lod {
        if n.muted {
            quad(
                out,
                (x, y, w, h),
                st.bg.with_alpha(0.55),
                Corners::all(rad),
                0.0,
                st.bg,
            );
        }
        return;
    }
    let fs = FONT * z;
    // collapse arrow: points right when folded, down when open
    let (ax, ay, k) = (x + 11.0 * z, y + hh * 0.5, 3.5 * z);
    let arrow = if c.hover == Hit::Chevron(n.id) {
        st.text
    } else {
        st.muted
    };
    let lw = (1.5 * z).max(1.0);
    let seg = |out: &mut Vec<DrawCmd>, a: (f32, f32), b: (f32, f32)| {
        out.push(DrawCmd::Line {
            from: pt(a),
            to: pt(b),
            width: lw,
            color: arrow,
        })
    };
    if n.collapsed {
        seg(out, (ax - k * 0.6, ay - k), (ax + k * 0.6, ay));
        seg(out, (ax + k * 0.6, ay), (ax - k * 0.6, ay + k));
    } else {
        seg(out, (ax - k, ay - k * 0.6), (ax, ay + k * 0.6));
        seg(out, (ax, ay + k * 0.6), (ax + k, ay - k * 0.6));
    }
    if fs >= 5.0 {
        label(out, x + 22.0 * z, y + hh * 0.5, &n.title, fs, st.text);
    }
    if let Some(s) = status {
        status_mark(out, s, (x, y, w, hh), z, st);
    }

    if n.collapsed {
        // the sockets gather on the header edges
        for (dir, any) in [
            (Dir::In, !n.inputs.is_empty()),
            (Dir::Out, !n.outputs.is_empty()),
        ] {
            if any {
                let port = Port {
                    node: n.id,
                    dir,
                    index: 0,
                };
                let ty = match dir {
                    Dir::In => n.inputs[0].ty,
                    Dir::Out => n.outputs[0].ty,
                };
                dot(c, st, at(view::port_pos(n, port)), port, ty, 0, out);
            }
        }
    } else if fs >= 5.0 {
        for (i, s) in n.inputs.iter().enumerate() {
            let port = Port {
                node: n.id,
                dir: Dir::In,
                index: i as u16,
            };
            let cy = at((0.0, view::row_y(n, view::socket_row(n, Dir::In, i)))).1;
            match s.value {
                Some(v) if !c.graph().is_linked(port) => {
                    let (bx, by, bw, bh) = view::value_bar(n, i);
                    let (sx, sy) = at((bx, by));
                    number(
                        c,
                        st,
                        NumRef::Socket(n.id, i as u16),
                        (sx, sy, bw * z, bh * z),
                        &s.name,
                        (v, s.range.0, s.range.1, s.int),
                        out,
                    );
                }
                _ => label(out, x + (PORT_R + 8.0) * z, cy, &s.name, fs, st.text),
            }
            let links = if s.multi {
                c.graph().links_into(port).count()
            } else {
                0
            };
            dot(c, st, at(view::port_pos(n, port)), port, s.ty, links, out);
        }
        for (i, s) in n.outputs.iter().enumerate() {
            let port = Port {
                node: n.id,
                dir: Dir::Out,
                index: i as u16,
            };
            let cy = at((0.0, view::row_y(n, view::socket_row(n, Dir::Out, i)))).1;
            label(
                out,
                x + w - (PORT_R + 8.0) * z - text_w(&s.name, fs),
                cy,
                &s.name,
                fs,
                st.text,
            );
            dot(c, st, at(view::port_pos(n, port)), port, s.ty, 0, out);
        }
        for (i, f) in n.fields.iter().enumerate() {
            let (fx, fy, fw, fh) = view::field_rect(n, i);
            let (sx, sy) = at((fx, fy));
            field(c, st, n, i, f, (sx, sy, fw * z, fh * z), out);
        }
        if view::resizable(n) {
            let g = if c.hover == Hit::Resize(n.id) {
                st.text
            } else {
                st.muted
            };
            for d in [4.0, 8.0] {
                out.push(DrawCmd::Line {
                    from: pt((x + w - d * z.max(0.7) - 1.0, y + h - 3.0)),
                    to: pt((x + w - 3.0, y + h - d * z.max(0.7) - 1.0)),
                    width: 1.0,
                    color: g,
                });
            }
        }
    }
    if n.muted {
        quad(
            out,
            (x, y, w, h),
            st.bg.with_alpha(0.55),
            Corners::all(rad),
            0.0,
            st.bg,
        );
    }
}

const ERROR: Color = Color {
    r: 0.94,
    g: 0.27,
    b: 0.27,
    a: 1.0,
};
const BLOCKED: Color = Color {
    r: 0.98,
    g: 0.55,
    b: 0.15,
    a: 1.0,
};
const PENDING: Color = Color {
    r: 0.96,
    g: 0.72,
    b: 0.2,
    a: 1.0,
};

/// The mark a node's [`Status`] puts on its header `(x, y, w, h)`: a dot or ring at the right
/// end, and for a known progress a strip along the header's lower edge.
fn status_mark(
    out: &mut Vec<DrawCmd>,
    s: &Status,
    (x, y, w, h): (f32, f32, f32, f32),
    z: f32,
    st: &Style,
) {
    let r = 4.0 * z;
    let (cx, cy) = (x + w - 12.0 * z, y + h * 0.5);
    let dot = |out: &mut Vec<DrawCmd>, col: Color, ring: bool| {
        quad(
            out,
            (cx - r, cy - r, r * 2.0, r * 2.0),
            if ring { Color::TRANSPARENT } else { col },
            Corners::all(r),
            if ring { (1.5 * z).max(1.0) } else { 0.0 },
            col,
        )
    };
    match s {
        Status::Done => {}
        Status::Stale => dot(out, Color::hex(0xeab308), false),
        Status::Pending => dot(out, PENDING, true),
        Status::Running(p) => {
            dot(out, st.select, false);
            if let Some(p) = p {
                let (sw, sh) = ((w - 2.0) * p.clamp(0.0, 1.0), (2.5 * z).max(1.0));
                quad(
                    out,
                    (x + 1.0, y + h - sh, sw, sh),
                    st.select,
                    Corners::ZERO,
                    0.0,
                    st.select,
                );
            }
        }
        Status::Failed(_) => dot(out, ERROR, false),
        Status::Blocked(_) => dot(out, BLOCKED, true),
        Status::Cancelled => dot(out, st.muted, false),
    }
}

/// One control inside a node, in painted px `r`.
fn field(
    c: &Canvas,
    st: &Style,
    n: &Node,
    i: usize,
    f: &Field,
    r: (f32, f32, f32, f32),
    out: &mut Vec<DrawCmd>,
) {
    let z = c.view.zoom;
    let fs = FONT * z;
    let (x, y, w, h) = r;
    let br = Corners::all(4.0 * z);
    let clip = |out: &mut Vec<DrawCmd>, r: (f32, f32, f32, f32)| {
        out.push(DrawCmd::PushClip(Rect {
            x: r.0,
            y: r.1,
            w: r.2.max(0.0),
            h: r.3.max(0.0),
        }))
    };
    match f {
        Field::Text {
            value,
            hint,
            multiline,
        } => {
            let editing = c
                .edit
                .as_ref()
                .filter(|e| e.node == n.id && e.field as usize == i);
            quad(
                out,
                r,
                st.bar,
                br,
                if editing.is_some() { 1.5 } else { 1.0 },
                if editing.is_some() {
                    st.select
                } else {
                    st.node_border
                },
            );
            let (px, py) = (TEXT_PAD.0 * z, TEXT_PAD.1 * z);
            clip(out, (x + 2.0, y + 1.0, w - 4.0, h - 2.0));
            let sc = editing.map_or((0.0, 0.0), |e| e.scroll);
            if value.is_empty() && editing.is_none() {
                label(out, x + px, y + py + fs * 0.62, hint, fs, st.muted);
            }
            let lines: Vec<&str> = if *multiline {
                value.split('\n').collect()
            } else {
                vec![value.as_str()]
            };
            for (k, line) in lines.iter().enumerate() {
                let ly = y + py + k as f32 * LINE_H * z - sc.1 * z;
                if ly > y + h || ly + LINE_H * z < y {
                    continue;
                }
                label(
                    out,
                    x + px - sc.0 * z,
                    ly + fs * 0.62 + 1.0,
                    line,
                    fs,
                    st.text,
                );
            }
            if let Some(e) = editing {
                for (line, x0, x1) in &e.sel {
                    let sy = y + py + *line as f32 * LINE_H * z - sc.1 * z;
                    quad(
                        out,
                        (x + px + (x0 - sc.0) * z, sy, (x1 - x0) * z, LINE_H * z),
                        st.select.with_alpha(0.4),
                        Corners::all(1.0),
                        0.0,
                        st.select,
                    );
                }
            }
            if let Some(e) = editing {
                let cx = x + px + (e.caret.0 - sc.0) * z;
                let cy = y + py + e.caret.1 as f32 * LINE_H * z - sc.1 * z;
                quad(
                    out,
                    (cx, cy, 1.5, LINE_H * z - 1.0),
                    st.text,
                    Corners::all(0.0),
                    0.0,
                    st.text,
                );
            }
            out.push(DrawCmd::PopClip);
        }
        Field::Button { label: text } => {
            let pressed = matches!(&c.drag, Drag::Button { node, index } if *node == n.id && *index as usize == i);
            let hot = c.hover == Hit::Field(n.id, i as u16);
            let fill = if pressed {
                st.header.lerp(st.bg, 0.4)
            } else if hot {
                st.header.lerp(st.text, 0.12)
            } else {
                st.header
            };
            quad(out, r, fill, br, 1.0, st.node_border);
            label(
                out,
                x + (w - text_w(text, fs)) * 0.5,
                y + h * 0.5,
                text,
                fs,
                st.text,
            );
        }
        Field::Dropdown { options, selected } => {
            let open = matches!(&c.popup, Some(Popup::Dropdown { node, field, .. }) if *node == n.id && *field as usize == i);
            quad(
                out,
                r,
                st.bar,
                br,
                1.0,
                if open { st.select } else { st.node_border },
            );
            let cur = options.get(*selected).map(String::as_str).unwrap_or("");
            clip(out, (x + 2.0, y, w - 4.0 - 14.0 * z, h));
            label(out, x + 7.0 * z, y + h * 0.5, cur, fs, st.text);
            out.push(DrawCmd::PopClip);
            let (ax, ay, k) = (x + w - 10.0 * z, y + h * 0.5, 3.0 * z);
            for (a, b) in [
                ((ax - k, ay - k * 0.5), (ax, ay + k * 0.5)),
                ((ax, ay + k * 0.5), (ax + k, ay - k * 0.5)),
            ] {
                out.push(DrawCmd::Line {
                    from: pt(a),
                    to: pt(b),
                    width: (1.5 * z).max(1.0),
                    color: st.muted,
                });
            }
        }
        Field::Color(col) => {
            let open = matches!(&c.popup, Some(Popup::Color { node, field, .. }) if *node == n.id && *field as usize == i);
            quad(
                out,
                r,
                *col,
                br,
                1.0,
                if open { st.select } else { st.node_border },
            );
        }
        Field::Number {
            label: text,
            value,
            min,
            max,
            int,
        } => number(
            c,
            st,
            NumRef::Field(n.id, i as u16),
            r,
            text,
            (*value, *min, *max, *int),
            out,
        ),
        Field::Toggle { label: text, value } => {
            let b = (h - 6.0 * z).max(4.0);
            let by = y + (h - b) * 0.5;
            quad(
                out,
                (x + 2.0 * z, by, b, b),
                if *value { st.select } else { st.bar },
                Corners::all(3.0 * z),
                1.0,
                if *value { st.select } else { st.node_border },
            );
            if *value {
                let (cx, cy) = (x + 2.0 * z + b * 0.5, by + b * 0.5);
                for (a, c2) in [
                    ((cx - b * 0.25, cy), (cx - b * 0.05, cy + b * 0.22)),
                    (
                        (cx - b * 0.05, cy + b * 0.22),
                        (cx + b * 0.28, cy - b * 0.2),
                    ),
                ] {
                    out.push(DrawCmd::Line {
                        from: pt(a),
                        to: pt(c2),
                        width: (1.6 * z).max(1.0),
                        color: st.text,
                    });
                }
            }
            label(out, x + b + 8.0 * z, y + h * 0.5, text, fs, st.text);
        }
        Field::Custom(cf) => {
            clip(out, r);
            cf.widget.paint(&*cf.data, Rect { x, y, w, h }, z, out);
            out.push(DrawCmd::PopClip);
        }
        Field::Image(img) => {
            quad(out, r, st.bar, br, 1.0, st.node_border);
            if img.width > 0 && img.height > 0 {
                let (iw, ih) = (img.width as f32, img.height as f32);
                let s = ((w - 4.0) / iw).min((h - 4.0) / ih);
                let (dw, dh) = (iw * s, ih * s);
                out.push(DrawCmd::Image {
                    rect: Rect {
                        x: x + (w - dw) * 0.5,
                        y: y + (h - dh) * 0.5,
                        w: dw,
                        h: dh,
                    },
                    image: img.clone(),
                    tint: Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                    radius: Corners::all(2.0 * z),
                });
            }
        }
    }
}

/// A number widget, Blender style: a dark rounded field with an arrow at each end, the value
/// centered (or, with a label, the label left and the value right), and over a bounded range a
/// fill showing where in it the value is. While it is being typed into, it is a text box.
fn number(
    c: &Canvas,
    st: &Style,
    r: NumRef,
    rect: (f32, f32, f32, f32),
    name: &str,
    (v, lo, hi, int): (f32, f32, f32, bool),
    out: &mut Vec<DrawCmd>,
) {
    let z = c.view.zoom;
    let fs = FONT * z;
    let (x, y, w, h) = rect;
    let br = Corners::all(4.0 * z);
    let editing = c.edit.as_ref().filter(|e| e.num == Some(r));
    if let Some(e) = editing {
        quad(out, rect, st.bar, br, 1.5, st.select);
        let (px, py) = (TEXT_PAD.0 * z, TEXT_PAD.1 * z);
        out.push(DrawCmd::PushClip(Rect {
            x: x + 2.0,
            y: y + 1.0,
            w: (w - 4.0).max(0.0),
            h: (h - 2.0).max(0.0),
        }));
        let sc = e.scroll.0 * z;
        for (_, x0, x1) in &e.sel {
            quad(
                out,
                (x + px + x0 * z - sc, y + py, (x1 - x0) * z, h - 2.0 * py),
                st.select.with_alpha(0.4),
                Corners::all(1.0),
                0.0,
                st.select,
            );
        }
        label(out, x + px - sc, y + h * 0.5, &e.buf, fs, st.text);
        quad(
            out,
            (x + px + e.caret.0 * z - sc, y + py, 1.5, h - 2.0 * py),
            st.text,
            Corners::all(0.0),
            0.0,
            st.text,
        );
        out.push(DrawCmd::PopClip);
        return;
    }
    let hot = matches!(c.hover, Hit::Value(n, i) if r == NumRef::Socket(n, i))
        || matches!(c.hover, Hit::Field(n, i) if r == NumRef::Field(n, i));
    let dragging = matches!(&c.drag, Drag::Num { r: d, moved: true, .. } if *d == r);
    let base = if hot || dragging {
        st.bar.lerp(st.text, 0.06)
    } else {
        st.bar
    };
    quad(out, rect, base, br, 0.0, base);
    out.push(DrawCmd::PushClip(Rect {
        x,
        y,
        w: w.max(0.0),
        h: h.max(0.0),
    }));
    if hi > lo {
        let f = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
        if f > 0.0 {
            quad(out, (x, y, w * f, h), st.bar_fill, br, 0.0, st.bar_fill);
        }
    }
    out.push(DrawCmd::PopClip);
    let zone = if hot {
        let (gx, _) = c.view.to_graph(c.mouse_pos());
        c.num_origin(r).map(|ox| view::num_zone(w / z, gx - ox))
    } else {
        None
    };
    let arrows = w / z >= 3.5 * view::ARROW_W;
    let value = view::fmt_value(v, int);
    let pad = if arrows {
        (view::ARROW_W + 2.0) * z
    } else {
        6.0 * z
    };
    if arrows {
        let aw = view::ARROW_W * z;
        for (k, (ax, glyph, z_)) in [
            (x, "\u{2039}", view::NumZone::Dec),
            (x + w - aw, "\u{203a}", view::NumZone::Inc),
        ]
        .into_iter()
        .enumerate()
        {
            let lit = zone == Some(z_);
            if lit {
                let cr = if k == 0 {
                    Corners {
                        tl: 4.0 * z,
                        bl: 4.0 * z,
                        tr: 0.0,
                        br: 0.0,
                    }
                } else {
                    Corners {
                        tl: 0.0,
                        bl: 0.0,
                        tr: 4.0 * z,
                        br: 4.0 * z,
                    }
                };
                let c2 = st.bar.lerp(st.text, 0.18);
                quad(out, (ax, y, aw, h), c2, cr, 0.0, c2);
            }
            label(
                out,
                ax + (aw - text_w(glyph, fs * 1.3)) * 0.5,
                y + h * 0.5,
                glyph,
                fs * 1.3,
                if lit { st.text } else { st.muted },
            );
        }
    }
    if name.is_empty() {
        label(
            out,
            x + (w - text_w(&value, fs)) * 0.5,
            y + h * 0.5,
            &value,
            fs,
            st.text,
        );
    } else {
        label(out, x + pad, y + h * 0.5, name, fs, st.text);
        label(
            out,
            x + w - pad - text_w(&value, fs),
            y + h * 0.5,
            &value,
            fs,
            st.text,
        );
    }
}

fn dot(
    c: &Canvas,
    st: &Style,
    s: (f32, f32),
    p: Port,
    ty: SocketType,
    links: usize,
    out: &mut Vec<DrawCmd>,
) {
    let hot =
        c.hover == Hit::Port(p) || matches!(&c.drag, Drag::Link { snap: Some(t), .. } if *t == p);
    let z = c.view.zoom;
    let rr = PORT_R * z * if hot { 1.35 } else { 1.0 };
    // a multi-input is a pill that grows with its links
    let tall = if links > 1 {
        (links as f32 - 1.0) * 4.0 * z
    } else {
        0.0
    };
    // the empty socket that ends a group's interface: a hollow dot, "link here to add one"
    if c.graph().socket(p).is_some_and(|k| k.virt) {
        quad(
            out,
            (s.0 - rr, s.1 - rr, rr * 2.0, rr * 2.0),
            st.bar,
            Corners::all(rr),
            1.5,
            if hot { st.text } else { st.muted },
        );
        return;
    }
    quad(
        out,
        (s.0 - rr, s.1 - rr - tall * 0.5, rr * 2.0, rr * 2.0 + tall),
        st.type_color(ty),
        Corners::all(rr),
        if hot { 1.5 } else { 1.0 },
        if hot { st.text } else { st.node },
    );
}

/// The popups, over everything. Drawn at the canvas' popup scale so they keep their
/// proportion with the nodes.
fn popups(c: &Canvas, st: &Style, o: (f32, f32), out: &mut Vec<DrawCmd>) {
    let s = c.ui_scale();
    let fs = FONT * s;
    let shift = |r: popup::R| (r.0 + o.0, r.1 + o.1, r.2, r.3);
    let panel = |out: &mut Vec<DrawCmd>, r: popup::R| {
        let r = shift(r);
        out.push(DrawCmd::Shadow {
            rect: Rect {
                x: r.0,
                y: r.1 + 3.0 * s,
                w: r.2,
                h: r.3,
            },
            color: st.shadow,
            radius: 6.0 * s,
            blur: 12.0 * s,
        });
        quad(out, r, st.node, Corners::all(6.0 * s), 1.0, st.node_border);
    };
    let row = |out: &mut Vec<DrawCmd>,
               r: popup::R,
               hot: bool,
               text: &str,
               color: Color,
               note: Option<&str>,
               arrow: bool| {
        let r = shift(r);
        if hot {
            quad(
                out,
                r,
                st.select.with_alpha(0.3),
                Corners::all(4.0 * s),
                0.0,
                st.select,
            );
        }
        label(out, r.0 + 8.0 * s, r.1 + r.3 * 0.5, text, fs, color);
        if let Some(n) = note {
            label(
                out,
                r.0 + r.2 - 8.0 * s - text_w(n, fs),
                r.1 + r.3 * 0.5,
                n,
                fs,
                st.muted,
            );
        }
        if arrow {
            let (ax, ay, k) = (r.0 + r.2 - 10.0 * s, r.1 + r.3 * 0.5, 3.0 * s);
            for (a, b) in [
                ((ax - k * 0.5, ay - k), (ax + k * 0.5, ay)),
                ((ax + k * 0.5, ay), (ax - k * 0.5, ay + k)),
            ] {
                out.push(DrawCmd::Line {
                    from: pt(a),
                    to: pt(b),
                    width: (1.5 * s).max(1.0),
                    color: st.muted,
                });
            }
        }
    };
    if let (
        Some((r, n)),
        Some(Popup::Dropdown {
            node, field, hover, ..
        }),
    ) = (c.dropdown_box(), &c.popup)
    {
        panel(out, r);
        let sel = match c
            .graph()
            .node(*node)
            .and_then(|n| n.fields.get(*field as usize))
        {
            Some(Field::Dropdown { options, selected }) => Some((options, *selected)),
            _ => None,
        };
        if let Some((options, selected)) = sel {
            for i in 0..n {
                let ir = popup::dropdown_item(r, i, s);
                let col = if i == selected { st.select } else { st.text };
                row(out, ir, *hover == Some(i), &options[i], col, None, false);
            }
        }
    }
    if let Some((r, items)) = c.actions_box() {
        panel(out, r);
        let hover = match &c.popup {
            Some(Popup::Actions { hover, .. }) => *hover,
            _ => None,
        };
        for (i, a) in items.iter().enumerate() {
            let full = a.label();
            let (name, key) = full.split_once("    ").unwrap_or((full, ""));
            row(
                out,
                popup::dropdown_item(r, i, s),
                hover == Some(i),
                name,
                st.text,
                Some(key),
                false,
            );
        }
    }
    if let Some(m) = c.add_menu() {
        panel(out, m.main);
        // the search box
        let sb = shift(popup::menu_search(m.main, s));
        quad(out, sb, st.bar, Corners::all(4.0 * s), 1.0, st.select);
        if m.query.is_empty() {
            label(
                out,
                sb.0 + 6.0 * s,
                sb.1 + sb.3 * 0.5,
                "Search...",
                fs,
                st.muted,
            );
        } else {
            label(
                out,
                sb.0 + 6.0 * s,
                sb.1 + sb.3 * 0.5,
                &m.query,
                fs,
                st.text,
            );
        }
        let cx = sb.0 + 7.0 * s + text_w(&m.query, fs);
        quad(
            out,
            (cx, sb.1 + 4.0 * s, 1.5, sb.3 - 8.0 * s),
            st.text,
            Corners::all(0.0),
            0.0,
            st.text,
        );
        let entries = c.catalog().entries();
        if m.rows.is_empty() {
            label(
                out,
                m.main.0 + o.0 + 10.0 * s,
                m.main.1 + o.1 + (popup::ITEM_H * 1.5 + 10.0) * s,
                "No match",
                fs,
                st.muted,
            );
        }
        for (i, r) in m.rows.iter().enumerate() {
            let rr = popup::menu_row(m.main, i, s);
            let hot = m.hover == i && m.sub_hover.is_none();
            match r {
                crate::canvas::MenuRow::Category(ci) => {
                    let open = m.sub.is_some() && m.hover == i;
                    row(out, rr, hot || open, &m.cats[*ci], st.text, None, true)
                }
                crate::canvas::MenuRow::Kind(k) => {
                    let e = &entries[*k];
                    row(out, rr, hot, &e.name, st.text, Some(&e.category), false)
                }
            }
        }
        if let Some((sr, kinds)) = &m.sub {
            panel(out, *sr);
            for (j, k) in kinds.iter().enumerate() {
                row(
                    out,
                    popup::sub_row(*sr, j, s),
                    m.sub_hover == Some(j),
                    &entries[*k].name,
                    st.text,
                    None,
                    false,
                );
            }
        }
    }
    if let (Some(l), Some(Popup::Color { hsv, .. })) = (c.color_box(), &c.popup) {
        panel(out, l.panel);
        let sv = shift(l.sv);
        let base = popup::hsv(hsv.0, 1.0, 1.0);
        let white = Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let black = Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let rect = |r: popup::R| Rect {
            x: r.0,
            y: r.1,
            w: r.2,
            h: r.3,
        };
        out.push(DrawCmd::Gradient {
            rect: rect(sv),
            from: white,
            to: base,
            dir: [1.0, 0.0],
            radius: Corners::all(4.0 * s),
            border_width: 0.0,
            border_color: base,
        });
        out.push(DrawCmd::Gradient {
            rect: rect(sv),
            from: black.with_alpha(0.0),
            to: black,
            dir: [0.0, 1.0],
            radius: Corners::all(4.0 * s),
            border_width: 1.0,
            border_color: st.node_border,
        });
        let hue = shift(l.hue);
        for k in 0..6 {
            let seg = (
                hue.0 + hue.2 * k as f32 / 6.0,
                hue.1,
                hue.2 / 6.0 + 0.5,
                hue.3,
            );
            out.push(DrawCmd::Gradient {
                rect: rect(seg),
                from: popup::hsv(k as f32 * 60.0, 1.0, 1.0),
                to: popup::hsv((k + 1) as f32 * 60.0, 1.0, 1.0),
                dir: [1.0, 0.0],
                radius: Corners::all(if k == 0 || k == 5 { 3.0 * s } else { 0.0 }),
                border_width: 0.0,
                border_color: white,
            });
        }
        let mark = |out: &mut Vec<DrawCmd>, cx: f32, cy: f32, fill: Color| {
            let r = 5.0 * s;
            quad(
                out,
                (cx - r, cy - r, r * 2.0, r * 2.0),
                fill,
                Corners::all(r),
                2.0,
                white,
            );
        };
        mark(
            out,
            sv.0 + hsv.1 * sv.2,
            sv.1 + (1.0 - hsv.2) * sv.3,
            popup::hsv(hsv.0, hsv.1, hsv.2),
        );
        mark(
            out,
            hue.0 + hsv.0 / 360.0 * hue.2,
            hue.1 + hue.3 * 0.5,
            base,
        );
        for (i, sw) in l.swatches.iter().enumerate() {
            quad(
                out,
                shift(*sw),
                gui_core::rgb(popup::PRESETS[i]),
                Corners::all(4.0 * s),
                1.0,
                st.node_border,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Field, Graph, NodeSpec, Socket};

    fn canvas(n: usize) -> Canvas {
        let mut g = Graph::new();
        for i in 0..n {
            g.add(
                NodeSpec::new("N")
                    .at((i % 100) as f32 * 200.0, (i / 100) as f32 * 120.0)
                    .input(Socket::new("a", SocketType(1)).value(0.3, (0.0, 1.0)))
                    .output(Socket::new("o", SocketType(1))),
            );
        }
        Canvas::new(g)
    }

    fn view_rect() -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: 800.0,
            h: 600.0,
        }
    }

    #[test]
    fn offscreen_nodes_emit_nothing() {
        let st = Style::themed();
        let few = canvas(4);
        let many = canvas(4000);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        paint(&few, &st, view_rect(), &mut a);
        paint(&many, &st, view_rect(), &mut b);
        // 4000 nodes cost about what the ~4 visible ones do, not 1000x
        assert!(b.len() < a.len() * 4, "{} vs {}", b.len(), a.len());
    }

    #[test]
    fn far_zoom_drops_text() {
        let st = Style::themed();
        let mut c = canvas(4);
        c.view.zoom = 0.2;
        let mut out = Vec::new();
        paint(&c, &st, view_rect(), &mut out);
        assert!(!out.iter().any(|d| matches!(d, DrawCmd::Text { .. })));
        c.view.zoom = 1.0;
        out.clear();
        paint(&c, &st, view_rect(), &mut out);
        assert!(out.iter().any(|d| matches!(d, DrawCmd::Text { .. })));
    }

    #[test]
    fn wires_become_line_segments() {
        let st = Style::themed();
        let mut c = canvas(2);
        let ids: Vec<_> = c.graph().nodes().map(|n| n.id).collect();
        let cmp = |a, b| crate::graph::same_or_any(a, b);
        let from = Port {
            node: ids[0],
            dir: Dir::Out,
            index: 0,
        };
        let to = Port {
            node: ids[1],
            dir: Dir::In,
            index: 0,
        };
        c.graph_mut().link(from, to, &cmp).unwrap();
        let mut out = Vec::new();
        paint(&c, &st, view_rect(), &mut out);
        assert!(
            out.iter()
                .filter(|d| matches!(d, DrawCmd::Line { .. }))
                .count()
                >= 6
        );
    }

    fn with_fields(collapsed: bool, muted: bool) -> Canvas {
        let img = gui_core::Image {
            id: 7,
            width: 2,
            height: 2,
            rgba: std::sync::Arc::new(vec![255; 16]),
        };
        let mut g = Graph::new();
        g.add(
            NodeSpec::new("F")
                .at(20.0, 20.0)
                .width(200.0)
                .field(Field::text("hello"))
                .field(Field::button("Go"))
                .field(Field::dropdown(["a", "b"], 1))
                .field(Field::Color(gui_core::rgb(0x336699)))
                .field(Field::Image(img))
                .collapsed(collapsed)
                .muted(muted),
        );
        Canvas::new(g)
    }

    fn count(out: &[DrawCmd], f: impl Fn(&DrawCmd) -> bool) -> usize {
        out.iter().filter(|d| f(d)).count()
    }

    #[test]
    fn fields_draw_and_collapsing_hides_them() {
        let st = Style::themed();
        let mut out = Vec::new();
        paint(&with_fields(false, false), &st, view_rect(), &mut out);
        assert_eq!(count(&out, |d| matches!(d, DrawCmd::Image { .. })), 1);
        let texts = |o: &[DrawCmd], t: &str| {
            count(o, |d| matches!(d, DrawCmd::Text { text, .. } if text == t))
        };
        assert_eq!(texts(&out, "hello"), 1);
        assert_eq!(texts(&out, "Go"), 1);
        assert_eq!(texts(&out, "b"), 1, "the chosen option shows");
        out.clear();
        paint(&with_fields(true, false), &st, view_rect(), &mut out);
        assert_eq!(count(&out, |d| matches!(d, DrawCmd::Image { .. })), 0);
        assert_eq!(texts(&out, "hello"), 0);
    }

    #[test]
    fn muted_nodes_get_a_dimming_layer() {
        let st = Style::themed();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        paint(&with_fields(false, false), &st, view_rect(), &mut a);
        paint(&with_fields(false, true), &st, view_rect(), &mut b);
        assert_eq!(b.len(), a.len() + 1);
    }

    #[test]
    fn an_open_dropdown_paints_over_the_nodes() {
        let st = Style::themed();
        let mut c = with_fields(false, false);
        let id = c.graph().nodes().next().unwrap().id;
        let p = view::field_rect(c.graph().node(id).unwrap(), 2);
        let mid = (p.0 + p.2 * 0.5, p.1 + p.3 * 0.5);
        c.size = (800.0, 600.0);
        c.pointer_down(mid, Default::default(), 1);
        c.pointer_up(mid);
        let mut out = Vec::new();
        paint(&c, &st, view_rect(), &mut out);
        // the list repeats both options after the node's own drawing
        let last_a = out
            .iter()
            .rposition(|d| matches!(d, DrawCmd::Text { text, .. } if text == "a"));
        let node_b = out
            .iter()
            .position(|d| matches!(d, DrawCmd::Text { text, .. } if text == "b"));
        assert!(last_a.is_some() && last_a > node_b);
    }

    #[test]
    fn a_reroute_is_a_single_dot() {
        let st = Style::themed();
        let mut g = Graph::new();
        g.add(NodeSpec::reroute(SocketType(1)).at(50.0, 50.0));
        let mut out = Vec::new();
        paint(&Canvas::new(g), &st, view_rect(), &mut out);
        // background and grid aside: one rounded dot, no text, no shadow
        assert_eq!(
            count(&out, |d| matches!(
                d,
                DrawCmd::Shadow { .. } | DrawCmd::Text { .. }
            )),
            0
        );
    }
}
