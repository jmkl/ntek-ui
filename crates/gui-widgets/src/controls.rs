//! Form controls: checkbox, radio, toggle, slider.

use std::rc::Rc;

use gui_core::Color;
use gui_style::{Animation, Styled};
use gui_ui::{Element, Widget, WidgetCx, div, icon, text};

use crate::range_slider::Commit;
use crate::built::{Built, WidgetExt};
use crate::theme as t;
use crate::tone::Tone;

pub(crate) const CHECK_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>"#;

/// The row a checkbox / radio / toggle sits in: a soft hover and focus wash.
fn control_row<M>(row_h: f32) -> Element<M> {
    div()
        .flex_row()
        .items_center()
        .gap(2.0)
        .h(row_h)
        .px(1.0)
        .rounded(1.0)
        .hover(|s| s.bg(t::surface().with_alpha(0.6)))
        .focus(|s| s.bg(t::surface()))
        .transition(110.0)
}

fn row_label<M>(cx: &WidgetCx, s: String) -> Element<M> {
    let el = text(s).text_size(t::body_size(cx)).nowrap();
    match cx.text_color() {
        Some(c) => el.text_color(c),
        None => el.text_color_themed(t::text(), 1.0),
    }
}

// ---------------------------------------------------------------------- checkbox

/// A checkbox with a label. The app owns `checked`; `on_change` gets the new value.
pub struct Checkbox<M> {
    pub(crate) label: String,
    pub(crate) checked: bool,
    pub(crate) on_change: Rc<dyn Fn(bool) -> M>,
    pub(crate) tone: Tone,
}

impl<M: 'static> Widget<M> for Checkbox<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let tone = self.tone.color();
        let hyper = crate::hyper::active();
        let (fill, edge) = match (self.checked, hyper) {
            (true, _) => (tone, tone),
            (false, true) => (crate::hyper::control_fill(), crate::hyper::specular()),
            (false, false) => (Color::TRANSPARENT, t::border_hi()),
        };
        // the mark pops in / out instead of switching
        let mark = self.checked.then(|| {
            icon(gui_core::icon_svg(CHECK_SVG))
                .id(0)
                .size(sp.mark)
                .text_color(self.tone.content())
                .enter(Animation::pop_in(0.4, 150.0))
                .exit(Animation::pop_out(0.4, 110.0))
        });
        let (checked, f) = (self.checked, self.on_change);
        control_row(sp.row_h)
            .child(
                div()
                    .size(sp.box_u)
                    .rounded(t::radius_selector())
                    .items_center()
                    .justify_center()
                    .border(if hyper { 1.0 } else { 2.0 })
                    .border_color(edge)
                    .bg(fill)
                    .transition(130.0)
                    .children(mark),
            )
            .child(row_label(cx, self.label))
            .on_click_with(move || f(!checked))
    }
}

/// A labelled checkbox.
#[track_caller]
pub fn checkbox<M: 'static>(
    label: impl Into<String>,
    checked: bool,
    on_change: impl Fn(bool) -> M + 'static,
) -> Built<Checkbox<M>, M> {
    Checkbox {
        label: label.into(),
        checked,
        on_change: Rc::new(on_change),
        tone: Tone::Primary,
    }
    .build()
}

impl<M: 'static> Built<Checkbox<M>, M> {
    /// The color of the box when checked (default `Primary`).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.widget.tone = tone;
        self
    }
}

// ------------------------------------------------------------------------- radio

/// One radio button; the app decides which of a group is `selected`.
pub struct Radio<M> {
    pub(crate) label: String,
    pub(crate) selected: bool,
    pub(crate) msg: M,
    pub(crate) tone: Tone,
}

impl<M: Clone + 'static> Widget<M> for Radio<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let tone = self.tone.color();
        let hyper = crate::hyper::active();
        let edge = match (self.selected, hyper) {
            (true, _) => tone,
            (false, true) => crate::hyper::specular(),
            (false, false) => t::border_hi(),
        };
        let dot = self.selected.then(|| {
            div()
                .id(0)
                .size(sp.mark * 0.72)
                .rounded_full()
                .bg(tone)
                .enter(Animation::pop_in(0.2, 150.0))
                .exit(Animation::pop_out(0.2, 110.0))
        });
        control_row(sp.row_h)
            .child(
                div()
                    .size(sp.box_u)
                    .rounded_full()
                    .items_center()
                    .justify_center()
                    .border(if hyper && !self.selected { 1.0 } else { 2.0 })
                    .border_color(edge)
                    .bg(if hyper && !self.selected {
                        crate::hyper::control_fill()
                    } else {
                        Color::TRANSPARENT
                    })
                    .transition(130.0)
                    .children(dot),
            )
            .child(row_label(cx, self.label))
            .on_click(self.msg)
    }
}

/// A labelled radio button.
#[track_caller]
pub fn radio<M: Clone + 'static>(
    label: impl Into<String>,
    selected: bool,
    msg: M,
) -> Built<Radio<M>, M> {
    Radio {
        label: label.into(),
        selected,
        msg,
        tone: Tone::Primary,
    }
    .build()
}

impl<M: Clone + 'static> Built<Radio<M>, M> {
    /// The color of the dot (default `Primary`).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.widget.tone = tone;
        self
    }
}

// ------------------------------------------------------------------------ toggle

/// An on/off switch with a label.
pub struct Toggle<M> {
    pub(crate) label: String,
    pub(crate) on: bool,
    pub(crate) on_change: Rc<dyn Fn(bool) -> M>,
    pub(crate) tone: Tone,
}

impl<M: 'static> Widget<M> for Toggle<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        // the thumb is at the end when on; its box glides there when the layout changes
        let sp = t::spec(cx);
        let (kw, sh_a, sh_blur) = bead();
        let hy = crate::hyper::active();
        let track = div()
            .w(if hy {
                sp.track_w.max(sp.thumb * kw * 2.0 + 1.0)
            } else {
                sp.track_w
            })
            .h(sp.track_h)
            .px(0.5)
            .flex_row()
            .items_center()
            .rounded_full()
            .bg(if self.on {
                self.tone.color()
            } else if crate::hyper::active() {
                crate::hyper::track_off()
            } else {
                t::surface_hi()
            })
            .transition(150.0)
            .child(
                div()
                    .id(0)
                    .w(sp.thumb * kw)
                    .h(sp.thumb)
                    .rounded_full()
                    .bg(Color::WHITE)
                    .shadow(0.0, 1.0, sh_blur, t::shadow().with_alpha(sh_a))
                    .group_active(move |s| {
                        // HyperGlass: the knob is glass while held
                        if kw > 1.0 {
                            s.bg(Color::TRANSPARENT).glass_with(crate::hyper::lens())
                        } else {
                            s
                        }
                    })
                    .layout_transition(150.0),
            );
        let track = if self.on { track.justify_end() } else { track };
        let (on, f) = (self.on, self.on_change);
        control_row(sp.row_h)
            .child(track)
            .child(row_label(cx, self.label))
            .on_click_with(move || f(!on))
    }
}

/// A labelled on/off switch.
#[track_caller]
pub fn toggle<M: 'static>(
    label: impl Into<String>,
    on: bool,
    on_change: impl Fn(bool) -> M + 'static,
) -> Built<Toggle<M>, M> {
    Toggle {
        label: label.into(),
        on,
        on_change: Rc::new(on_change),
        tone: Tone::Primary,
    }
    .build()
}

impl<M: 'static> Built<Toggle<M>, M> {
    /// The color of the track when on (default `Primary`).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.widget.tone = tone;
        self
    }
}

/// The knob's look: a round white knob, or in HyperGlass a flat white pill (about 1.6:1) with
/// a soft shadow and no outline. Returns (width factor, shadow alpha, shadow blur).
fn bead() -> (f32, f32, f32) {
    if crate::hyper::active() {
        (1.6, 0.30, 6.0)
    } else {
        (1.0, 1.0, 3.0)
    }
}

// ------------------------------------------------------------------------ slider

/// A horizontal slider, value in 0..=1 unless `.range(min, max)` says otherwise, optionally
/// snapping to `.step(s)`. Drag anywhere on it (the pointer stays captured
/// outside the widget), click to jump, Left / Right / Home / End from the keyboard, Esc while
/// dragging aborts and the app's own value is simply never changed. For ranges, steps and
/// labels use [`range_slider`](crate::range_slider).
pub struct Slider<M> {
    pub(crate) value: f32,
    pub(crate) on_change: Rc<dyn Fn(f32, Commit) -> M>,
    pub(crate) tone: Tone,
    pub(crate) min: f32,
    pub(crate) max: f32,
    /// 0 = continuous
    pub(crate) step: f32,
    /// double click resets to this
    pub(crate) default: Option<f32>,
    pub(crate) track_h: Option<f32>,
    pub(crate) track_r: Option<f32>,
}

/// `v`, or `fallback` when it is NaN or infinite (a NaN reaching layout or `clamp` poisons it).
pub(crate) fn finite(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

/// A usable `(min, max)`: finite, in order and not empty.
pub(crate) fn sane_range(min: f32, max: f32) -> (f32, f32) {
    let (a, b) = (finite(min, 0.0), finite(max, 1.0));
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    if b > a { (a, b) } else { (a, a + 1.0) }
}

impl<M: 'static> Widget<M> for Slider<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let (kw, sh_a, sh_blur) = bead();
        let tone = self.tone.color();
        let thumb = sp.thumb; // scale units
        let thumb_px = thumb * kw * gui_style::SCALE;
        let dflt = self.default;
        let (th, tr) = (self.track_h, self.track_r);
        let (min, max) = sane_range(self.min, self.max);
        let step = finite(self.step, 0.0);
        let span = max - min;
        let snap = move |x: f32| {
            let x = x.clamp(min, max);
            if step > 0.0 {
                (min + ((x - min) / step).round() * step).clamp(min, max)
            } else {
                x
            }
        };
        let value = snap(finite(self.value, min));
        let v = ((value - min) / span).clamp(0.0, 1.0);
        let f = self.on_change;
        let (fd, fm, fk, fu) = (f.clone(), f.clone(), f.clone(), f);
        // thumb centre travels between thumb/2 and width - thumb/2
        let at = move |e: &gui_core::PointerEvent| {
            let k = ((e.local.x - thumb_px / 2.0) / (e.size.0 - thumb_px).max(1.0)).clamp(0.0, 1.0);
            snap(min + k * span)
        };
        div()
            .w_full()
            .h(sp.thumb * 1.5)
            .flex_row()
            .items_center()
            .rounded(1.0)
            .focus(|s| s.bg(t::surface()))
            .child(
                div()
                    .id(0)
                    .flex_grow(v)
                    .basis(0.0)
                    .h(th.unwrap_or(sp.rail))
                    .rounded(tr.unwrap_or(9999.0))
                    .bg(tone)
                    .layout_transition(70.0),
            )
            .child(
                div()
                    .id(1)
                    .w(thumb * kw)
                    .h(thumb)
                    .rounded_full()
                    .bg(Color::WHITE)
                    .border(if kw > 1.0 { 0.0 } else { 2.0 })
                    .border_color(tone)
                    .shadow(0.0, 1.0, sh_blur, t::shadow().with_alpha(sh_a))
                    .group_active(move |s| {
                        // HyperGlass: glass, and a little bigger, while held
                        if kw > 1.0 {
                            s.bg(Color::TRANSPARENT)
                                .glass_with(crate::hyper::lens())
                                .scale(1.2)
                        } else {
                            s
                        }
                    })
                    .transition(150.0)
                    .layout_transition(70.0),
            )
            .child(
                div()
                    .id(2)
                    .flex_grow(1.0 - v)
                    .basis(0.0)
                    .h(th.unwrap_or(sp.rail))
                    .rounded(tr.unwrap_or(9999.0))
                    .bg(if crate::hyper::active() {
                        crate::hyper::track_off()
                    } else {
                        t::surface_hi()
                    })
                    .layout_transition(70.0),
            )
            .on_pointer_down(move |e| match dflt {
                Some(d) if e.click_count >= 2 => Some(fd(snap(d), false)),
                _ => Some(fd(at(e), false)),
            })
            .on_pointer_drag(move |e| Some(fm(at(e), false)))
            // the press or drag is over: the value in the app is the final one
            .on_pointer_up(move |_| Some(fu(value, true)))
            .on_key_down(move |k| {
                let st = if step > 0.0 { step } else { span * 0.05 };
                let to = match k.key {
                    gui_core::Key::Left => value - st,
                    gui_core::Key::Right => value + st,
                    gui_core::Key::Home => min,
                    gui_core::Key::End => max,
                    _ => return None,
                };
                Some(fk(snap(to), true))
            })
    }
}

/// A slider for a value in 0..=1 (`.range(..)` and `.step(..)` change that).
#[track_caller]
pub fn slider<M: 'static>(
    value: f32,
    on_change: impl Fn(f32, Commit) -> M + 'static,
) -> Built<Slider<M>, M> {
    Slider {
        value,
        on_change: Rc::new(on_change),
        tone: Tone::Primary,
        min: 0.0,
        max: 1.0,
        step: 0.0,
        default: None,
        track_h: None,
        track_r: None,
    }
    .build()
}

impl<M: 'static> Built<Slider<M>, M> {
    /// The value range (default 0..=1); `on_change` and `value` use it.
    pub fn range(mut self, min: f32, max: f32) -> Self {
        (self.widget.min, self.widget.max) = sane_range(min, max);
        self
    }

    /// Thickness of the rail in 4 px units (default: the theme's rail).
    pub fn track_height(mut self, units: f32) -> Self {
        self.widget.track_h = Some(units.max(0.1));
        self
    }

    /// Corner radius of the rail in 4 px units (default fully round).
    pub fn track_radius(mut self, units: f32) -> Self {
        self.widget.track_r = Some(units.max(0.0));
        self
    }

    /// Double-click the slider to reset it to `v`.
    pub fn default(mut self, v: f32) -> Self {
        self.widget.default = Some(v);
        self
    }

    /// Snap to multiples of `step` from the minimum (default 0: continuous). The arrow keys
    /// move by one step.
    pub fn step(mut self, step: f32) -> Self {
        self.widget.step = step.max(0.0);
        self
    }

    /// The color of the filled part and the thumb ring (default `Primary`).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.widget.tone = tone;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gui_core::{Event, Modifiers, MouseButton, Point, TextMeasure};
    use gui_ui::{App, Ui, ViewCx};
    use std::time::Instant;

    struct Fixed;
    impl TextMeasure for Fixed {
        fn measure(&mut self, _: &str, _: f32) -> (f32, f32) {
            (10.0, 10.0)
        }
    }

    struct Demo(f32, Vec<bool>);
    impl App for Demo {
        type Msg = (f32, bool);
        fn update(&mut self, (v, commit): (f32, bool)) {
            self.0 = v;
            self.1.push(commit);
        }
        fn view(&self, _: &ViewCx) -> Element<(f32, bool)> {
            div().size_full().flex_col().child(slider(self.0, |v, c| (v, c)))
        }
    }

    #[test]
    fn slider_follows_a_captured_drag() {
        let mut ui = Ui::new(Demo(0.0, vec![]));
        let t = Instant::now();
        let m = Modifiers::default();
        let at = |x: f32| Point { x, y: 10.0 };
        ui.paint(200.0, 100.0, &mut Fixed, t);
        // 200 px wide, 16 px thumb: centre range is 8..192
        ui.event_at(
            Event::MouseDown {
                pos: at(100.0),
                button: MouseButton::Left,
                mods: m,
            },
            t,
        );
        ui.paint(200.0, 100.0, &mut Fixed, t);
        assert!((ui.app.0 - 0.5).abs() < 0.01, "{}", ui.app.0);
        ui.event_at(Event::MouseMove(at(300.0)), t); // dragged outside the window
        assert_eq!(ui.app.0, 1.0);
        ui.event_at(Event::MouseMove(at(-50.0)), t);
        assert_eq!(ui.app.0, 0.0);
        ui.event_at(
            Event::MouseUp {
                pos: at(-50.0),
                button: MouseButton::Left,
                mods: m,
            },
            t,
        );
        // values streamed while pressed are not commits; the release is the one commit
        let log = &ui.app.1;
        assert_eq!(log.last(), Some(&true), "{log:?}");
        assert_eq!(log.iter().filter(|c| **c).count(), 1, "{log:?}");
    }
}

#[cfg(test)]
mod hardening_tests {
    use super::*;

    #[test]
    fn ranges_are_made_usable() {
        assert_eq!(sane_range(0.0, 10.0), (0.0, 10.0));
        assert_eq!(sane_range(10.0, 0.0), (0.0, 10.0));
        assert_eq!(sane_range(5.0, 5.0), (5.0, 6.0));
        assert_eq!(sane_range(f32::NAN, f32::INFINITY), (0.0, 1.0));
        assert_eq!(finite(f32::NAN, 2.0), 2.0);
    }

    #[test]
    fn a_bad_date_does_not_panic() {
        let d = crate::extras::Date {
            year: 2026,
            month: 0,
            day: 99,
        };
        let _ = d.weekday();
        let _ = crate::extras::days_in_month(2026, 13);
    }
}
