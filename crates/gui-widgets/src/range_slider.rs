//! Multi-handle range slider with pips and floating value labels (after
//! svelte-range-slider-pips). The app owns a `RangeValue`; the widget hands back a new one for
//! every change:
//!
//! ```ignore
//! w::range_slider(&self.price, |v, commit| Msg::Price(v, commit))
//!     .range(0.0, 100.0).step(5.0)
//!     .pips(Pips::Labeled).pip_step(25.0)
//!     .float(Float::Active)
//!     .format(|v| format!("${v:.0}"))
//!     .build()
//! ```

use std::rc::Rc;

use gui_core::{Color, Key, PointerEvent};
use gui_style::{Animation, SCALE, Styled};
use gui_ui::{Element, Widget, WidgetCx, div, text};

use crate::built::{Built, WidgetExt};
use crate::theme as t;

/// Whether a change ends an interaction: `false` while a handle is being dragged (a stream of values, save
/// nothing yet), `true` when the pointer is released and for every keyboard step or reset. Use it to run
/// the expensive part (a save, a search, a network call) only once.
pub type Commit = bool;

/// The handles' values (ascending) and which handle is being moved. Keep it in your state.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeValue {
    values: Vec<f32>,
    active: Option<usize>,
}

impl RangeValue {
    /// A value with one handle per entry, sorted ascending; no handle is active.
    pub fn new(values: impl Into<Vec<f32>>) -> Self {
        let mut values = values.into();
        values.sort_by(|a, b| a.total_cmp(b));
        RangeValue {
            values,
            active: None,
        }
    }

    /// One handle at `v`.
    pub fn single(v: f32) -> Self {
        Self::new(vec![v])
    }

    /// Two handles (a range); the values are put in order.
    pub fn pair(a: f32, b: f32) -> Self {
        Self::new(vec![a, b])
    }

    /// All handle values, ascending.
    pub fn values(&self) -> &[f32] {
        &self.values
    }

    /// The value of handle `i`, if there is one.
    pub fn get(&self, i: usize) -> Option<f32> {
        self.values.get(i).copied()
    }

    /// The lowest handle (0 with none).
    pub fn first(&self) -> f32 {
        self.values.first().copied().unwrap_or(0.0)
    }

    /// The highest handle (0 with none).
    pub fn last(&self) -> f32 {
        self.values.last().copied().unwrap_or(0.0)
    }

    /// The handle being dragged or last moved with the keyboard.
    pub fn active(&self) -> Option<usize> {
        self.active
    }
}

/// What the colored bar covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeFill {
    /// no fill
    None,
    /// from the start to the first handle
    Min,
    /// from the last handle to the end
    Max,
    /// between the first and the last handle
    Between,
}

/// Marks under the rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pips {
    /// no pips
    Off,
    /// ticks and labels at both ends
    Ends,
    /// a tick every `pip_step`, labels at both ends
    Steps,
    /// a tick and a label every `pip_step`
    Labeled,
    /// a tick and a label only at the values given with `.stops(..)` (the ends if there are
    /// none); the step grid gets no marks
    Stops,
    /// a tick at every step (and at every stop), but a label only at the values given with
    /// `.stops(..)` (at both ends if there are none)
    StopLabels,
}

/// The value bubble over a handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float {
    /// no bubble
    Never,
    /// over the handle being moved
    Active,
    /// over every handle
    Always,
}

/// A slider with one or more handles over a range (0..=100 and step 1 by default); build it with `range_slider`.
pub struct RangeSlider<M> {
    value: RangeValue,
    on_change: Rc<dyn Fn(RangeValue, Commit) -> M>,
    min: f32,
    max: f32,
    step: f32,
    /// `.step(..)` was called: with stops, both the step grid and the stops are landing places
    step_set: bool,
    fill: Option<RangeFill>,
    pips: Pips,
    pip_step: Option<f32>,
    float: Float,
    fmt: Rc<dyn Fn(f32) -> String>,
    stops: Vec<f32>,
    pushy: bool,
    color: Option<Color>,
    handle_color: Option<Color>,
    track: [Option<Color>; 3],
    /// rail thickness in scale units (default: the theme's rail) and its corner radius
    track_h: Option<f32>,
    track_r: Option<f32>,
    /// value a double click on handle `i` resets it to
    defaults: Vec<f32>,
}

/// A slider with one handle per value of `value` (one, two for a range, or more).
#[track_caller]
pub fn range_slider<M: 'static>(
    value: &RangeValue,
    on_change: impl Fn(RangeValue, Commit) -> M + 'static,
) -> Built<RangeSlider<M>, M> {
    RangeSlider {
        value: value.clone(),
        on_change: Rc::new(on_change),
        min: 0.0,
        max: 100.0,
        step: 1.0,
        step_set: false,
        fill: None,
        pips: Pips::Off,
        pip_step: None,
        float: Float::Active,
        fmt: Rc::new(default_format),
        stops: Vec::new(),
        pushy: false,
        color: None,
        handle_color: None,
        track: [None; 3],
        track_h: None,
        track_r: None,
        defaults: Vec::new(),
    }
    .build()
}

fn default_format(v: f32) -> String {
    if (v - v.round()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.2}").trim_end_matches('0').to_string()
    }
}

// ------------------------------------------------------------------ pure logic

/// Where values may land: a regular step, or a list of stops.
struct Grid {
    min: f32,
    max: f32,
    step: f32,
    /// sorted; when not empty it replaces the step grid
    stops: Vec<f32>,
}

impl Grid {
    fn snap(&self, v: f32) -> f32 {
        if self.stops.is_empty() {
            return snap(v, self.min, self.max, self.step);
        }
        self.stops
            .iter()
            .copied()
            .min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
            .unwrap_or(v)
    }

    /// `n` grid steps (stops) from `v`.
    fn shift(&self, v: f32, n: i32) -> f32 {
        if self.stops.is_empty() {
            return snap(v + n as f32 * self.step, self.min, self.max, self.step);
        }
        let i = self
            .stops
            .iter()
            .position(|s| (*s - v).abs() < 1e-4)
            .unwrap_or_else(|| self.stops.iter().rposition(|s| *s <= v).unwrap_or(0));
        let j = (i as i32 + n).clamp(0, self.stops.len() as i32 - 1);
        self.stops[j as usize]
    }
}

/// `stops` plus every step of the grid from `min` to `max`, sorted, without doubles.
fn with_grid(stops: &[f32], min: f32, max: f32, step: f32) -> Vec<f32> {
    let n = (((max - min) / step + 1e-4).floor() as usize).min(10_000);
    let mut v: Vec<f32> = stops.to_vec();
    v.extend((0..=n).map(|k| min + k as f32 * step));
    v.sort_by(|a, b| a.total_cmp(b));
    v.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    v
}

/// Round to the step grid and clamp.
fn snap(v: f32, min: f32, max: f32, step: f32) -> f32 {
    if step <= 0.0 {
        return v.clamp(min, max);
    }
    let n = ((v - min) / step).round();
    // trim float noise (0.1 steps)
    let s = min + n * step;
    ((s * 1e4).round() / 1e4).clamp(min, max)
}

/// The handle nearest `v`; between equal handles, the one on `v`'s side.
fn nearest(values: &[f32], v: f32) -> usize {
    let mut best = 0;
    for (i, x) in values.iter().enumerate() {
        let (db, di) = ((values[best] - v).abs(), (x - v).abs());
        if di < db || (di == db && v > *x) {
            best = i;
        }
    }
    best
}

/// Move handle `i` to `v`. Without `pushy` it stops at its neighbours; with it, it shoves them.
fn move_handle(values: &[f32], i: usize, v: f32, pushy: bool) -> Vec<f32> {
    let mut out = values.to_vec();
    if i >= out.len() {
        return out;
    }
    if pushy {
        out[i] = v;
        for j in i + 1..out.len() {
            out[j] = out[j].max(v);
        }
        for j in (0..i).rev() {
            out[j] = out[j].min(v);
        }
    } else {
        let lo = if i > 0 { out[i - 1] } else { f32::NEG_INFINITY };
        let hi = out.get(i + 1).copied().unwrap_or(f32::INFINITY);
        out[i] = v.clamp(lo, hi);
    }
    out
}

/// Pip positions: every `step` from `min`, ending exactly at `max`.
fn pip_positions(min: f32, max: f32, step: f32) -> Vec<f32> {
    let n = (((max - min) / step + 1e-4).floor() as usize).min(200);
    let mut v: Vec<f32> = (0..=n).map(|k| min + k as f32 * step).collect();
    if v.last().is_none_or(|l| *l < max - 1e-4) {
        v.push(max);
    } else if let Some(l) = v.last_mut() {
        *l = max;
    }
    v
}

// --------------------------------------------------------------------- builder

impl<M: 'static> RangeSlider<M> {
    /// The value range (default 0 ..= 100).
    pub fn range(mut self, min: f32, max: f32) -> Self {
        (self.min, self.max) = crate::controls::sane_range(min, max);
        self
    }

    /// Values snap to multiples of `step` from `min` (default 1).
    pub fn step(mut self, step: f32) -> Self {
        self.step = step.max(1e-4);
        self.step_set = true;
        self
    }

    /// What the colored bar covers (default: from the start for one handle, between two).
    pub fn fill(mut self, fill: RangeFill) -> Self {
        self.fill = Some(fill);
        self
    }

    /// Thickness of the rail in 4 px units (default: the theme's rail height).
    pub fn track_height(mut self, units: f32) -> Self {
        self.track_h = Some(units.max(0.1));
        self
    }

    /// Corner radius of the rail in 4 px units (default: fully round).
    pub fn track_radius(mut self, units: f32) -> Self {
        self.track_r = Some(units.max(0.0));
        self
    }

    /// Double-click a handle (or the rail near it) to reset it to this value. For several
    /// handles use `defaults`.
    pub fn default(mut self, v: f32) -> Self {
        self.defaults = vec![v];
        self
    }

    /// One reset value per handle, in order (see `default`).
    pub fn defaults(mut self, v: impl Into<Vec<f32>>) -> Self {
        self.defaults = v.into();
        self
    }

    /// Which marks to draw under the rail (default `Pips::Off`).
    pub fn pips(mut self, pips: Pips) -> Self {
        self.pips = pips;
        self
    }

    /// Distance between pips (default: a tenth of the range, at least `step`).
    pub fn pip_step(mut self, step: f32) -> Self {
        self.pip_step = Some(step.max(1e-4));
        self
    }

    /// When to show the value bubble over a handle (default `Float::Active`).
    pub fn float(mut self, f: Float) -> Self {
        self.float = f;
        self
    }

    /// How values are written in bubbles and pip labels: `|v| format!("{v:.0}%")`.
    pub fn format(mut self, f: impl Fn(f32) -> String + 'static) -> Self {
        self.fmt = Rc::new(f);
        self
    }

    /// Only these values can be picked, e.g. `[0.0, 12.0, 30.0, 58.0, 100.0]`: handles snap to
    /// the nearest one, the arrow keys step to the next, and the pips (if on) mark them.
    /// **With `.step(s)` as well**, the step grid stays pickable too: stops `[0, 10, 14, 29, 40]`
    /// with step 5 can land on 0, 5, 10, 14, 15, 20, 25, 29, 30, 35, 40 (the nearest of grid and
    /// stops wins, so 14 and 15 are both reachable). Spacing
    /// on the rail stays proportional to the values. The range becomes first ..= last. Pass a
    /// different list in the next `view()` to change them on the fly.
    pub fn stops(mut self, stops: impl Into<Vec<f32>>) -> Self {
        let mut s: Vec<f32> = stops.into();
        s.sort_by(|a, b| a.total_cmp(b));
        s.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        if let (Some(lo), Some(hi)) = (s.first().copied(), s.last().copied()) {
            self.min = lo;
            self.max = if hi > lo { hi } else { lo + 1.0 };
        }
        self.stops = s;
        self
    }

    /// Color of the bar left of the first handle, between the handles, and right of the last
    /// (`None` keeps the default for that part: the accent where `fill` colors it, the rail
    /// color elsewhere).
    pub fn track_colors(
        mut self,
        left: Option<Color>,
        center: Option<Color>,
        right: Option<Color>,
    ) -> Self {
        self.track = [left, center, right];
        self
    }

    /// Color of the bar left of the first handle.
    pub fn left_color(mut self, c: Color) -> Self {
        self.track[0] = Some(c);
        self
    }

    /// Color of the bar between the handles.
    pub fn center_color(mut self, c: Color) -> Self {
        self.track[1] = Some(c);
        self
    }

    /// Color of the bar right of the last handle.
    pub fn right_color(mut self, c: Color) -> Self {
        self.track[2] = Some(c);
        self
    }

    /// Outline color of the handles (default: the `color` / accent).
    pub fn handle_color(mut self, c: Color) -> Self {
        self.handle_color = Some(c);
        self
    }

    /// A handle that hits its neighbour pushes it along instead of stopping.
    pub fn pushy(mut self, on: bool) -> Self {
        self.pushy = on;
        self
    }

    /// Bar and handle color (default: the theme's accent).
    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }
}

impl<M: 'static> Widget<M> for RangeSlider<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let RangeSlider {
            value,
            on_change,
            min,
            max,
            step,
            step_set,
            fill,
            pips,
            pip_step,
            float,
            fmt,
            stops,
            pushy,
            color,
            handle_color,
            track,
            track_h,
            track_r,
            defaults,
        } = self;
        let sp = t::spec(cx);
        let disabled = cx.disabled();
        let small = t::small_size(cx);
        let accent = color.unwrap_or_else(t::accent);
        let handle_c = handle_color.unwrap_or(accent);
        let rail_c = t::surface_hi();
        let thumb = sp.thumb;
        // HyperGlass: flat white pill knobs (1.6:1), like the slider and toggle
        let kw = if crate::hyper::active() { 1.6 } else { 1.0 };
        let tw = thumb * kw;
        let half = tw * SCALE / 2.0;
        // stops alone replace the grid; stops with an explicit step add to it
        let cands = if stops.is_empty() || !step_set {
            stops.clone()
        } else {
            with_grid(&stops, min, max, step)
        };
        let grid = Rc::new(Grid {
            min,
            max,
            step,
            stops: cands.clone(),
        });
        let vals: Vec<f32> = value
            .values
            .iter()
            .map(|v| grid.snap(crate::controls::finite(*v, min)))
            .collect();
        let frac = move |v: f32| ((v - min) / (max - min)).clamp(0.0, 1.0);
        let fr: Vec<f32> = vals.iter().map(|v| frac(*v)).collect();
        let n = vals.len();
        let fill = fill.unwrap_or(match n {
            1 => RangeFill::Min,
            2 => RangeFill::Between,
            _ => RangeFill::None,
        });
        let active = value.active;

        let emit = {
            let (vals, f, grid) = (vals.clone(), on_change.clone(), grid.clone());
            move |i: usize, to: f32, act: Option<usize>, commit: Commit| -> M {
                let to = grid.snap(to);
                f(
                    RangeValue {
                        values: move_handle(&vals, i, to, pushy),
                        active: act,
                    },
                    commit,
                )
            }
        };
        let emit = Rc::new(emit);

        // ---- the bar: segments between zero-width handle slots, so a handle's centre is at
        // its value's position (the pips use the same mapping)
        let seg_color =
            |part: usize, on: bool| track[part].unwrap_or(if on { accent } else { rail_c });
        let seg = |id: usize, grow: f32, part: usize, on: bool| {
            div()
                .id(("seg", id))
                .flex_grow(grow.max(0.0))
                .basis(0.0)
                .h(track_h.unwrap_or(sp.rail))
                .rounded(track_r.unwrap_or(9999.0))
                .bg(seg_color(part, on))
                .layout_transition(200.0)
                .ease(gui_style::Easing::spring(0.3))
        };
        let mut bars = div()
            .h(thumb * 1.5)
            .px(tw / 2.0)
            .flex_row()
            .items_center();
        if n == 0 {
            bars = bars.child(seg(0, 1.0, 0, false));
        } else {
            bars = bars.child(seg(0, fr[0], 0, fill == RangeFill::Min));
            for i in 1..n {
                bars = bars.child(seg(i, fr[i] - fr[i - 1], 1, fill == RangeFill::Between));
            }
            bars = bars.child(seg(n, 1.0 - fr[n - 1], 2, fill == RangeFill::Max));
        }
        // handles sit in a second row pulled up over the bar, so they paint after every
        // segment (a later sibling of a handle would otherwise cover it)
        let row_h = thumb * 1.5;
        let mut handles = div()
            .h(row_h)
            .mt(-row_h)
            .px(tw / 2.0)
            .flex_row()
            .items_center();
        let mut at_f = 0.0;
        for i in 0..n {
            let ev = emit.clone();
            let g = grid.clone();
            let v = vals[i];
            let act = active == Some(i);
            let mut h = div()
                .id(("h", i))
                .w(if act { tw * 1.25 } else { tw })
                .h(if act { thumb * 1.25 } else { thumb })
                .rounded_full()
                .bg(Color::WHITE)
                .border(if kw > 1.0 { 0.0 } else { 2.0 })
                .border_color(handle_c)
                .shadow(
                    0.0,
                    if act { 3.0 } else { 1.0 },
                    if act { 12.0 } else if kw > 1.0 { 6.0 } else { 3.0 },
                    t::shadow().with_alpha(if kw > 1.0 && !act { 0.30 } else { 1.0 }),
                )
                // the handle grows while it is held and springs after the pointer, like
                // svelte-range-slider-pips
                .layout_transition(200.0)
                .ease(gui_style::Easing::spring(0.3))
                .focus(|s| s.border_color(t::focus()))
                .transition(100.0)
                .disabled(disabled);
            if act && kw > 1.0 {
                // HyperGlass: the held knob turns to clear glass
                h = h.bg(Color::TRANSPARENT).glass_with(crate::hyper::lens());
            }
            if !disabled {
                h = h.focusable().on_key_down(move |k| {
                    let to = match k.key {
                        Key::Left | Key::Down => g.shift(v, -1),
                        Key::Right | Key::Up => g.shift(v, 1),
                        Key::PageDown => g.shift(v, -10),
                        Key::PageUp => g.shift(v, 10),
                        Key::Home => g.min,
                        Key::End => g.max,
                        _ => return None,
                    };
                    Some(ev(i, to, Some(i), true))
                });
            }
            handles = handles
                .child(
                    div()
                        .id(("hs", i))
                        .flex_grow((fr[i] - at_f).max(0.0))
                        .basis(0.0),
                )
                .child(
                    div()
                        .id(("slot", i))
                        .w_px(0.0)
                        .h(thumb)
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .child(h),
                );
            at_f = fr[i];
        }
        handles = handles.child(
            div()
                .id(("hs", usize::MAX))
                .flex_grow((1.0 - at_f).max(0.0))
                .basis(0.0),
        );
        let mut rail = div()
            .w_full()
            .h(thumb * 1.5)
            .flex_col()
            .rounded(1.0)
            .child(bars)
            .child(handles);
        if !disabled && n > 0 {
            let at = move |e: &PointerEvent| {
                let f = ((e.local.x - half) / (e.size.0 - 2.0 * half).max(1.0)).clamp(0.0, 1.0);
                min + f * (max - min)
            };
            let (e1, e2, e3) = (emit.clone(), emit.clone(), on_change.clone());
            let (v1, v2) = (vals.clone(), vals.clone());
            let (g1, g2) = (grid.clone(), grid.clone());
            let up_vals = vals.clone();
            rail = rail
                .on_pointer_down(move |e| {
                    let to = g1.snap(at(e));
                    let i = nearest(&v1, to);
                    if e.click_count >= 2 {
                        if let Some(d) = defaults.get(i).or(defaults.first().filter(|_| v1.len() == 1)) {
                            return Some(e1(i, *d, None, true));
                        }
                    }
                    Some(e1(i, to, Some(i), false))
                })
                .on_pointer_drag(move |e| {
                    let to = g2.snap(at(e));
                    let i = active
                        .filter(|i| *i < v2.len())
                        .unwrap_or_else(|| nearest(&v2, to));
                    Some(e2(i, to, Some(i), false))
                })
                .on_pointer_up(move |_| {
                    active.map(|_| {
                        e3(
                            RangeValue {
                                values: up_vals.clone(),
                                active: None,
                            },
                            true,
                        )
                    })
                });
        }

        // ---- rows that sit at value positions: bubbles above, pips below
        let anchors = |id: &'static str, mut items: Vec<(f32, Element<M>)>, h: f32| {
            items.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut row = div().w_full().flex_row().px(tw / 2.0).h_px(h);
            let mut at = 0.0;
            for (k, (f, el)) in items.into_iter().enumerate() {
                row = row
                    .child(
                        div()
                            .id((id, 2 * k))
                            .flex_grow((f - at).max(0.0))
                            .basis(0.0),
                    )
                    .child(
                        div()
                            .id((id, 2 * k + 1))
                            .w_px(0.0)
                            .h_full()
                            .flex_col()
                            .items_center()
                            .child(el),
                    );
                at = f;
            }
            row.child(
                div()
                    .id((id, usize::MAX))
                    .flex_grow((1.0 - at).max(0.0))
                    .basis(0.0),
            )
        };

        let mut root = div().w_full().flex_col().px(2.0);
        if disabled {
            root = root.opacity(0.5);
        }
        if float != Float::Never && n > 0 {
            let bubbles: Vec<(f32, Element<M>)> = (0..n)
                .filter(|i| float == Float::Always || active == Some(*i))
                .map(|i| {
                    let bubble = div()
                        .id(("bubble", i))
                        .h(sp.box_u)
                        .px(sp.pad_x / 2.0)
                        .items_center()
                        .rounded(t::radius_field())
                        .bg(accent)
                        .enter(Animation::pop_in(0.7, 110.0))
                        .exit(Animation::pop_out(0.8, 80.0))
                        .child(
                            text(fmt(vals[i]))
                                .nowrap()
                                .text_size(small)
                                .text_color(t::color::primary_content()),
                        );
                    (fr[i], bubble)
                })
                .collect();
            root = root.child(anchors("float", bubbles, (sp.box_u + 1.0) * SCALE));
        }
        root = root.child(rail);
        if pips != Pips::Off {
            let pstep = pip_step
                .unwrap_or((max - min) / 10.0)
                .max(step)
                .max((max - min) / 200.0);
            let positions = match pips {
                Pips::Ends => vec![min, max],
                Pips::Stops if !stops.is_empty() => stops.clone(),
                Pips::Stops => vec![min, max],
                _ if !cands.is_empty() => cands.clone(),
                _ => pip_positions(min, max, pstep),
            };
            let (lo, hi) = (
                vals.iter().copied().fold(f32::INFINITY, f32::min),
                vals.iter().copied().fold(f32::NEG_INFINITY, f32::max),
            );
            let selected = |v: f32| match fill {
                RangeFill::Between => n > 0 && v >= lo - 1e-4 && v <= hi + 1e-4,
                RangeFill::Min => n > 0 && v <= lo + 1e-4,
                RangeFill::Max => n > 0 && v >= hi - 1e-4,
                RangeFill::None => vals.iter().any(|x| (x - v).abs() < 1e-4),
            };
            let items: Vec<(f32, Element<M>)> = positions
                .iter()
                .enumerate()
                .map(|(k, v)| {
                    let on = selected(*v);
                    let labeled = match pips {
                        Pips::Labeled | Pips::Ends | Pips::Stops => true,
                        Pips::StopLabels if stops.is_empty() => *v == min || *v == max,
                        Pips::StopLabels => stops.iter().any(|s| (s - v).abs() < 1e-4),
                        _ => *v == min || *v == max,
                    };
                    let c = if on { accent } else { t::border_hi() };
                    let mut col = div()
                        .id(("pip", k))
                        .flex_col()
                        .items_center()
                        .gap(0.5)
                        .child(div().w_px(1.0).h_px(4.0).bg(c));
                    if labeled {
                        col =
                            col.child(text(fmt(*v)).nowrap().text_size(small).text_color_themed(
                                if on { t::text() } else { t::muted() },
                                if on { 1.0 } else { 0.65 },
                            ));
                    }
                    (frac(*v), col)
                })
                .collect();
            root = root.child(anchors("pips", items, 4.0 + 2.0 + small * 1.4));
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod commit {
        use super::*;
        use gui_core::{Event, Modifiers, MouseButton, Point, TextMeasure};
        use gui_ui::{App, Ui, ViewCx};
        use std::time::Instant;

        struct Mono;
        impl TextMeasure for Mono {
            fn measure(&mut self, t: &str, _: f32) -> (f32, f32) {
                (t.chars().count() as f32 * 8.0, 16.0)
            }
        }

        #[derive(Clone)]
        struct Got(RangeValue, bool);

        struct A {
            v: RangeValue,
            log: Vec<bool>,
        }
        impl App for A {
            type Msg = Got;
            fn update(&mut self, m: Got) {
                self.v = m.0;
                self.log.push(m.1);
            }
            fn view(&self, _: &ViewCx) -> Element<Got> {
                div().size_full().p(2.0).child(range_slider(&self.v, Got).range(0.0, 100.0))
            }
        }

        #[test]
        fn dragging_streams_uncommitted_values_and_release_commits_once() {
            let mut ui = Ui::new(A { v: RangeValue::single(10.0), log: vec![] });
            let t = Instant::now();
            ui.paint(400.0, 200.0, &mut Mono, t);
            let m = Modifiers::default();
            let ev = |ui: &mut Ui<A>, e: Event| {
                ui.event(e);
                ui.paint(400.0, 200.0, &mut Mono, t);
            };
            // the rail's row is below the (empty) bubble row; any y inside the first 100 px that hits it works
            let y = 8.0 + 24.0 + 12.0;
            let p = |x: f32| Point { x, y };
            ev(&mut ui, Event::MouseMove(p(60.0)));
            ev(&mut ui, Event::MouseDown { pos: p(60.0), button: MouseButton::Left, mods: m });
            ev(&mut ui, Event::MouseMove(p(200.0)));
            ev(&mut ui, Event::MouseMove(p(300.0)));
            ev(&mut ui, Event::MouseUp { pos: p(300.0), button: MouseButton::Left, mods: m });
            let log = &ui.app.log;
            assert!(log.len() >= 3, "{log:?}");
            assert_eq!(log.iter().filter(|c| **c).count(), 1, "{log:?}");
            assert_eq!(log.last(), Some(&true));
            assert!(log[..log.len() - 1].iter().all(|c| !*c));
        }
    }

    #[test]
    fn snapping_and_nearest() {
        assert_eq!(snap(47.0, 0.0, 100.0, 5.0), 45.0);
        assert_eq!(snap(-3.0, 0.0, 100.0, 5.0), 0.0);
        assert_eq!(snap(0.34, 0.0, 1.0, 0.1), 0.3);
        assert_eq!(nearest(&[20.0, 80.0], 30.0), 0);
        assert_eq!(nearest(&[20.0, 80.0], 70.0), 1);
        // equal handles: the one on the pointer's side
        assert_eq!(nearest(&[50.0, 50.0], 60.0), 1);
        assert_eq!(nearest(&[50.0, 50.0], 40.0), 0);
    }

    #[test]
    fn stops_snap_and_step() {
        let g = Grid {
            min: 0.0,
            max: 100.0,
            step: 1.0,
            stops: vec![0.0, 12.0, 30.0, 58.0, 100.0],
        };
        assert_eq!(g.snap(20.0), 12.0);
        assert_eq!(g.snap(22.0), 30.0);
        assert_eq!(g.snap(78.0), 58.0);
        assert_eq!(g.snap(81.0), 100.0);
        assert_eq!(g.shift(12.0, 1), 30.0);
        assert_eq!(g.shift(12.0, -5), 0.0);
        assert_eq!(g.shift(100.0, 1), 100.0);
        assert_eq!(g.shift(30.0, 10), 100.0);
        // a value that is no stop steps from the stop below it
        assert_eq!(g.shift(40.0, 1), 58.0);
    }

    #[test]
    fn stops_with_a_step_keep_both() {
        let c = with_grid(&[0.0, 10.0, 14.0, 29.0, 40.0], 0.0, 40.0, 5.0);
        assert_eq!(
            c,
            [
                0.0, 5.0, 10.0, 14.0, 15.0, 20.0, 25.0, 29.0, 30.0, 35.0, 40.0
            ]
        );
        let g = Grid {
            min: 0.0,
            max: 40.0,
            step: 5.0,
            stops: c,
        };
        assert_eq!(g.snap(14.2), 14.0);
        assert_eq!(g.snap(14.8), 15.0);
        assert_eq!(g.snap(28.0), 29.0, "29 is nearer than 25 or 30");
        assert_eq!(g.shift(10.0, 1), 14.0, "arrow keys visit the stop too");
        assert_eq!(g.shift(14.0, 1), 15.0);
    }

    #[test]
    fn handles_stop_or_push() {
        let v = [20.0, 50.0, 80.0];
        assert_eq!(move_handle(&v, 1, 95.0, false), [20.0, 80.0, 80.0]);
        assert_eq!(move_handle(&v, 1, 5.0, false), [20.0, 20.0, 80.0]);
        assert_eq!(move_handle(&v, 0, 90.0, true), [90.0, 90.0, 90.0]);
        assert_eq!(move_handle(&v, 2, 10.0, true), [10.0, 10.0, 10.0]);
        assert_eq!(move_handle(&v, 1, 60.0, true), [20.0, 60.0, 80.0]);
    }

    #[test]
    fn pips_end_exactly_at_max() {
        assert_eq!(
            pip_positions(0.0, 100.0, 25.0),
            [0.0, 25.0, 50.0, 75.0, 100.0]
        );
        assert_eq!(
            pip_positions(0.0, 100.0, 30.0),
            [0.0, 30.0, 60.0, 90.0, 100.0]
        );
        assert_eq!(pip_positions(0.0, 10.0, 100.0), [0.0, 10.0]);
    }

    #[test]
    fn values_are_kept_sorted() {
        assert_eq!(
            RangeValue::new(vec![9.0, 1.0, 5.0]).values(),
            [1.0, 5.0, 9.0]
        );
    }
}

// ------------------------------------------------------------- on the built widget

impl<M: 'static> Built<RangeSlider<M>, M> {
    /// The value range (default 0 ..= 100).
    pub fn range(self, min: f32, max: f32) -> Self {
        self.map(|w| w.range(min, max))
    }
    /// Values snap to multiples of `step` from `min` (default 1).
    pub fn step(self, step: f32) -> Self {
        self.map(|w| w.step(step))
    }
    /// What the colored bar covers (default: from the start for one handle, between two).
    pub fn fill(self, fill: RangeFill) -> Self {
        self.map(|w| w.fill(fill))
    }
    /// Thickness of the rail in 4 px units (default: the theme's rail height).
    pub fn track_height(self, units: f32) -> Self {
        self.map(|w| w.track_height(units))
    }
    /// Corner radius of the rail in 4 px units (default: fully round).
    pub fn track_radius(self, units: f32) -> Self {
        self.map(|w| w.track_radius(units))
    }
    /// Double-click to reset the handle to `v`.
    pub fn default(self, v: f32) -> Self {
        self.map(|w| w.default(v))
    }
    /// One double-click reset value per handle.
    pub fn defaults(self, v: impl Into<Vec<f32>>) -> Self {
        self.map(|w| w.defaults(v))
    }
    /// Tick marks under the rail.
    pub fn pips(self, pips: Pips) -> Self {
        self.map(|w| w.pips(pips))
    }
    /// Distance between pips (default: a tenth of the range, at least `step`).
    pub fn pip_step(self, step: f32) -> Self {
        self.map(|w| w.pip_step(step))
    }
    /// When the value bubble shows.
    pub fn float(self, f: Float) -> Self {
        self.map(|w| w.float(f))
    }
    /// How values are written in bubbles and pip labels: `|v| format!("{v:.0}%")`.
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        self.map(|w| w.format(f))
    }
    /// Only these values can be picked; handles snap to the nearest, arrow keys step to the
    /// next, pips mark them.
    pub fn stops(self, stops: impl Into<Vec<f32>>) -> Self {
        self.map(|w| w.stops(stops))
    }
    /// Colors of the left, middle and right rail segments.
    pub fn track_colors(
        self,
        left: Option<Color>,
        center: Option<Color>,
        right: Option<Color>,
    ) -> Self {
        self.map(|w| w.track_colors(left, center, right))
    }
    /// Color of the left rail segment.
    pub fn left_color(self, c: Color) -> Self {
        self.map(|w| w.left_color(c))
    }
    /// Color of the middle rail segment.
    pub fn center_color(self, c: Color) -> Self {
        self.map(|w| w.center_color(c))
    }
    /// Color of the right rail segment.
    pub fn right_color(self, c: Color) -> Self {
        self.map(|w| w.right_color(c))
    }
    /// Outline color of the handles (default: the `color` / accent).
    pub fn handle_color(self, c: Color) -> Self {
        self.map(|w| w.handle_color(c))
    }
    /// A handle that hits its neighbour pushes it along instead of stopping.
    pub fn pushy(self, on: bool) -> Self {
        self.map(|w| w.pushy(on))
    }
    /// Bar and handle color (default: the theme's accent).
    pub fn color(self, c: Color) -> Self {
        self.map(|w| w.color(c))
    }
}
