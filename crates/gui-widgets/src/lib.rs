//! Stateless widgets: plain functions that return an `Element` built from `div` / `text`
//! and the `Styled` API. State lives in your `App`; interactions come back as messages.
//! Nothing here touches the framework internals, so they're also the reference for
//! writing your own widgets.

pub mod theme;

mod range_slider;
mod text_field;
pub use range_slider::{Float, Pips, RangeFill, RangeSlider, RangeValue, range_slider};
pub use text_field::{TextField, TextInput, text_area, text_input};

use std::rc::Rc;

use gui_core::{Color, Icon, NativeContent, WindowRole};
use gui_style::{Animation, SCALE, Styled};
use gui_ui::{Element, Overlay, Placement, ViewCx, div, icon, text};
use theme::{self as t, ColorName};
pub use theme::{Size, lg, md, sm, xl, xs};

// ------------------------------------------------------------------- web view

/// An embedded web page (WebView2). Needs the `webview` feature of `gui`; without it the
/// placeholder just stays an empty box. Size it like any element (`.h(96.0)`, `.flex_1()`).
///
/// It is a native child window: it draws above everything we render (dropdowns and tooltips
/// that overlap it are hidden behind it; a modal dialog hides it while open), takes its own
/// mouse and keyboard input, and has square corners. Changing `url` between views navigates.
pub fn webview<M>(url: impl Into<String>) -> Element<M> {
    div().bg(t::surface_deep()).native_view(NativeContent::Web {
        url: url.into(),
        name: None,
        options: Default::default(),
    })
}

/// A web view application code can control and talk to: `gui::web(name)` is its controller
/// (zoom, scripts, messages, navigation) and `App::web_event` receives what it reports.
/// Names must be unique among the views on screen.
pub fn webview_named<M>(name: impl Into<String>, url: impl Into<String>) -> Element<M> {
    div().bg(t::surface_deep()).native_view(NativeContent::Web {
        url: url.into(),
        name: Some(name.into()),
        options: Default::default(),
    })
}

// ---------------------------------------------------------------- typography

pub fn heading<M>(s: impl Into<String>) -> Element<M> {
    text(s).text_size(24.0).text_color(t::text())
}

pub fn subheading<M>(s: impl Into<String>) -> Element<M> {
    text(s).text_size(16.0).text_color(t::text())
}

pub fn label<M>(s: impl Into<String>) -> Element<M> {
    text(s).text_color(t::text())
}

pub fn muted<M>(s: impl Into<String>) -> Element<M> {
    text(s).text_size(13.0).text_color(t::muted())
}

// ------------------------------------------------------------------- buttons

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// the theme's `primary` / `primary-content`
    Primary,
    /// a quiet raised button (`base-300`)
    Secondary,
    /// no fill until hovered
    Ghost,
    /// `error` / `error-content`
    Danger,
    /// the DaisyUI colors by name: `secondary`, `accent`, `neutral`, `info`, `success`, `warning`
    Tonal(ColorName),
}

pub fn button<M: Clone + 'static>(label: impl Into<String>, msg: M) -> Element<M> {
    button_kind(ButtonKind::Primary, label, msg, false)
}

/// (rest, hover, pressed, foreground) of a button kind. Solid fills carry the theme's
/// matching `-content` color.
fn kind_colors(kind: ButtonKind) -> (Color, Color, Color, Color) {
    let solid = |n: ColorName| {
        let c = n.color();
        (
            c,
            t::lighten(c, 0.2),
            t::darken(c, 0.15),
            n.content().color(),
        )
    };
    match kind {
        ButtonKind::Primary => solid(ColorName::Primary),
        ButtonKind::Danger => solid(ColorName::Error),
        ButtonKind::Tonal(n) => solid(n),
        ButtonKind::Secondary => (t::surface_hi(), t::surface_hover(), t::surface(), t::text()),
        ButtonKind::Ghost => (Color::TRANSPARENT, t::surface(), t::surface_hi(), t::text()),
    }
}

/// The shared button box: colors, hover/press/focus states, the transition.
fn button_box<M: Clone + 'static>(kind: ButtonKind, disabled: bool) -> Element<M> {
    let (base, hover, press, _) = kind_colors(kind);
    div()
        .h(t::sz().field_h)
        .items_center()
        .justify_center()
        .rounded(t::radius_field())
        .bg(base)
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(press))
        .focus(|s| s.border(2.0).border_color(t::focus()))
        .when_disabled(|s| s.bg(t::surface()))
        .transition(120.0)
        .disabled(disabled)
}

pub fn button_kind<M: Clone + 'static>(
    kind: ButtonKind,
    label: impl Into<String>,
    msg: M,
    disabled: bool,
) -> Element<M> {
    let fg = kind_colors(kind).3;
    let sp = t::sz();
    button_box(kind, disabled)
        .px(sp.pad_x)
        .child(
            text(label)
                .text_size(sp.text)
                .nowrap()
                .text_color(fg)
                .when_disabled(|s| s.text_color(t::disabled_text())),
        )
        .on_click(msg)
}

// ------------------------------------------------------------------- icons

/// An icon from SVG text, 24px by default (`.size(5.0)` etc. resize it), colored like text:
/// `icon_svg(include_str!("house.svg")).text_color(..)`. Parsed once per `&'static str`.
pub fn svg_icon<M>(svg: &'static str) -> Element<M> {
    icon(gui_core::icon_svg(svg)).text_color(t::text())
}

/// An icon registered with `gui::core::register_icon(name, svg)` (an empty box if the name is
/// unknown).
pub fn named_icon<M>(name: &str) -> Element<M> {
    match gui_core::icon_named(name) {
        Some(i) => icon(i).text_color(t::text()),
        None => div().size(6.0),
    }
}

/// A square button showing only an icon; it recolors with the button state.
pub fn icon_button<M: Clone + 'static>(
    kind: ButtonKind,
    glyph: Icon,
    msg: M,
    disabled: bool,
) -> Element<M> {
    let fg = kind_colors(kind).3;
    let sp = t::sz();
    button_box(kind, disabled)
        .w(sp.field_h)
        .child(
            icon(glyph)
                .size(sp.icon)
                .text_color(fg)
                .when_disabled(|s| s.text_color(t::disabled_text())),
        )
        .on_click(msg)
}

/// A button with an icon before its label.
pub fn icon_label_button<M: Clone + 'static>(
    kind: ButtonKind,
    glyph: Icon,
    label: impl Into<String>,
    msg: M,
    disabled: bool,
) -> Element<M> {
    let fg = kind_colors(kind).3;
    let sp = t::sz();
    button_box(kind, disabled)
        .flex_row()
        .gap(2.0)
        .px(sp.pad_x * 0.75)
        .child(
            icon(glyph)
                .size(sp.icon)
                .text_color(fg)
                .when_disabled(|s| s.text_color(t::disabled_text())),
        )
        .child(
            text(label)
                .text_size(sp.text)
                .nowrap()
                .text_color(fg)
                .when_disabled(|s| s.text_color(t::disabled_text())),
        )
        .on_click(msg)
}

const SPINNER_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="2.5" stroke-linecap="round"><path d="M21 12a9 9 0 1 1-6.2-8.55"/></svg>"#;

/// A rotating arc (24px; `.size(..)` resizes, `.text_color(..)` recolors).
pub fn spinner<M>() -> Element<M> {
    icon(gui_core::icon_svg(SPINNER_SVG))
        .text_color(t::accent())
        .animate(Animation::spin(900.0))
}

const CHECK_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>"#;

const CHEVRON_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>"#;

/// A chevron pointing right that turns `deg` degrees (clockwise) with a short tween: disclosure
/// markers (tree rows, accordions, selects). 90 = down, -90 = up.
fn chevron<M>(deg: f32, size: f32) -> Element<M> {
    icon(gui_core::icon_svg(CHEVRON_SVG))
        .size(size)
        .text_color(t::muted())
        .rotate(deg)
        .transition(160.0)
}

/// The row a checkbox / radio / toggle sits in: a soft hover and focus wash.
fn control_row<M>() -> Element<M> {
    div()
        .flex_row()
        .items_center()
        .gap(2.0)
        .h(t::sz().row_h)
        .px(1.0)
        .rounded(1.0)
        .hover(|s| s.bg(t::surface().with_alpha(0.6)))
        .focus(|s| s.bg(t::surface()))
        .transition(110.0)
}

// ------------------------------------------------------------- form controls

pub fn checkbox<M: Clone + 'static>(
    label: impl Into<String>,
    checked: bool,
    on_change: impl Fn(bool) -> M + 'static,
) -> Element<M> {
    let sp = t::sz();
    let (fill, edge) = if checked {
        (t::accent(), t::accent())
    } else {
        (Color::TRANSPARENT, t::border_hi())
    };
    // the mark pops in / out instead of switching
    let mark = checked.then(|| {
        icon(gui_core::icon_svg(CHECK_SVG))
            .id(0)
            .size(sp.mark)
            .text_color(t::color::primary_content())
            .enter(Animation::pop_in(0.4, 150.0))
            .exit(Animation::pop_out(0.4, 110.0))
    });
    control_row()
        .child(
            div()
                .size(sp.box_u)
                .rounded(t::radius_selector())
                .items_center()
                .justify_center()
                .border(2.0)
                .border_color(edge)
                .bg(fill)
                .transition(130.0)
                .children(mark),
        )
        .child(
            text(label)
                .text_size(sp.text)
                .nowrap()
                .text_color(t::text()),
        )
        .on_click_with(move || on_change(!checked))
}

pub fn radio<M: Clone + 'static>(label: impl Into<String>, selected: bool, msg: M) -> Element<M> {
    let sp = t::sz();
    let edge = if selected {
        t::accent()
    } else {
        t::border_hi()
    };
    let dot = selected.then(|| {
        div()
            .id(0)
            .size(sp.mark * 0.72)
            .rounded_full()
            .bg(t::accent())
            .enter(Animation::pop_in(0.2, 150.0))
            .exit(Animation::pop_out(0.2, 110.0))
    });
    control_row()
        .child(
            div()
                .size(sp.box_u)
                .rounded_full()
                .items_center()
                .justify_center()
                .border(2.0)
                .border_color(edge)
                .transition(130.0)
                .children(dot),
        )
        .child(
            text(label)
                .text_size(sp.text)
                .nowrap()
                .text_color(t::text()),
        )
        .on_click(msg)
}

pub fn toggle<M: Clone + 'static>(
    label: impl Into<String>,
    on: bool,
    on_change: impl Fn(bool) -> M + 'static,
) -> Element<M> {
    // the thumb is at the end when on; its box glides there when the layout changes
    let sp = t::sz();
    let track = div()
        .w(sp.track_w)
        .h(sp.track_h)
        .px(0.5)
        .flex_row()
        .items_center()
        .rounded_full()
        .bg(if on { t::accent() } else { t::surface_hi() })
        .transition(150.0)
        .child(
            div()
                .id(0)
                .size(sp.thumb)
                .rounded_full()
                .bg(Color::WHITE)
                .shadow(0.0, 1.0, 3.0, t::shadow())
                .layout_transition(150.0),
        );
    let track = if on { track.justify_end() } else { track };
    control_row()
        .child(track)
        .child(
            text(label)
                .text_size(sp.text)
                .nowrap()
                .text_color(t::text()),
        )
        .on_click_with(move || on_change(!on))
}

// ----------------------------------------------------------------- titlebar

/// One of the three caption buttons. It sends no message: its `window_role` makes the OS
/// treat it as the real thing (and the platform layer performs the action).
fn caption_button<M: 'static>(role: WindowRole, hover: Color, icon: Element<M>) -> Element<M> {
    div()
        .w(11.5) // 46 px, the Windows standard
        .h_full()
        .items_center()
        .justify_center()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(hover.with_alpha(0.7)))
        .transition(80.0)
        .window_role(role)
        .child(icon)
}

/// Custom titlebar for a frameless window (`WindowOptions { frameless: true }`): the title on
/// the left, your `extras` (search, user menu, ...) on the right, then minimize / maximize
/// (or restore) / close. Empty space and the title drag the window; double-click maximizes,
/// the edges resize, and on Windows 11 hovering the maximize button shows the snap layouts.
/// Elements with their own handlers inside `extras` stay clickable.
pub fn titlebar<M: 'static>(
    title: impl Into<String>,
    cx: &ViewCx,
    extras: Vec<Element<M>>,
) -> Element<M> {
    let line = || div().bg(t::text());
    let minimize = div().w(2.5).h(0.25).bg(t::text());
    let maximize = div().size(2.5).border(1.0).border_color(t::text());
    // two overlapping squares: the front one in full, the back one only where it shows
    let restore = div()
        .w(2.5)
        .h(2.5)
        .child(
            div()
                .absolute()
                .left(0.0)
                .top(0.5)
                .size(2.0)
                .border(1.0)
                .border_color(t::text()),
        )
        .child(line().absolute().left(0.5).top(0.0).w(2.0).h(0.25))
        .child(line().absolute().left(2.25).top(0.0).w(0.25).h(2.0));
    let close = text("\u{d7}")
        .text_size(20.0)
        .text_color(t::text())
        .nowrap();

    div()
        .w_full()
        .h(10.0)
        .flex_row()
        .items_center()
        .bg(t::surface_lo())
        .window_drag()
        .child(
            div()
                .px(4.0)
                .child(text(title).text_size(13.0).text_color(t::muted()).nowrap()),
        )
        .child(div().grow())
        .child(
            div()
                .flex_row()
                .items_center()
                .gap(3.0)
                .px(3.0)
                .children(extras),
        )
        .child(caption_button(
            WindowRole::Minimize,
            t::surface_hi(),
            minimize,
        ))
        .child(caption_button(
            WindowRole::Maximize,
            t::surface_hi(),
            if cx.maximized { restore } else { maximize },
        ))
        .child(caption_button(WindowRole::Close, t::danger(), close))
}

// ------------------------------------------------------------------ overlays

/// Dropdown select. `width` in scale units. The app owns `open`: `on_toggle` fires when the
/// trigger is pressed and when the user clicks outside / presses Esc; `on_pick` when an option
/// is chosen (close it there too).
pub fn select<M: Clone + 'static>(
    options: &[String],
    selected: usize,
    open: bool,
    width: f32,
    on_toggle: M,
    on_pick: impl Fn(usize) -> M + 'static,
) -> Element<M> {
    let on_pick = Rc::new(on_pick);
    let sp = t::sz();
    let current = options.get(selected).cloned().unwrap_or_default();
    let list = {
        let options = options.to_vec();
        move || {
            let popup = div()
                .w(width)
                .max_h(60.0)
                .flex_col()
                .gap(0.5)
                .p(1.0)
                .rounded(t::radius_box())
                .bg(t::surface())
                .border(1.0)
                .border_color(t::border_hi())
                .shadow(0.0, 6.0, 18.0, t::shadow())
                .enter(Animation::pop_in(0.97, 120.0))
                .exit(Animation::pop_out(0.98, 90.0))
                .overflow_y_scroll()
                .children(options.iter().enumerate().map(|(i, o)| {
                    let f = on_pick.clone();
                    div()
                        .id(i)
                        .h(sp.row_h * 0.875)
                        .px(2.0)
                        .items_center()
                        .rounded(1.0)
                        .bg(if i == selected {
                            t::accent().with_alpha(0.28)
                        } else {
                            Color::TRANSPARENT
                        })
                        .hover(|s| s.bg(t::surface_hi()))
                        .focus(|s| s.border(1.0).border_color(t::focus()))
                        .transition(100.0)
                        .child(
                            text(o.clone())
                                .text_size(sp.text)
                                .nowrap()
                                .text_color(t::text()),
                        )
                        .on_click_with(move || f(i))
                }));
            popup
        }
    };
    let dismiss = on_toggle.clone();
    div()
        .w(width)
        .h(sp.field_h)
        .flex_row()
        .items_center()
        .justify_between()
        .px(sp.pad_x * 0.75)
        .rounded(t::radius_field())
        .bg(t::surface_hi())
        .border(1.0)
        .border_color(t::border())
        .hover(|s| s.bg(t::surface_hover()))
        .focus(|s| s.border(2.0).border_color(t::focus()))
        .transition(120.0)
        .child(
            text(current)
                .text_size(sp.text)
                .nowrap()
                .text_color(t::text()),
        )
        .child(chevron(if open { -90.0 } else { 90.0 }, sp.icon * 0.9))
        .on_click(on_toggle)
        .overlay_if(open, move || {
            Overlay::new(list(), Placement::Below).on_dismiss(dismiss)
        })
}

/// One row of a menu / popup list.
pub fn menu_item<M: Clone + 'static>(label: impl Into<String>, msg: M) -> Element<M> {
    let sp = t::sz();
    div()
        .h(sp.row_h)
        .px(3.0)
        .items_center()
        .rounded(1.0)
        .hover(|s| s.bg(t::surface_hi()))
        .active(|s| s.bg(t::surface_hover()))
        .focus(|s| s.border(1.0).border_color(t::focus()))
        .transition(100.0)
        .child(
            text(label)
                .text_size(sp.text)
                .nowrap()
                .text_color(t::text()),
        )
        .on_click(msg)
}

/// Popup panel for `Overlay::new(menu(..), placement)`.
pub fn menu<M>(width: f32, items: Vec<Element<M>>) -> Element<M> {
    div()
        .w(width)
        .flex_col()
        .gap(0.5)
        .p(1.0)
        .rounded(t::radius_box())
        .bg(t::surface())
        .border(1.0)
        .border_color(t::border_hi())
        .shadow(0.0, 6.0, 18.0, t::shadow())
        .enter(Animation::pop_in(0.96, 120.0))
        .exit(Animation::pop_out(0.97, 90.0))
        .children(items)
}

/// Modal dialog: centered, dims the window, traps focus, closes on Esc / outside press.
/// Attach with `.overlay_if(open, || dialog(..))` to any element.
pub fn dialog<M: Clone + 'static>(
    title: impl Into<String>,
    body: Element<M>,
    actions: Vec<Element<M>>,
    on_close: M,
) -> Overlay<M> {
    let panel = div()
        .w(96.0)
        .flex_col()
        .gap(4.0)
        .p(5.0)
        .rounded(t::radius_box() * 1.5)
        .bg(t::surface())
        .border(1.0)
        .border_color(t::border_hi())
        .shadow(0.0, 12.0, 32.0, t::shadow())
        .enter(
            Animation::new(170.0)
                .easing(gui_style::Easing::EaseOut)
                .from(|k| k.translate(0.0, 10.0).scale(0.97).opacity(0.0))
                .to(|k| k.translate(0.0, 0.0).scale(1.0).opacity(1.0)),
        )
        .exit(
            Animation::new(120.0)
                .easing(gui_style::Easing::EaseIn)
                .from(|k| k.translate(0.0, 0.0).scale(1.0).opacity(1.0))
                .to(|k| k.translate(0.0, 8.0).scale(0.98).opacity(0.0)),
        )
        .child(subheading(title))
        .child(body)
        .child(div().flex_row().justify_end().gap(2.0).children(actions));
    Overlay::new(panel, Placement::Center)
        .modal()
        .on_dismiss(on_close)
}

// ------------------------------------------------------------------- display

/// Horizontal slider, `value` in 0..=1. Drag anywhere on it (the pointer stays captured
/// outside the widget), click to jump, Left/Right/Home/End from the keyboard, Esc while
/// dragging aborts and the app's own value is simply never changed.
pub fn slider<M: 'static>(value: f32, on_change: impl Fn(f32) -> M + 'static) -> Element<M> {
    let sp = t::sz();
    let thumb = sp.thumb; // scale units
    let thumb_px = thumb * SCALE;
    let v = value.clamp(0.0, 1.0);
    let f = Rc::new(on_change);
    let (fd, fm, fk) = (f.clone(), f.clone(), f);
    // thumb centre travels between thumb/2 and width - thumb/2
    let at = move |e: &gui_core::PointerEvent| {
        ((e.local.x - thumb_px / 2.0) / (e.size.0 - thumb_px).max(1.0)).clamp(0.0, 1.0)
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
                .h(sp.rail)
                .rounded_full()
                .bg(t::accent())
                .layout_transition(70.0),
        )
        .child(
            div()
                .id(1)
                .size(thumb)
                .rounded_full()
                .bg(Color::WHITE)
                .border(2.0)
                .border_color(t::accent())
                .shadow(0.0, 1.0, 3.0, t::shadow())
                .layout_transition(70.0),
        )
        .child(
            div()
                .id(2)
                .flex_grow(1.0 - v)
                .basis(0.0)
                .h(sp.rail)
                .rounded_full()
                .bg(t::surface_hi())
                .layout_transition(70.0),
        )
        .on_pointer_down(move |e| Some(fd(at(e))))
        .on_pointer_drag(move |e| Some(fm(at(e))))
        .on_key_down(move |k| {
            let step = 0.05;
            let to = match k.key {
                gui_core::Key::Left => v - step,
                gui_core::Key::Right => v + step,
                gui_core::Key::Home => 0.0,
                gui_core::Key::End => 1.0,
                _ => return None,
            };
            Some(fk(to.clamp(0.0, 1.0)))
        })
}

/// `fraction` in 0..=1. Display only; use `slider` for input.
pub fn progress<M>(fraction: f32, color: Color) -> Element<M> {
    let f = fraction.clamp(0.0, 1.0);
    div()
        .w_full()
        .h(t::sz().rail * 4.0 / 3.0)
        .rounded_full()
        .bg(t::surface_hi())
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w_frac(f)
                .rounded_full()
                .bg(color)
                .layout_transition(280.0),
        )
}

pub fn badge<M>(label: impl Into<String>, color: Color) -> Element<M> {
    let sp = t::sz();
    div()
        .h(sp.box_u)
        .px(sp.pad_x / 2.0)
        .items_center()
        .rounded_full()
        .bg(color.with_alpha(0.18))
        .child(text(label).nowrap().text_size(sp.text_sm).text_color(color))
}

/// `size` in scale units (`8.0` = 32 px).
pub fn avatar<M>(initials: impl Into<String>, size: f32, color: Color) -> Element<M> {
    div()
        .size(size)
        .rounded_full()
        .bg(color)
        .items_center()
        .justify_center()
        .child(
            text(initials)
                .nowrap()
                .text_size(size * SCALE * 0.4)
                .text_color(Color::WHITE),
        )
}

pub fn separator<M>() -> Element<M> {
    div().w_full().h_px(1.0).bg(t::border())
}

pub fn separator_v<M>() -> Element<M> {
    div().h_full().w_px(1.0).bg(t::border())
}

/// Empty bordered surface to put things in.
pub fn panel<M>() -> Element<M> {
    div()
        .flex_col()
        .gap(3.0)
        .p(4.0)
        .rounded(t::radius_box())
        .bg(t::surface())
        .border(1.0)
        .border_color(t::border())
}

pub fn card<M>(title: impl Into<String>, body: Element<M>) -> Element<M> {
    panel().child(subheading(title)).child(body)
}

// ---------------------------------------------------------------- navigation

pub fn tabs<M: Clone + 'static>(
    labels: &[&str],
    selected: usize,
    on_select: impl Fn(usize) -> M + 'static,
) -> Element<M> {
    let on_select = Rc::new(on_select);
    let sp = t::sz();
    div()
        .flex_row()
        .gap(1.0)
        .p(1.0)
        .rounded(t::radius_box())
        .bg(t::surface_deep())
        .children(labels.iter().enumerate().map(|(i, l)| {
            let f = on_select.clone();
            let sel = i == selected;
            div()
                .id(i)
                .h(sp.row_h)
                .px(sp.pad_x)
                .items_center()
                .justify_center()
                .rounded(t::radius_field())
                .bg(if sel {
                    t::surface_hi()
                } else {
                    Color::TRANSPARENT
                })
                .hover(|s| s.bg(t::surface()))
                .focus(|s| s.border(2.0).border_color(t::focus()))
                .transition(120.0)
                .child(text(*l).text_size(sp.text).nowrap().text_color(if sel {
                    t::text()
                } else {
                    t::muted()
                }))
                .on_click_with(move || f(i))
        }))
}

/// Scrollable single-select list. `height` in scale units.
pub fn list_view<M: Clone + 'static>(
    items: &[String],
    selected: Option<usize>,
    height: f32,
    on_select: impl Fn(usize) -> M + 'static,
) -> Element<M> {
    let on_select = Rc::new(on_select);
    div()
        .h(height)
        .flex_col()
        .p(1.0)
        .gap(0.5)
        .rounded(t::radius_box())
        .bg(t::surface_deep())
        .border(1.0)
        .border_color(t::border())
        .overflow_y_scroll()
        .children(items.iter().enumerate().map(|(i, item)| {
            let f = on_select.clone();
            div()
                .id(i)
                .h(7.0)
                .px(2.0)
                .items_center()
                .rounded(1.0)
                .bg(if selected == Some(i) {
                    t::accent().with_alpha(0.28)
                } else {
                    Color::TRANSPARENT
                })
                .hover(|s| s.bg(t::surface_hi()))
                .focus(|s| s.border(1.0).border_color(t::focus()))
                .transition(100.0)
                .child(text(item.clone()).nowrap().text_color(t::text()))
                .on_click_with(move || f(i))
        }))
}

/// One row of a tree. `expanded`: `Some` for branches, `None` for leaves. Give each row
/// `.id(node_id)` so state follows the node when siblings change.
pub fn tree_row<M: Clone + 'static>(
    depth: usize,
    label: impl Into<String>,
    expanded: Option<bool>,
    selected: bool,
    msg: M,
) -> Element<M> {
    let marker: Element<M> = match expanded {
        Some(open) => chevron(if open { 90.0 } else { 0.0 }, 3.0),
        None => div()
            .size(1.0)
            .rounded_full()
            .bg(t::muted().with_alpha(0.5)),
    };
    div()
        .h(7.0)
        .flex_row()
        .items_center()
        .gap(1.5)
        .pl(1.0 + depth as f32 * 4.0)
        .pr(2.0)
        .rounded(1.0)
        .bg(if selected {
            t::accent().with_alpha(0.28)
        } else {
            Color::TRANSPARENT
        })
        .hover(|s| s.bg(t::surface_hi()))
        .focus(|s| s.border(1.0).border_color(t::focus()))
        .transition(100.0)
        .child(div().w(3.0).items_center().justify_center().child(marker))
        .child(text(label).nowrap().text_color(t::text()))
        .on_click(msg)
}

pub fn accordion<M: Clone + 'static>(
    title: impl Into<String>,
    open: bool,
    body: Element<M>,
    on_toggle: M,
) -> Element<M> {
    let head = div()
        .flex_row()
        .items_center()
        .justify_between()
        .h(t::field_h())
        .px(3.0)
        .rounded(t::radius_field())
        .hover(|s| s.bg(t::surface_hi()))
        .focus(|s| s.border(2.0).border_color(t::focus()))
        .transition(100.0)
        .child(text(title).nowrap().text_color(t::text()))
        .child(chevron(if open { 90.0 } else { 0.0 }, 4.0))
        .on_click(on_toggle);
    div()
        .flex_col()
        .rounded(t::radius_box())
        .bg(t::surface())
        .border(1.0)
        .border_color(t::border())
        .overflow_hidden()
        .layout_transition(180.0)
        .child(head)
        .children(open.then(|| {
            div()
                .id("body")
                .p(3.0)
                .enter(Animation::slide_in(0.0, -6.0, 180.0))
                .exit(Animation::fade_out(120.0))
                .exit_space(gui_style::ExitSpace::Collapse)
                .child(body)
        }))
}

// ---------------------------------------------------------------------- data

/// Static table. `weights` give relative column widths.
pub fn table<M>(headers: &[&str], rows: &[Vec<String>], weights: &[f32]) -> Element<M> {
    let total: f32 = weights.iter().sum();
    let cell = |s: &str, i: usize, color: Color| -> Element<M> {
        div()
            .w_frac(weights[i] / total)
            .px(3.0)
            .child(text(s.to_string()).text_color(color))
    };
    let head = div()
        .flex_row()
        .items_center()
        .h(8.0)
        .bg(t::surface_hi())
        .children(
            headers
                .iter()
                .enumerate()
                .map(|(i, h)| cell(h, i, t::muted()).id(i)),
        );
    div()
        .flex_col()
        .rounded(t::radius_box())
        .overflow_hidden()
        .border(1.0)
        .border_color(t::border())
        .child(head)
        .children(rows.iter().enumerate().map(|(r, row)| {
            div()
                .id(r)
                .flex_row()
                .items_center()
                .h(8.0)
                .bg(if r % 2 == 0 {
                    t::surface()
                } else {
                    t::surface_lo()
                })
                .hover(|s| s.bg(t::surface_hi()))
                .transition(100.0)
                .children(
                    row.iter()
                        .enumerate()
                        .map(|(i, c)| cell(c, i, t::text()).id(i)),
                )
        }))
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

    struct Demo(f32);
    impl App for Demo {
        type Msg = f32;
        fn update(&mut self, v: f32) {
            self.0 = v;
        }
        fn view(&self, _: &ViewCx) -> Element<f32> {
            div().size_full().flex_col().child(slider(self.0, |v| v))
        }
    }

    #[test]
    fn slider_follows_a_captured_drag() {
        let mut ui = Ui::new(Demo(0.0));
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
        ui.event_at(Event::MouseMove(at(150.0)), t); // released: no more changes
        assert_eq!(ui.app.0, 0.0);
    }

    #[derive(Clone)]
    enum SMsg {
        Toggle,
        Pick(usize),
    }
    struct Sel {
        open: bool,
        sel: usize,
    }
    impl App for Sel {
        type Msg = SMsg;
        fn update(&mut self, m: SMsg) {
            match m {
                SMsg::Toggle => self.open = !self.open,
                SMsg::Pick(i) => {
                    self.sel = i;
                    self.open = false;
                }
            }
        }
        fn view(&self, _: &ViewCx) -> Element<SMsg> {
            let opts: Vec<String> = (0..4).map(|i| format!("opt {i}")).collect();
            div().size_full().flex_col().child(select(
                &opts,
                self.sel,
                self.open,
                40.0,
                SMsg::Toggle,
                SMsg::Pick,
            ))
        }
    }

    #[test]
    fn select_opens_picks_and_closes() {
        let mut ui = Ui::new(Sel {
            open: false,
            sel: 0,
        });
        let t = Instant::now();
        let m = Modifiers::default();
        let click = |ui: &mut Ui<Sel>, x: f32, y: f32| {
            for e in [
                Event::MouseDown {
                    pos: Point { x, y },
                    button: MouseButton::Left,
                    mods: m,
                },
                Event::MouseUp {
                    pos: Point { x, y },
                    button: MouseButton::Left,
                    mods: m,
                },
            ] {
                ui.event_at(e, t);
                ui.paint(300.0, 300.0, &mut Fixed, t);
            }
        };
        ui.paint(300.0, 300.0, &mut Fixed, t);
        click(&mut ui, 10.0, 10.0); // trigger (h 36)
        assert!(ui.app.open);
        // popup starts at 36 + 4 gap + 4 padding; rows are 28 px with 2 px gap
        click(&mut ui, 20.0, 40.0 + 28.0 + 2.0 + 10.0); // second option
        assert_eq!(ui.app.sel, 1);
        assert!(!ui.app.open);
        click(&mut ui, 10.0, 10.0);
        click(&mut ui, 250.0, 250.0); // outside: dismiss
        assert!(!ui.app.open);
    }

    #[test]
    fn titlebar_marks_drag_area_and_caption_buttons() {
        use gui_core::WindowRole::*;
        struct Bar(bool);
        impl App for Bar {
            type Msg = ();
            fn update(&mut self, _: ()) {}
            fn view(&self, cx: &ViewCx) -> Element<()> {
                let _ = self.0;
                div()
                    .size_full()
                    .flex_col()
                    .child(titlebar("title", cx, vec![button("Extra", ())]))
            }
        }
        let mut ui = Ui::new(Bar(false));
        let t = Instant::now();
        ui.paint(600.0, 300.0, &mut Fixed, t);
        let role = |x: f32, y: f32| ui.window_role_at(Point { x, y });
        // 40 px tall; buttons are 46 px wide, flush right
        assert_eq!(role(300.0, 20.0), Some(Drag)); // empty space
        assert_eq!(role(5.0, 5.0), Some(Drag)); // title text
        assert_eq!(role(600.0 - 20.0, 20.0), Some(Close));
        assert_eq!(role(600.0 - 46.0 - 20.0, 20.0), Some(Maximize));
        assert_eq!(role(600.0 - 92.0 - 20.0, 20.0), Some(Minimize));
        assert_eq!(role(300.0, 100.0), None); // below the bar
        // the extras button is real, clickable UI inside the drag region
        let extra = role(600.0 - 138.0 - 20.0, 20.0);
        assert_eq!(extra, None);
    }

    // ---------------------------------------------------------- sizes & range slider

    struct Range(RangeValue);
    impl App for Range {
        type Msg = RangeValue;
        fn update(&mut self, v: RangeValue) {
            self.0 = v;
        }
        fn view(&self, _: &ViewCx) -> Element<RangeValue> {
            div().size_full().flex_col().child(
                range_slider(&self.0, |v| v)
                    .range(0.0, 100.0)
                    .step(5.0)
                    .pips(Pips::Labeled)
                    .pip_step(25.0)
                    .float(Float::Always)
                    .build(),
            )
        }
    }

    fn rects(ui: &mut Ui<Range>, t: Instant) -> Vec<gui_core::Rect> {
        let f = ui.paint(300.0, 120.0, &mut Fixed, t);
        f.cmds
            .iter()
            .filter_map(|c| match c {
                gui_core::DrawCmd::Rect { rect, color, .. } if *color == Color::WHITE => {
                    Some(*rect)
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn handles_line_up_with_the_pips() {
        let t = Instant::now();
        let mut ui = Ui::new(Range(RangeValue::pair(25.0, 75.0)));
        let handles = rects(&mut ui, t);
        assert_eq!(handles.len(), 2, "{handles:?}");
        let f = ui.paint(300.0, 120.0, &mut Fixed, t);
        // pip ticks are 1 x 4 px rects
        let ticks: Vec<f32> = f
            .cmds
            .iter()
            .filter_map(|c| match c {
                gui_core::DrawCmd::Rect { rect, .. } if rect.w == 1.0 && rect.h == 4.0 => {
                    Some(rect.x + 0.5)
                }
                _ => None,
            })
            .collect();
        assert_eq!(ticks.len(), 5, "{ticks:?}");
        for (h, tick) in [(&handles[0], ticks[1]), (&handles[1], ticks[3])] {
            let c = h.x + h.w / 2.0;
            assert!((c - tick).abs() < 1.0, "handle at {c}, pip at {tick}");
        }
        // the first pip sits at the thumb's centre when the handle is at the minimum
        assert!((ticks[0] - (8.0 + 8.0)).abs() < 1.0, "{ticks:?}");
    }

    #[test]
    fn a_press_grabs_the_nearest_handle_and_the_drag_keeps_it() {
        let t = Instant::now();
        let m = Modifiers::default();
        let mut ui = Ui::new(Range(RangeValue::pair(25.0, 75.0)));
        ui.paint(300.0, 120.0, &mut Fixed, t);
        let rail_y = {
            let h = rects(&mut ui, t);
            h[0].y + h[0].h / 2.0
        };
        let at = |x: f32| Point { x, y: rail_y };
        // rail spans 8..292 (root padding 8); centres run 16..284: x=240 is about 83
        ui.event_at(
            Event::MouseDown {
                pos: at(240.0),
                button: MouseButton::Left,
                mods: m,
            },
            t,
        );
        ui.paint(300.0, 120.0, &mut Fixed, t);
        assert_eq!(ui.app.0.active(), Some(1));
        assert!((ui.app.0.last() - 85.0).abs() < 0.1, "{:?}", ui.app.0);
        assert_eq!(ui.app.0.first(), 25.0);
        // dragging far left stops at the other handle instead of switching to it
        ui.event_at(Event::MouseMove(at(0.0)), t);
        assert_eq!(ui.app.0.values(), [25.0, 25.0]);
        assert_eq!(ui.app.0.active(), Some(1));
        ui.event_at(
            Event::MouseUp {
                pos: at(0.0),
                button: MouseButton::Left,
                mods: m,
            },
            t,
        );
        assert_eq!(ui.app.0.active(), None);
    }

    #[test]
    fn sizes_scale_widgets_around_the_theme_size() {
        let md = Size::Md.spec();
        assert_eq!((md.field_h, md.box_u, md.track_w), (9.0, 5.0, 9.0));
        let (sm, lg) = (Size::Sm.spec(), Size::Lg.spec());
        assert!(sm.field_h < md.field_h && md.field_h < lg.field_h);
        assert!(sm.text <= md.text && md.text < lg.text);
        assert!(Size::Xs.spec().field_h < sm.field_h && lg.field_h < Size::Xl.spec().field_h);
        // the ambient size reaches the widgets built inside the scope, then goes back
        Size::Lg.of(|| assert_eq!(t::size(), Size::Lg));
        assert_eq!(t::size(), Size::Md);
    }

    #[test]
    fn handles_paint_after_every_bar_segment() {
        let t = Instant::now();
        let mut ui = Ui::new(Range(RangeValue::pair(25.0, 75.0)));
        let f = ui.paint(300.0, 120.0, &mut Fixed, t);
        let rects: Vec<(usize, gui_core::Rect, Color)> = f
            .cmds
            .iter()
            .enumerate()
            .filter_map(|(i, c)| match c {
                gui_core::DrawCmd::Rect { rect, color, .. } if rect.h >= 6.0 => {
                    Some((i, *rect, *color))
                }
                _ => None,
            })
            .collect();
        let last_bar = rects
            .iter()
            .filter(|r| r.2 != Color::WHITE)
            .map(|r| r.0)
            .max();
        let first_handle = rects
            .iter()
            .filter(|r| r.2 == Color::WHITE)
            .map(|r| r.0)
            .min();
        assert!(first_handle > last_bar, "{rects:?}");
    }
}
