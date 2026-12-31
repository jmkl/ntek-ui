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
use gui_style::{full, px};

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

/// Marks under the rail: small arrows you can click, and the value in a tooltip. Clicking one moves the
/// nearest handle to it. There is never a mark per step, however fine the step is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pips {
    /// no marks
    Off,
    /// an arrow at each end
    Ends,
    /// an arrow every `pip_step`
    Steps,
    /// an arrow with its value written under it every `pip_step` (keep the number of marks small, or the
    /// labels run into each other)
    Labeled,
    /// an arrow at each value given with `.stops(..)` (the ends if there are none)
    Stops,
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

/// The pip arrow: an upward triangle.
const ARROW_SVG: &str =
    r#"<svg viewBox="0 0 8 6"><path d="M4 0 8 6H0z" fill="currentColor"/></svg>"#;

/// With Shift held: how close (px) the pointer must be to a stop for the handle to jump onto it.
const STOP_PULL_PX: f32 = 10.0;

/// Width of the clickable area around a pip arrow, px.
const PIP_HIT: f32 = 18.0;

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
    seg_cols: Vec<Color>,
    /// rail thickness in scale units (default: the theme's rail) and its corner radius
    track_h: Option<f32>,
    track_r: Option<f32>,
    /// value a double click on handle `i` resets it to
    defaults: Vec<f32>,
    /// names this slider's handles for focus (`uid#i`): the call site
    uid: String,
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
        seg_cols: Vec::new(),
        track_h: None,
        track_r: None,
        defaults: Vec::new(),
        uid: {
            let l = std::panic::Location::caller();
            format!("range-slider@{}:{}:{}", l.file(), l.line(), l.column())
        },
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

/// Where values may land: a regular step, a list of stops, or both. Nothing here grows with the range:
/// snapping is O(log stops) and the step grid is arithmetic.
struct Grid {
    min: f32,
    max: f32,
    step: f32,
    /// sorted; the declared stops (not the step grid)
    stops: Vec<f32>,
    /// the step grid can be picked too (always without stops; with stops only after `.step(..)`)
    on_grid: bool,
}

impl Grid {
    fn nearest_stop(&self, v: f32) -> Option<f32> {
        let i = self.stops.partition_point(|s| *s < v);
        let hi = self.stops.get(i).copied();
        let lo = i.checked_sub(1).and_then(|j| self.stops.get(j)).copied();
        match (lo, hi) {
            (Some(l), Some(h)) => Some(if (v - l) <= (h - v) { l } else { h }),
            (l, h) => l.or(h),
        }
    }

    #[cfg(test)]
    fn snap(&self, v: f32) -> f32 {
        let grid = self.on_grid.then(|| snap(v, self.min, self.max, self.step));
        match (grid, self.nearest_stop(v)) {
            (Some(g), Some(s)) => {
                if (s - v).abs() <= (g - v).abs() {
                    s
                } else {
                    g
                }
            }
            (Some(g), None) => g,
            (None, Some(s)) => s,
            (None, None) => v.clamp(self.min, self.max),
        }
    }

    /// Where a free drag lands: just the step's resolution (never a stop).
    fn free(&self, v: f32) -> f32 {
        snap(v, self.min, self.max, self.step)
    }

    /// Hold Shift: a stop within `pull` (value units, `STOP_PULL_PX` worth) captures the handle;
    /// elsewhere the drag stays free. On a long range one px is many steps, so the pull is
    /// what makes a stop easy to land on.
    fn snap_stop(&self, v: f32, pull: f32) -> f32 {
        match self.nearest_stop(v) {
            Some(s) if (s - v).abs() <= pull => s,
            _ => self.free(v),
        }
    }

    /// The next landing place above (`up`) or below `v`, or `v` itself at the end.
    fn next(&self, v: f32, up: bool) -> f32 {
        const EPS: f32 = 1e-4;
        let stop = if up {
            self.stops.iter().copied().find(|s| *s > v + EPS)
        } else {
            self.stops.iter().rev().copied().find(|s| *s < v - EPS)
        };
        let grid = self.on_grid.then(|| {
            let k = (v - self.min) / self.step;
            let g = if up {
                self.min + ((k + EPS).floor() + 1.0) * self.step
            } else {
                self.min + ((k - EPS).ceil() - 1.0) * self.step
            };
            snap(g, self.min, self.max, self.step)
        });
        let grid = grid.filter(|g| if up { *g > v + EPS } else { *g < v - EPS });
        match (stop, grid) {
            (Some(a), Some(b)) => {
                if up {
                    a.min(b)
                } else {
                    a.max(b)
                }
            }
            (a, b) => a.or(b).unwrap_or(v),
        }
    }

    /// `n` landing places from `v`.
    fn shift(&self, v: f32, n: i32) -> f32 {
        if self.stops.is_empty() {
            return snap(v + n as f32 * self.step, self.min, self.max, self.step);
        }
        let mut v = v;
        for _ in 0..n.unsigned_abs() {
            let w = self.next(v, n > 0);
            if w == v {
                break;
            }
            v = w;
        }
        v
    }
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

    /// Landing places to jump between, e.g. `[0.0, 12.0, 30.0, 58.0, 100.0]`. A drag is free
    /// (it only keeps the `.step(..)` resolution); **hold Shift while dragging and a stop
    /// within 10 px pulls the handle onto it** (also if Shift goes down mid-drag). The arrow keys step to the next stop (or the next step if that is nearer),
    /// a click on a pip arrow moves the nearest handle onto its stop, and the pips (if on) mark
    /// them. Spacing on the rail stays proportional to the values. The range becomes first ..= last. Pass a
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

    /// One color per bar segment, left to right: with `n` handles there are `n + 1` segments
    /// (left of the first handle, between each pair, right of the last). A segment past the end
    /// of the list falls back to `track_colors` / the default. Wins over `left_color` etc.
    pub fn segment_colors(mut self, colors: impl Into<Vec<Color>>) -> Self {
        self.seg_cols = colors.into();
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
            seg_cols,
            track_h,
            track_r,
            defaults,
            uid,
        } = self;
        let sp = t::spec(cx);
        let disabled = cx.disabled();
        let small = t::small_size(cx);
        let accent = color.unwrap_or_else(t::accent);
        let handle_c = handle_color.unwrap_or(accent);
        let rail_c = t::surface_hi();
        let thumb = sp.thumb;
        let tw = thumb;
        let half = tw * SCALE / 2.0;
        // stops alone replace the grid; stops with an explicit step add to it
        let grid = Rc::new(Grid {
            min,
            max,
            step,
            stops: stops.clone(),
            on_grid: stops.is_empty() || step_set,
        });
        let vals: Vec<f32> = value
            .values
            .iter()
            .map(|v| grid.free(crate::controls::finite(*v, min)))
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
            let (vals, f) = (vals.clone(), on_change.clone());
            move |i: usize, to: f32, act: Option<usize>, commit: Commit| -> M {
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
        let seg_color = |id: usize, part: usize, on: bool| {
            seg_cols
                .get(id)
                .copied()
                .or(track[part])
                .unwrap_or(if on { accent } else { rail_c })
        };
        let seg = |id: usize, grow: f32, part: usize, on: bool| {
            div()
                .id(("seg", id))
                .grow(grow.max(0.0))
                .basis(0.0)
                .h(track_h.unwrap_or(sp.rail))
                .rounded(track_r.unwrap_or(9999.0))
                .bg(seg_color(id, part, on))
        };
        let mut bars = div().h(thumb * 1.5).px(tw / 2.0).flex_row().items_center();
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
                .name(format!("{uid}#{i}"))
                .w(tw)
                .h(thumb)
                .rounded_full()
                .bg(Color::WHITE)
                .border(2.0)
                .border_color(handle_c)
                .shadow(
                    0.0,
                    if act { 3.0 } else { 1.0 },
                    if act { 12.0 } else { 3.0 },
                    t::shadow(),
                )
                // the handle grows while it is held: a paint-only scale, so dragging never re-runs layout
                .scale(if act { 1.25 } else { 1.0 })
                .focus(|s| s.border_color(t::focus()))
                .transition(120.0)
                .disabled(disabled);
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
                .child(div().id(("hs", i)).grow((fr[i] - at_f).max(0.0)).basis(0.0))
                .child(
                    div()
                        .id(("slot", i))
                        .w(px(0.0))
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
                .grow((1.0 - at_f).max(0.0))
                .basis(0.0),
        );
        let mut rail = div()
            .w(full())
            .h(thumb * 1.5)
            .flex_col()
            .rounded(1.0)
            .child(bars)
            .child(handles);
        if !disabled && n > 0 {
            // the value under the pointer: free (the step's resolution), or onto the nearest stop
            // while Shift is held
            let at = move |e: &PointerEvent, g: &Grid| {
                let w = (e.size.0 - 2.0 * half).max(1.0);
                let f = ((e.local.x - half) / w).clamp(0.0, 1.0);
                let raw = min + f * (max - min);
                if e.mods.shift {
                    g.snap_stop(raw, STOP_PULL_PX * (max - min) / w)
                } else {
                    g.free(raw)
                }
            };
            let focus_names: Vec<String> = (0..n).map(|i| format!("{uid}#{i}")).collect();
            let (e1, e2, e3) = (emit.clone(), emit.clone(), on_change.clone());
            let (v1, v2) = (vals.clone(), vals.clone());
            let (g1, g2) = (grid.clone(), grid.clone());
            let up_vals = vals.clone();
            rail = rail
                .on_pointer_down(move |e| {
                    let to = at(e, &g1);
                    let i = nearest(&v1, to);
                    // arrow keys then act on the handle that was just taken
                    gui_ui::set_focus(focus_names[i].clone());
                    if e.click_count >= 2 {
                        if let Some(d) = defaults
                            .get(i)
                            .or(defaults.first().filter(|_| v1.len() == 1))
                        {
                            return Some(e1(i, *d, None, true));
                        }
                    }
                    Some(e1(i, to, Some(i), false))
                })
                .on_pointer_drag(move |e| {
                    let to = at(e, &g2);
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
        // `slot`: px width of each item's box (0: it overflows centred; wider: it can be hit, and negative margins keep the
        // flow width at 0 so the item is still centred on its value)
        let anchors = |id: &'static str, mut items: Vec<(f32, Element<M>)>, h: f32, slot: f32| {
            items.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut row = div().w(full()).flex_row().px(tw / 2.0).h(px(h));
            let mut at = 0.0;
            for (k, (f, el)) in items.into_iter().enumerate() {
                row = row
                    .child(div().id((id, 2 * k)).grow((f - at).max(0.0)).basis(0.0))
                    .child(
                        div()
                            .id((id, 2 * k + 1))
                            .w(px(slot))
                            .ml(-slot / SCALE / 2.0)
                            .mr(-slot / SCALE / 2.0)
                            .h(full())
                            .flex_col()
                            .items_center()
                            .child(el),
                    );
                at = f;
            }
            row.child(
                div()
                    .id((id, usize::MAX))
                    .grow((1.0 - at).max(0.0))
                    .basis(0.0),
            )
        };

        let mut root = div().w(full()).flex_col().px(2.0);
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
            root = root.child(anchors("float", bubbles, (sp.box_u + 1.0) * SCALE, 0.0));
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
                _ if !stops.is_empty() => stops.clone(),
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
            let arrow = gui_core::icon_svg(ARROW_SVG);
            let labeled = pips == Pips::Labeled;
            let items: Vec<(f32, Element<M>)> = positions
                .iter()
                .enumerate()
                .map(|(k, v)| {
                    let (v, on) = (*v, selected(*v));
                    let c = if on { accent } else { t::border_hi() };
                    let mut col = div()
                        .id(("pip", k))
                        .w(px(PIP_HIT))
                        .flex_col()
                        .items_center()
                        .gap(0.5)
                        .rounded(2.0)
                        .tooltip(fmt(v))
                        .child(
                            gui_ui::icon(arrow.clone())
                                .tint(c)
                                .w(px(8.0))
                                .h(px(6.0))
                                .mt(0.5),
                        );
                    if labeled {
                        col = col.child(text(fmt(v)).nowrap().text_size(small).text_color(if on {
                            t::text()
                        } else {
                            t::muted()
                        }));
                    }
                    if !disabled && n > 0 {
                        col = col
                            .cursor(gui_core::CursorIcon::Pointer)
                            .hover(move |s| s.bg(accent.with_alpha(0.18)));
                    }
                    (frac(v), col)
                })
                .collect();
            let h = 6.0 + 4.0 + if labeled { small * 1.4 } else { 0.0 };
            let mut row = anchors("pips", items, h, PIP_HIT);
            if !disabled && n > 0 {
                // A click near an arrow moves the nearest handle there. It is handled on the row (a
                // full-width box) rather than on each arrow, whose own box is centred on the value and
                // overlaps its neighbours' spacing; same pixel mapping as the rail.
                let (ev, vs) = (emit.clone(), vals.clone());
                row = row.on_pointer_down(move |e| {
                    let span = (e.size.0 - 2.0 * half).max(1.0);
                    let x = e.local.x - half;
                    let (best, d) = positions
                        .iter()
                        .map(|p| (*p, (frac(*p) * span - x).abs()))
                        .min_by(|a, b| a.1.total_cmp(&b.1))?;
                    (d <= PIP_HIT / 2.0 + 2.0).then(|| ev(nearest(&vs, best), best, None, true))
                });
            }
            root = root.child(row);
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
                div()
                    .size(full())
                    .p(2.0)
                    .child(range_slider(&self.v, Got).range(0.0, 100.0))
            }
        }

        #[test]
        fn dragging_streams_uncommitted_values_and_release_commits_once() {
            let mut ui = Ui::new(A {
                v: RangeValue::single(10.0),
                log: vec![],
            });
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
            ev(
                &mut ui,
                Event::MouseDown {
                    pos: p(60.0),
                    button: MouseButton::Left,
                    mods: m,
                },
            );
            ev(&mut ui, Event::MouseMove(p(200.0)));
            ev(&mut ui, Event::MouseMove(p(300.0)));
            ev(
                &mut ui,
                Event::MouseUp {
                    pos: p(300.0),
                    button: MouseButton::Left,
                    mods: m,
                },
            );
            let log = &ui.app.log;
            assert!(log.len() >= 3, "{log:?}");
            assert_eq!(log.iter().filter(|c| **c).count(), 1, "{log:?}");
            assert_eq!(log.last(), Some(&true));
            assert!(log[..log.len() - 1].iter().all(|c| !*c));
        }
    }

    #[test]
    fn the_pip_arrow_is_a_valid_svg() {
        gui_core::Icon::from_svg(ARROW_SVG).expect("ARROW_SVG parses");
    }

    #[test]
    fn segment_colors_are_one_per_segment() {
        let v = RangeValue::new(vec![20.0, 50.0, 80.0]);
        let cols = vec![Color::WHITE, Color::BLACK, Color::WHITE, Color::BLACK];
        let w = range_slider::<()>(&v, |_, _| ()).segment_colors(cols.clone());
        assert_eq!(w.widget.seg_cols, cols);
    }

    mod pips {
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
            commits: usize,
        }
        impl App for A {
            type Msg = Got;
            fn update(&mut self, m: Got) {
                self.v = m.0;
                self.commits += m.1 as usize;
            }
            fn view(&self, _: &ViewCx) -> Element<Got> {
                div().size(full()).p(2.0).child(
                    range_slider(&self.v, Got)
                        .range(0.0, 4096.0)
                        .step(5.0)
                        .stops([0.0, 1872.0, 2497.0, 4096.0])
                        .pips(Pips::Stops),
                )
            }
        }

        #[test]
        fn a_big_range_draws_a_few_commands_and_an_arrow_click_moves_the_nearest_handle() {
            let mut ui = Ui::new(A {
                v: RangeValue::pair(1540.0, 2790.0),
                commits: 0,
            });
            let t = Instant::now();
            let f = ui.paint(600.0, 200.0, &mut Mono, t);
            assert!(
                f.cmds.len() < 60,
                "{} commands: one per step would be ~800",
                f.cmds.len()
            );
            let m = Modifiers::default();
            // The arrows are drawn just under the rail (y about 58); press along that row until one reacts.
            'scan: for y in (61..66).step_by(2) {
                for x in (20..580).step_by(3) {
                    let mut probe = Ui::new(A {
                        v: RangeValue::pair(1540.0, 2790.0),
                        commits: 0,
                    });
                    probe.paint(600.0, 200.0, &mut Mono, t);
                    let p = Point {
                        x: x as f32,
                        y: y as f32,
                    };
                    probe.event(Event::MouseMove(p));
                    probe.event(Event::MouseDown {
                        pos: p,
                        button: MouseButton::Left,
                        mods: m,
                    });
                    probe.event(Event::MouseUp {
                        pos: p,
                        button: MouseButton::Left,
                        mods: m,
                    });
                    probe.paint(600.0, 200.0, &mut Mono, t);
                    if probe.app.v.values() != [1540.0, 2790.0] {
                        ui = probe;
                        break 'scan;
                    }
                }
            }
            // an arrow is a stop: exactly one handle moved there, and it counts as one finished change
            let v = ui.app.v.values().to_vec();
            let moved: Vec<_> = v
                .iter()
                .zip([1540.0, 2790.0])
                .filter(|(a, b)| *a != b)
                .collect();
            assert_eq!(moved.len(), 1, "{v:?}");
            assert!([0.0, 1872.0, 2497.0, 4096.0].contains(moved[0].0), "{v:?}");
            assert_eq!(
                ui.app.commits, 1,
                "a click on an arrow is one finished change"
            );
        }

        #[test]
        fn pressing_the_rail_focuses_the_taken_handle_so_the_arrow_keys_work() {
            use gui_core::{Key, KeyEvent};
            let t = Instant::now();
            let m = Modifiers::default();
            let mut done = false;
            for y in (36..60).step_by(2) {
                let mut ui = Ui::new(A {
                    v: RangeValue::pair(1540.0, 2790.0),
                    commits: 0,
                });
                ui.paint(600.0, 200.0, &mut Mono, t);
                let p = Point {
                    x: 150.0,
                    y: y as f32,
                };
                ui.event(Event::MouseMove(p));
                ui.event(Event::MouseDown {
                    pos: p,
                    button: MouseButton::Left,
                    mods: m,
                });
                ui.event(Event::MouseUp {
                    pos: p,
                    button: MouseButton::Left,
                    mods: m,
                });
                ui.paint(600.0, 200.0, &mut Mono, t);
                if ui.app.v.values()[0] == 1540.0 {
                    continue; // missed the rail
                }
                let after = ui.app.v.values().to_vec();
                ui.paint(600.0, 200.0, &mut Mono, t);
                ui.event(Event::KeyDown(KeyEvent {
                    key: Key::Right,
                    mods: m,
                    repeat: false,
                }));
                ui.paint(600.0, 200.0, &mut Mono, t);
                let now = ui.app.v.values().to_vec();
                assert!(
                    now[0] > after[0],
                    "Right moved nothing: {after:?} -> {now:?}"
                );
                assert_eq!(now[1], after[1], "only the focused handle moves");
                done = true;
                break;
            }
            assert!(done, "never hit the rail");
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
            on_grid: false,
        };
        assert_eq!(g.snap(20.0), 12.0);
        assert_eq!(g.snap(22.0), 30.0);
        assert_eq!(g.snap(78.0), 58.0);
        assert_eq!(g.snap(81.0), 100.0);
        assert_eq!(g.shift(12.0, 1), 30.0);
        assert_eq!(g.shift(12.0, -5), 0.0);
        assert_eq!(g.shift(100.0, 1), 100.0);
        assert_eq!(g.shift(30.0, 10), 100.0);
        // a value that is no stop steps to the next stop
        assert_eq!(g.shift(40.0, 1), 58.0);
        assert_eq!(g.shift(40.0, -1), 30.0);
    }

    #[test]
    fn stops_with_a_step_keep_both() {
        let g = Grid {
            min: 0.0,
            max: 40.0,
            step: 5.0,
            stops: vec![0.0, 10.0, 14.0, 29.0, 40.0],
            on_grid: true,
        };
        assert_eq!(g.snap(14.2), 14.0);
        assert_eq!(g.snap(14.8), 15.0);
        assert_eq!(g.snap(28.0), 29.0, "29 is nearer than 25 or 30");
        assert_eq!(g.snap(500.0), 40.0);
        // arrow keys visit grid and stops, in order
        let mut v = 0.0;
        let mut seen = vec![v];
        for _ in 0..10 {
            v = g.shift(v, 1);
            seen.push(v);
        }
        assert_eq!(
            seen,
            [
                0.0, 5.0, 10.0, 14.0, 15.0, 20.0, 25.0, 29.0, 30.0, 35.0, 40.0
            ]
        );
        assert_eq!(g.shift(40.0, 1), 40.0);
        assert_eq!(g.shift(14.0, -1), 10.0);
        assert_eq!(g.shift(15.0, -2), 10.0);
    }

    #[test]
    fn a_huge_range_costs_nothing_per_step() {
        // 0..4096 step 5 with four stops: snapping is arithmetic plus a binary search
        let g = Grid {
            min: 0.0,
            max: 4096.0,
            step: 5.0,
            stops: vec![0.0, 1872.0, 2497.0, 4096.0],
            on_grid: true,
        };
        assert_eq!(g.snap(1871.0), 1872.0);
        // a free drag keeps the step's resolution and ignores stops; Shift picks the nearest stop
        assert_eq!(g.free(1871.0), 1870.0);
        // ~10 px on a 4096 range is a pull of about 40 units
        assert_eq!(g.snap_stop(1840.0, 40.0), 1872.0);
        assert_eq!(g.snap_stop(1800.0, 40.0), 1800.0, "too far: still free");
        assert_eq!(g.snap(1000.0), 1000.0);
        assert_eq!(g.snap(4095.0), 4095.0, "on the grid");
        assert_eq!(g.snap(4098.0), 4096.0);
        assert_eq!(g.shift(1870.0, 1), 1872.0);
        assert_eq!(g.shift(1872.0, 1), 1875.0);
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
    /// Stops to jump between: Shift+drag is pulled onto stops within 10 px, arrow keys step to the next, a
    /// click on a pip arrow moves the nearest handle there.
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
    /// One color per bar segment, left to right (`n + 1` segments for `n` handles).
    pub fn segment_colors(self, colors: impl Into<Vec<Color>>) -> Self {
        let colors = colors.into();
        self.map(move |w| w.segment_colors(colors.clone()))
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
