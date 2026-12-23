//! Navigation and lists: tabs, list view, tree row, accordion.

use std::rc::Rc;

use gui_core::Color;
use gui_style::{Animation, ExitSpace, Styled};
use gui_ui::{Element, Widget, WidgetCx, div, text};

use crate::built::{Built, WidgetExt};
use crate::icons::chevron;
use crate::theme as t;

// -------------------------------------------------------------------------- tabs

/// A tab bar. The app owns `selected`; `on_select` gets the index pressed.
pub struct Tabs<M> {
    pub(crate) labels: Vec<String>,
    pub(crate) selected: usize,
    pub(crate) on_select: Rc<dyn Fn(usize) -> M>,
}

impl<M: 'static> Widget<M> for Tabs<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let size = t::body_size(cx);
        let (selected, on_select) = (self.selected, self.on_select);
        div()
            .flex_row()
            .gap(1.0)
            .p(1.0)
            .rounded(t::radius_box())
            .bg(t::surface_deep())
            .children(self.labels.into_iter().enumerate().map(|(i, l)| {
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
                    .child(text(l).text_size(size).nowrap().text_color(if sel {
                        t::text()
                    } else {
                        t::muted()
                    }))
                    .on_click_with(move || f(i))
            }))
    }
}

/// A tab bar over `labels`.
#[track_caller]
pub fn tabs<M: 'static>(
    labels: impl IntoIterator<Item = impl Into<String>>,
    selected: usize,
    on_select: impl Fn(usize) -> M + 'static,
) -> Built<Tabs<M>, M> {
    Tabs {
        labels: labels.into_iter().map(Into::into).collect(),
        selected,
        on_select: Rc::new(on_select),
    }
    .build()
}

// --------------------------------------------------------------------- list view

/// A scrollable single-select list.
pub struct ListView<M> {
    pub(crate) items: Vec<String>,
    pub(crate) selected: Option<usize>,
    pub(crate) height: f32,
    pub(crate) on_select: Rc<dyn Fn(usize) -> M>,
}

impl<M: 'static> Widget<M> for ListView<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let size = t::body_size(cx);
        let (selected, on_select) = (self.selected, self.on_select);
        div()
            .h(self.height)
            .flex_col()
            .p(1.0)
            .gap(0.5)
            .rounded(t::radius_box())
            .bg(t::surface_deep())
            .border(1.0)
            .border_color(t::border())
            .overflow_y_scroll()
            .children(self.items.into_iter().enumerate().map(|(i, item)| {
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
                    .child(text(item).text_size(size).nowrap().text_color(t::text()))
                    .on_click_with(move || f(i))
            }))
    }
}

/// A scrollable list of `items`, `height` in scale units.
#[track_caller]
pub fn list_view<M: 'static>(
    items: impl IntoIterator<Item = impl Into<String>>,
    selected: Option<usize>,
    height: f32,
    on_select: impl Fn(usize) -> M + 'static,
) -> Built<ListView<M>, M> {
    ListView {
        items: items.into_iter().map(Into::into).collect(),
        selected,
        height,
        on_select: Rc::new(on_select),
    }
    .build()
}

// ---------------------------------------------------------------------- tree row

/// One row of a tree: a disclosure marker, indentation by depth, and a label. Give each row
/// `.id(node_id)` so state follows the node when siblings change.
pub struct TreeRow<M> {
    pub(crate) depth: usize,
    pub(crate) label: String,
    pub(crate) expanded: Option<bool>,
    pub(crate) selected: bool,
    pub(crate) msg: M,
}

impl<M: Clone + 'static> Widget<M> for TreeRow<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let marker: Element<M> = match self.expanded {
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
            .pl(1.0 + self.depth as f32 * 4.0)
            .pr(2.0)
            .rounded(1.0)
            .bg(if self.selected {
                t::accent().with_alpha(0.28)
            } else {
                Color::TRANSPARENT
            })
            .hover(|s| s.bg(t::surface_hi()))
            .focus(|s| s.border(1.0).border_color(t::focus()))
            .transition(100.0)
            .child(div().w(3.0).items_center().justify_center().child(marker))
            .child(
                text(self.label)
                    .text_size(t::body_size(cx))
                    .nowrap()
                    .text_color(t::text()),
            )
            .on_click(self.msg)
    }
}

/// A tree row at `depth`; `expanded` is `Some` for branches, `None` for leaves.
#[track_caller]
pub fn tree_row<M: Clone + 'static>(
    depth: usize,
    label: impl Into<String>,
    expanded: Option<bool>,
    selected: bool,
    msg: M,
) -> Built<TreeRow<M>, M> {
    TreeRow {
        depth,
        label: label.into(),
        expanded,
        selected,
        msg,
    }
    .build()
}

// --------------------------------------------------------------------- accordion

/// A collapsible section. The app owns `open`; `on_toggle` is sent by the header.
pub struct Accordion<M> {
    pub(crate) title: String,
    pub(crate) open: bool,
    pub(crate) body: Element<M>,
    pub(crate) on_toggle: M,
}

impl<M: Clone + 'static> Widget<M> for Accordion<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let head = div()
            .flex_row()
            .items_center()
            .justify_between()
            .h(sp.field_h)
            .px(3.0)
            .rounded(t::radius_field())
            .hover(|s| s.bg(t::surface_hi()))
            .focus(|s| s.border(2.0).border_color(t::focus()))
            .transition(100.0)
            .child(
                text(self.title)
                    .text_size(t::body_size(cx))
                    .nowrap()
                    .text_color(t::text()),
            )
            .child(chevron(if self.open { 90.0 } else { 0.0 }, 4.0))
            .on_click(self.on_toggle);
        div()
            .flex_col()
            .rounded(t::radius_box())
            .bg(t::surface())
            .border(1.0)
            .border_color(t::border())
            .overflow_hidden()
            .layout_transition(180.0)
            .child(head)
            .children(self.open.then(|| {
                div()
                    .id("body")
                    .p(3.0)
                    .enter(Animation::slide_in(0.0, -6.0, 180.0))
                    .exit(Animation::fade_out(120.0))
                    .exit_space(ExitSpace::Collapse)
                    .child(self.body)
            }))
    }
}

/// A collapsible section around `body`.
#[track_caller]
pub fn accordion<M: Clone + 'static>(
    title: impl Into<String>,
    open: bool,
    body: impl Into<Element<M>>,
    on_toggle: M,
) -> Built<Accordion<M>, M> {
    Accordion {
        title: title.into(),
        open,
        body: body.into(),
        on_toggle,
    }
    .build()
}
