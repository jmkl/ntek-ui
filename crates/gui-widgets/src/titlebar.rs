//! The custom titlebar of a frameless window.

use gui_core::{Color, WindowRole};
use gui_style::Styled;
use gui_ui::{Element, Widget, WidgetCx, div, icon, text};

use crate::built::{Built, WidgetExt};
use crate::theme as t;
use gui_style::{full};

const CLOSE_SVG: &str = r#"<svg viewBox="0 0 10 10" fill="none" stroke="currentColor"
  stroke-width="1"><path d="M0 0L10 10M10 0L0 10"/></svg>"#;

/// One of the three caption buttons. It sends no message: its `window_role` makes the OS
/// treat it as the real thing (and the platform layer performs the action).
fn caption_button<M: 'static>(role: WindowRole, hover: Color, icon: Element<M>) -> Element<M> {
    div()
        .w(11.5) // 46 px, the Windows standard
        .h(full())
        .items_center()
        .justify_center()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(hover.with_alpha(0.7)))
        .transition(80.0)
        .window_role(role)
        .child(icon)
}

/// Custom titlebar for a frameless window (`WindowOptions { frameless: true }`): the title on
/// the left, your `.extra(..)` elements (search, user menu, ...) on the right, then minimize /
/// maximize (or restore) / close. Empty space and the title drag the window; double-click
/// maximizes, the edges resize, and on Windows 11 hovering the maximize button shows the snap
/// layouts. Elements with their own handlers inside the extras stay clickable.
pub struct Titlebar<M> {
    pub(crate) title: String,
    pub(crate) maximized: bool,
    pub(crate) extras: Vec<Element<M>>,
}

impl<M: 'static> Widget<M> for Titlebar<M> {
    fn view(self, _: &WidgetCx) -> Element<M> {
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
        // drawn, not a font glyph: a "×" sits on the font's baseline and never lines up with
        // the other two icons. Same 10 px box and 1 px stroke as they have.
        let close = icon(gui_core::icon_svg(CLOSE_SVG))
            .size(2.5)
            .text_color(t::text());

        div()
            .w(full())
            .h(10.0)
            .flex_row()
            .items_center()
            .bg(t::surface_lo())
            .window_drag()
            .child(
                div().px(4.0).child(
                    text(self.title)
                        .text_size(13.0)
                        .text_color(t::muted())
                        .nowrap(),
                ),
            )
            .child(div().grow(1.0))
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .gap(3.0)
                    .px(3.0)
                    .children(self.extras),
            )
            .child(caption_button(
                WindowRole::Minimize,
                t::surface_hi(),
                minimize,
            ))
            .child(caption_button(
                WindowRole::Maximize,
                t::surface_hi(),
                if self.maximized { restore } else { maximize },
            ))
            .child(caption_button(WindowRole::Close, t::danger(), close))
    }
}

/// A titlebar showing `title`. Pass `cx.maximized` from `view` so the middle button shows
/// restore when the window is maximized.
#[track_caller]
pub fn titlebar<M: 'static>(title: impl Into<String>, maximized: bool) -> Built<Titlebar<M>, M> {
    Titlebar {
        title: title.into(),
        maximized,
        extras: Vec::new(),
    }
    .build()
}

impl<M: 'static> Built<Titlebar<M>, M> {
    /// Something on the right of the title (search, user menu, ...).
    pub fn extra(mut self, el: impl Into<Element<M>>) -> Self {
        self.widget.extras.push(el.into());
        self
    }
}
