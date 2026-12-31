//! Elm-style UI layer.
//!
//! Data flow (semi-retained, like gpui):
//!   `update(msg)` -> mark dirty -> `view()` builds an ephemeral `Element` tree ->
//!   reconciled by key into a retained node tree + taffy layout -> `DrawCmd` list.
//! `view()` runs only after state changes; hover, focus and transitions never call it.

#![warn(missing_docs)]

mod element;
mod keys;
mod toast;
mod ui;
mod widget;

pub use element::{
    Element, Overlay, Placement, Plugin, Trigger, component, div, icon, image, text, virtual_grid,
    virtual_list, virtual_list_with,
};
pub use keys::{Action, Keymap, Nav};
pub use toast::{
    Toast, ToastKind, ToastTheme, clear_toasts, dismiss_toast, set_toast_theme, toast,
};
pub use ui::{
    AnimHandle, Frame, NodeKey, Ui, animation, rect_of, scroll_delta, scroll_direction, set_focus,
};
pub use widget::{Widget, WidgetCx};

/// Window metrics handed to `view()` so layouts can respond to the available space.
/// The view is rebuilt whenever the window size changes.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewCx {
    /// logical px
    pub width: f32,
    /// window height, logical px
    pub height: f32,
    /// the window is maximized (a custom titlebar shows "restore" instead of "maximize")
    pub maximized: bool,
    /// the `.name(..)` of the element that has keyboard focus right now (`None`: nothing is
    /// focused, or the focused element has no name). Prefer `has_focus`.
    pub focused: Option<String>,
}

/// Tailwind's width breakpoints (min-width): `Sm` 640, `Md` 768, `Lg` 1024, `Xl` 1280.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Breakpoint {
    /// below 640
    Xs,
    /// width 640 or more (and below 768)
    Sm,
    /// width 768 or more (and below 1024)
    Md,
    /// width 1024 or more (and below 1280)
    Lg,
    /// width 1280 or more
    Xl,
}

impl ViewCx {
    /// Whether the element named `name` (`.name(..)` / `.name(..)`) has keyboard focus
    /// now. The view is rebuilt when focus moves, so it can style itself by this:
    /// `if cx.has_focus("search") { .. }`.
    pub fn has_focus(&self, name: &str) -> bool {
        self.focused.as_deref() == Some(name)
    }

    /// The breakpoint for the current `width`.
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
    /// The message type produced by event handlers and consumed by `update`.
    type Msg: 'static;
    /// Apply a message to the app state; the view is rebuilt afterwards.
    fn update(&mut self, msg: Self::Msg);
    /// Describe the UI for the current state; `cx` has the window size for responsive layouts.
    fn view(&self, cx: &ViewCx) -> Element<Self::Msg>;

    /// Keyboard shortcuts, asked on every key press, before the focused element's own
    /// `on_key_down` (plain keys stay out of text fields unless bound with `.typing()`).
    fn keys(&self) -> Keymap<Self::Msg> {
        Keymap::new()
    }

    /// The user clicked the tray icon or chose one of its menu items (see `gui_core::tray`).
    fn tray_event(&self, _event: gui_core::TrayEvent) -> Option<Self::Msg> {
        None
    }

    /// The window became the active one (`true`) or lost that to another window or app
    /// (`false`). Focus moving into a web view inside the window does not count as a loss.
    /// The first event arrives when the window is first activated; ask
    /// `gui::window().is_focused()` for the state before that.
    fn window_focus(&self, _focused: bool) -> Option<Self::Msg> {
        None
    }

    /// A named web view reported something; the default ignores it.
    fn web_event(&self, _name: &str, _event: gui_core::WebEvent) -> Option<Self::Msg> {
        None
    }

    /// Files were dropped onto the window at `pos` (logical px); the default ignores them.
    fn drop_files(
        &self,
        _paths: &[std::path::PathBuf],
        _pos: gui_core::Point,
    ) -> Option<Self::Msg> {
        None
    }
}
