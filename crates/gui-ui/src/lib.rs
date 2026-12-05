//! Elm-style UI layer.
//!
//! Data flow (semi-retained, like gpui):
//!   `update(msg)` -> mark dirty -> `view()` builds an ephemeral `Element` tree ->
//!   reconciled by key into a retained node tree + taffy layout -> `DrawCmd` list.
//! `view()` runs only after state changes; hover, focus and transitions never call it.

mod element;
mod ui;

pub use element::{Element, Overlay, Placement, div, icon, image, text};
pub use ui::{Frame, NodeKey, Ui, set_focus};

/// Window metrics handed to `view()` so layouts can respond to the available space.
/// The view is rebuilt whenever the window size changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewCx {
    /// logical px
    pub width: f32,
    pub height: f32,
    /// the window is maximized (a custom titlebar shows "restore" instead of "maximize")
    pub maximized: bool,
}

/// Tailwind's width breakpoints (min-width): `Sm` 640, `Md` 768, `Lg` 1024, `Xl` 1280.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Breakpoint {
    /// below 640
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
}

impl ViewCx {
    pub fn breakpoint(&self) -> Breakpoint {
        match self.width {
            w if w >= 1280.0 => Breakpoint::Xl,
            w if w >= 1024.0 => Breakpoint::Lg,
            w if w >= 768.0 => Breakpoint::Md,
            w if w >= 640.0 => Breakpoint::Sm,
            _ => Breakpoint::Xs,
        }
    }

    /// `cx.at_least(Breakpoint::Md)`
    pub fn at_least(&self, b: Breakpoint) -> bool {
        self.breakpoint() >= b
    }
}

/// The whole programming model. Callbacks never touch state; they only produce `Msg`s.
pub trait App {
    type Msg: 'static;
    fn update(&mut self, msg: Self::Msg);
    fn view(&self, cx: &ViewCx) -> Element<Self::Msg>;

    /// Something a named web view reported (a message from the page, a script result, ...).
    /// Turn it into a `Msg` for `update`, or `None` to ignore it.
    fn web_event(&self, _name: &str, _event: gui_core::WebEvent) -> Option<Self::Msg> {
        None
    }
}
