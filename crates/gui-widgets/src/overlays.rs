//! Popups: select, menu, dialog.

use std::rc::Rc;

use gui_style::{Animation, Styled};
use gui_ui::{Element, Overlay, Placement, Widget, WidgetCx, div, text};

use crate::built::{Built, WidgetExt};
use crate::icons::chevron;
use crate::text::subheading;
use crate::theme as t;

// ------------------------------------------------------------------------ select

/// A dropdown select. The app owns `open` and `selected`: `on_toggle` fires when the trigger
/// is pressed and when the user clicks outside or presses Esc; `on_pick` when an option is
/// chosen (close it there too).
pub struct Select<M> {
    pub(crate) options: Vec<String>,
    pub(crate) selected: usize,
    pub(crate) open: bool,
    pub(crate) width: f32,
    pub(crate) on_toggle: Option<M>,
    pub(crate) on_pick: Option<Rc<dyn Fn(usize) -> M>>,
}

impl<M: Clone + 'static> Widget<M> for Select<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let size = t::body_size(cx);
        let current = self.options.get(self.selected).cloned().unwrap_or_default();
        let Select {
            options,
            selected,
            open,
            width,
            on_toggle,
            on_pick,
        } = self;
        let list = move || {
            let popup = t::glass_surface(
                div()
                    .w(width)
                    .max_h(60.0)
                    .flex_col()
                    .gap(0.5)
                    .p(1.0)
                    .rounded(if crate::hyper::active() {
                        4.0
                    } else {
                        t::radius_box()
                    })
                    .bg(t::surface())
                    .border(if crate::hyper::active() { 0.0 } else { 1.0 })
                    .border_color(t::border_hi())
                    .shadow(0.0, 6.0, 18.0, t::shadow())
                    .enter(Animation::pop_in(0.97, 120.0))
                    .exit(Animation::pop_out(0.98, 90.0))
                    .overflow_y_scroll()
                    .children(options.iter().enumerate().map(|(i, o)| {
                        let f = on_pick.clone();
                        let row = div()
                            .id(i)
                            .h(sp.row_h * 0.875)
                            .px(2.0)
                            .items_center()
                            .rounded(if crate::hyper::active() { 9999.0 } else { 1.0 })
                            .bg(if i == selected {
                                t::accent().with_alpha(0.28)
                            } else {
                                gui_core::Color::TRANSPARENT
                            })
                            .hover(|s| {
                                s.bg(if crate::hyper::active() {
                                    crate::hyper::fill(1)
                                } else {
                                    t::surface_hi()
                                })
                            })
                            .focus(|s| s.border(1.0).border_color(t::focus()))
                            .transition(100.0)
                            .child(
                                text(o.clone())
                                    .text_size(size)
                                    .nowrap()
                                    .text_color_themed(t::text(), 1.0),
                            );
                        match f {
                            Some(f) => row.on_click_with(move || f(i)),
                            None => row,
                        }
                    })),
            );
            popup
        };
        let dismiss = on_toggle.clone();
        let trigger = div()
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
            .child(text(current).text_size(size).nowrap().text_color_themed(t::text(), 1.0))
            .child(chevron(if open { -90.0 } else { 90.0 }, sp.icon * 0.9));
        let trigger = match on_toggle {
            Some(m) => trigger.on_click(m),
            None => trigger,
        };
        trigger.overlay_if(open, move || {
            let o = Overlay::new(list(), Placement::Below);
            match dismiss {
                Some(m) => o.on_dismiss(m),
                None => o,
            }
        })
    }
}

/// A select over `options`. Chain `.selected(i)`, `.open(b)`, `.on_toggle(msg)`,
/// `.on_pick(f)`; `.width(units)` sizes it (default 44).
#[track_caller]
pub fn select<M: Clone + 'static>(
    options: impl IntoIterator<Item = impl Into<String>>,
) -> Built<Select<M>, M> {
    Select {
        options: options.into_iter().map(Into::into).collect(),
        selected: 0,
        open: false,
        width: 44.0,
        on_toggle: None,
        on_pick: None,
    }
    .build()
}

impl<M: Clone + 'static> Built<Select<M>, M> {
    /// The index of the chosen option.
    pub fn selected(mut self, i: usize) -> Self {
        self.widget.selected = i;
        self
    }

    /// Whether the popup list is showing (the app owns this).
    pub fn open(mut self, open: bool) -> Self {
        self.widget.open = open;
        self
    }

    /// Sent when the trigger is pressed and when the popup is dismissed (outside click, Esc).
    pub fn on_toggle(mut self, msg: M) -> Self {
        self.widget.on_toggle = Some(msg);
        self
    }

    /// Sent with the index of the option the user picked.
    pub fn on_pick(mut self, f: impl Fn(usize) -> M + 'static) -> Self {
        self.widget.on_pick = Some(Rc::new(f));
        self
    }

    /// Width in scale units (4 px each).
    pub fn width(mut self, units: f32) -> Self {
        self.widget.width = units;
        self
    }
}

// -------------------------------------------------------------------------- menu

/// One row of a menu / popup list.
pub struct MenuItem<M> {
    pub(crate) label: String,
    pub(crate) msg: M,
}

impl<M: Clone + 'static> Widget<M> for MenuItem<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        div()
            .h(sp.row_h)
            .px(3.0)
            .items_center()
            .rounded(if crate::hyper::active() { 9999.0 } else { 1.0 })
            .hover(|s| {
                s.bg(if crate::hyper::active() {
                    crate::hyper::fill(1)
                } else {
                    t::surface_hi()
                })
            })
            .active(|s| s.bg(t::surface_hover()))
            .focus(|s| s.border(1.0).border_color(t::focus()))
            .transition(100.0)
            .child(
                text(self.label)
                    .text_size(t::body_size(cx))
                    .nowrap()
                    .text_color_themed(t::text(), 1.0),
            )
            .on_click(self.msg)
    }
}

/// A menu row that sends `msg` when clicked.
#[track_caller]
pub fn menu_item<M: Clone + 'static>(label: impl Into<String>, msg: M) -> Built<MenuItem<M>, M> {
    MenuItem {
        label: label.into(),
        msg,
    }
    .build()
}

/// A popup panel of rows: `Overlay::new(menu(items), Placement::BelowEnd)`.
pub struct Menu<M> {
    pub(crate) items: Vec<Element<M>>,
    pub(crate) width: f32,
}

impl<M: 'static> Widget<M> for Menu<M> {
    fn view(self, _: &WidgetCx) -> Element<M> {
        t::glass_surface(
            div()
                .w(self.width)
                .flex_col()
                .gap(0.5)
                .p(1.0)
                .rounded(if crate::hyper::active() {
                    4.0
                } else {
                    t::radius_box()
                })
                .bg(t::surface())
                .border(if crate::hyper::active() { 0.0 } else { 1.0 })
                .border_color(t::border_hi())
                .shadow(0.0, 6.0, 18.0, t::shadow())
                .enter(Animation::pop_in(0.96, 120.0))
                .exit(Animation::pop_out(0.97, 90.0))
                .children(self.items),
        )
    }
}

/// A menu of `items` (use [`menu_item`]); `.width(units)` sizes it (default 48).
#[track_caller]
pub fn menu<M: 'static, E: Into<Element<M>>>(
    items: impl IntoIterator<Item = E>,
) -> Built<Menu<M>, M> {
    Menu {
        items: items.into_iter().map(Into::into).collect(),
        width: 48.0,
    }
    .build()
}

impl<M: 'static> Built<Menu<M>, M> {
    /// Width in scale units (4 px each).
    pub fn width(mut self, units: f32) -> Self {
        self.widget.width = units;
        self
    }
}

// ------------------------------------------------------------------------ dialog

/// A modal dialog: centered, dims the window, traps focus, closes on Esc or an outside
/// press. Attach it with `.overlay_if(open, || dialog(..).into_overlay())`.
pub struct Dialog<M> {
    pub(crate) title: String,
    pub(crate) body: Element<M>,
    pub(crate) actions: Vec<Element<M>>,
    pub(crate) on_close: M,
    pub(crate) width: f32,
}

impl<M: Clone + 'static> Widget<M> for Dialog<M> {
    fn view(self, _: &WidgetCx) -> Element<M> {
        t::glass_surface(
            div()
                .w(self.width)
                .flex_col()
                .gap(4.0)
                .p(5.0)
                .rounded(if crate::hyper::active() {
                    5.0
                } else {
                    t::radius_box() * 1.5
                })
                .bg(t::surface())
                .border(if crate::hyper::active() { 0.0 } else { 1.0 })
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
                .child(subheading(self.title))
                .child(self.body)
                .child(
                    div()
                        .flex_row()
                        .justify_end()
                        .gap(2.0)
                        .children(self.actions),
                ),
        )
    }
}

/// A dialog with a title and body; `on_close` is sent on Esc and on an outside press.
#[track_caller]
pub fn dialog<M: Clone + 'static>(
    title: impl Into<String>,
    body: impl Into<Element<M>>,
    on_close: M,
) -> Built<Dialog<M>, M> {
    Dialog {
        title: title.into(),
        body: body.into(),
        actions: Vec::new(),
        on_close,
        width: 96.0,
    }
    .build()
}

impl<M: Clone + 'static> Built<Dialog<M>, M> {
    /// A button (or anything) in the row at the bottom, right-aligned.
    pub fn action(mut self, el: impl Into<Element<M>>) -> Self {
        self.widget.actions.push(el.into());
        self
    }

    /// Width in scale units (default 96).
    pub fn width(mut self, units: f32) -> Self {
        self.widget.width = units;
        self
    }

    /// As the modal overlay to attach with `Element::overlay` / `overlay_if`.
    pub fn into_overlay(self) -> Overlay<M> {
        let on_close = self.widget.on_close.clone();
        Overlay::new(self.into_element(), Placement::Center)
            .modal()
            .on_dismiss(on_close)
    }
}
