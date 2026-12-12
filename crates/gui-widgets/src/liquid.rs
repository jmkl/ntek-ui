//! Widgets of the Liquid Glass design that the basic set lacks: stepper, icon tab bar,
//! toolbar group, notification banner and tooltip. They work in every theme; under
//! [`hyper`](crate::hyper) they take the glass look.

use std::rc::Rc;

use gui_core::{Color, Icon};
use gui_style::Styled;
use gui_ui::{Element, Widget, WidgetCx, div, icon, text};

use crate::built::{Built, WidgetExt};
use crate::hyper;
use crate::icons::chevron;
use crate::theme as t;

/// A floating capsule: glass under HyperGlass, a raised surface otherwise.
fn capsule<M: 'static>(el: Element<M>, radius: f32) -> Element<M> {
    if hyper::active() {
        el.rounded(radius)
            .glass_with(hyper::pane().thin_rim(14.0).shadow(hyper::soft(0.16), 4.0, 16.0))
    } else {
        el.rounded(radius)
            .bg(t::surface_hi())
            .border(1.0)
            .border_color(t::border())
    }
}

// ---------------------------------------------------------------------------- stepper

/// A capsule with a minus, the value and a plus: `stepper(3, Msg::Count)`.
pub struct Stepper<M> {
    pub(crate) value: i32,
    pub(crate) min: i32,
    pub(crate) max: i32,
    pub(crate) on_change: Rc<dyn Fn(i32) -> M>,
}

impl<M: 'static> Widget<M> for Stepper<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let size = t::body_size(cx);
        let (v, lo, hi) = (self.value, self.min, self.max);
        let (down, up) = (self.on_change.clone(), self.on_change);
        let button = |glyph: &'static str, on: bool, f: Box<dyn Fn() -> M>| {
            div()
                .w(sp.field_h)
                .h(sp.field_h)
                .items_center()
                .justify_center()
                .rounded_full()
                .hover(|s| s.bg(t::surface_hi()))
                .active(|s| s.bg(t::surface_hover()))
                .transition(100.0)
                .child(text(glyph).text_size(size * 1.2).text_color_themed(
                    if on { t::text() } else { t::disabled_text() },
                    if on { 1.0 } else { 0.5 },
                ))
                .on_click_with(move || f())
        };
        let body = div()
            .flex_row()
            .items_center()
            .child(button(
                "\u{2212}",
                v > lo,
                Box::new(move || down((v - 1).max(lo))),
            ))
            .child(
                div().min_w(8.0).items_center().justify_center().child(
                    text(v.to_string())
                        .text_size(size)
                        .text_color_themed(t::text(), 1.0),
                ),
            )
            .child(button("+", v < hi, Box::new(move || up((v + 1).min(hi)))));
        let body = if hyper::active() {
            body.bg(hyper::control_fill())
                .border(1.0)
                .border_color(hyper::specular())
        } else {
            body.bg(t::surface_deep())
                .border(1.0)
                .border_color(t::border())
        };
        body.rounded_full()
    }
}

/// A number with minus and plus buttons (default range -999..=999).
#[track_caller]
pub fn stepper<M: 'static>(
    value: i32,
    on_change: impl Fn(i32) -> M + 'static,
) -> Built<Stepper<M>, M> {
    Stepper {
        value,
        min: -999,
        max: 999,
        on_change: Rc::new(on_change),
    }
    .build()
}

impl<M: 'static> Built<Stepper<M>, M> {
    /// The smallest and largest value.
    pub fn range(mut self, min: i32, max: i32) -> Self {
        self.widget.min = min;
        self.widget.max = max.max(min);
        self
    }
}

// ---------------------------------------------------------------------------- tab bar

/// A floating bar of icon + label tabs; the selected one sits in a tinted bubble.
pub struct TabBar<M> {
    pub(crate) items: Vec<(Icon, String)>,
    pub(crate) selected: usize,
    pub(crate) on_select: Rc<dyn Fn(usize) -> M>,
}

impl<M: 'static> Widget<M> for TabBar<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let small = t::small_size(cx);
        let (selected, on_select) = (self.selected, self.on_select);
        let bar = div().flex_row().items_center().gap(1.0).p(1.0).children(
            self.items
                .into_iter()
                .enumerate()
                .map(|(i, (glyph, label))| {
                    let f = on_select.clone();
                    let sel = i == selected;
                    let ink = if sel { t::accent() } else { t::text() };
                    div()
                        .id(i)
                        .w(16.0)
                        .py(1.5)
                        .flex_col()
                        .items_center()
                        .gap(0.5)
                        .rounded(t::radius_field())
                        .bg(if sel {
                            t::accent().with_alpha(0.20)
                        } else {
                            Color::TRANSPARENT
                        })
                        .hover(|s| s.bg(t::surface_hi()))
                        .transition(120.0)
                        .child(icon(glyph).size(5.5).text_color(ink))
                        .child(text(label).text_size(small * 0.85).nowrap().text_color(ink))
                        .on_click_with(move || f(i))
                }),
        );
        capsule(bar, t::radius_box() * 1.5)
    }
}

/// A bar of icon tabs: `tab_bar([(home, "Home"), (photos, "Photos")], self.tab, Msg::Tab)`.
#[track_caller]
pub fn tab_bar<M: 'static>(
    items: impl IntoIterator<Item = (Icon, impl Into<String>)>,
    selected: usize,
    on_select: impl Fn(usize) -> M + 'static,
) -> Built<TabBar<M>, M> {
    TabBar {
        items: items.into_iter().map(|(i, l)| (i, l.into())).collect(),
        selected,
        on_select: Rc::new(on_select),
    }
    .build()
}

// ---------------------------------------------------------------------------- toolbar

/// A capsule that groups buttons: `toolbar().child(icon_button(..)).child(icon_button(..))`.
pub struct Toolbar;

impl<M: 'static> Widget<M> for Toolbar {
    fn view(self, _: &WidgetCx) -> Element<M> {
        capsule(div().flex_row().items_center().gap(1.0).p(1.0), 9999.0)
    }
}

/// A floating group of controls.
#[track_caller]
pub fn toolbar<M: 'static>() -> Built<Toolbar, M> {
    Toolbar.build()
}

// ---------------------------------------------------------------------------- banner

/// A notification banner: an icon, a title and a line of text, and an optional close button.
pub struct Banner<M> {
    pub(crate) glyph: Icon,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) on_close: Option<M>,
}

impl<M: Clone + 'static> Widget<M> for Banner<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let size = t::body_size(cx);
        let mut row = div()
            .flex_row()
            .items_center()
            .gap(3.0)
            .px(3.0)
            .py(2.0)
            .child(
                div()
                    .size(8.0)
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(t::accent())
                    .child(icon(self.glyph).size(4.5).text_color(Color::WHITE)),
            )
            .child(
                div()
                    .flex_col()
                    .flex_1()
                    .child(
                        text(self.title)
                            .text_size(size)
                            .text_color_themed(t::text(), 1.0),
                    )
                    .child(
                        text(self.body)
                            .text_size(size * 0.86)
                            .text_color_themed(t::muted(), 0.65),
                    ),
            );
        if let Some(m) = self.on_close {
            row = row.child(
                div()
                    .size(6.0)
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .hover(|s| s.bg(t::surface_hi()))
                    .child(
                        text("\u{2715}")
                            .text_size(size * 0.8)
                            .text_color_themed(t::muted(), 0.65),
                    )
                    .on_click(m),
            );
        }
        capsule(row, t::radius_box())
    }
}

/// A notification banner. `.on_close(msg)` adds the close button.
#[track_caller]
pub fn banner<M: Clone + 'static>(
    glyph: Icon,
    title: impl Into<String>,
    body: impl Into<String>,
) -> Built<Banner<M>, M> {
    Banner {
        glyph,
        title: title.into(),
        body: body.into(),
        on_close: None,
    }
    .build()
}

impl<M: Clone + 'static> Built<Banner<M>, M> {
    /// Show a close button that sends `msg`.
    pub fn on_close(mut self, msg: M) -> Self {
        self.widget.on_close = Some(msg);
        self
    }
}

// ---------------------------------------------------------------------------- tooltip

/// A small floating label (attach it as a hover overlay, or show it inline).
pub struct Tooltip {
    pub(crate) text: String,
}

impl<M: 'static> Widget<M> for Tooltip {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let small = t::small_size(cx);
        capsule(
            div().px(3.0).py(1.0).items_center().child(
                text(self.text)
                    .text_size(small)
                    .nowrap()
                    .text_color_themed(t::text(), 1.0),
            ),
            9999.0,
        )
    }
}

/// A tooltip label.
#[track_caller]
pub fn tooltip<M: 'static>(text: impl Into<String>) -> Built<Tooltip, M> {
    Tooltip { text: text.into() }.build()
}

// ---------------------------------------------------------------------------- disclosure

/// A pill row that opens something: a label and a chevron (`Details >`).
pub struct DisclosureRow<M> {
    pub(crate) label: String,
    pub(crate) msg: M,
}

impl<M: Clone + 'static> Widget<M> for DisclosureRow<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let size = t::body_size(cx);
        let row = div()
            .flex_row()
            .items_center()
            .gap(2.0)
            .h(t::spec(cx).field_h)
            .px(4.0)
            .hover(|s| s.bg(t::surface_hi()))
            .transition(100.0)
            .child(
                text(self.label)
                    .text_size(size)
                    .nowrap()
                    .text_color_themed(t::text(), 1.0),
            )
            .child(chevron(0.0, 3.0));
        capsule(row, 9999.0).on_click(self.msg)
    }
}

/// A `label >` pill.
#[track_caller]
pub fn disclosure_row<M: Clone + 'static>(
    label: impl Into<String>,
    msg: M,
) -> Built<DisclosureRow<M>, M> {
    DisclosureRow {
        label: label.into(),
        msg,
    }
    .build()
}
