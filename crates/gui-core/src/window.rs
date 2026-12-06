//! Window control from application code: size, position, always-on-top, title, backdrop.
//!
//! The platform backend installs the real implementation; `window()` is then callable from
//! anywhere on the UI thread, typically from `update`:
//!
//! ```ignore
//! Msg::Pin(on) => gui::window().set_topmost(on),
//! Msg::Wide => gui::window().set_size(1280.0, 720.0),
//! ```
//!
//! Setters take effect right after the current `update` returns (they can't run inside the
//! window procedure), so a getter called in the same `update` still shows the old value.
//! With no window installed (headless tests) every call is a harmless no-op.
//! Sizes and positions are logical px.

use std::cell::{Cell, RefCell};

/// System material drawn behind the window's content. Anything but `Opaque` needs the window
/// to be created with `WindowOptions::transparent`, a Windows 11 22H2+ system, and a UI that
/// leaves its background transparent where the material should show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    /// Plain window: the UI paints everything.
    #[default]
    Opaque,
    /// Mica: subtle, wallpaper-tinted (main windows).
    Mica,
    /// Acrylic: blurred see-through (transient surfaces, flyouts).
    Acrylic,
    /// Mica Alt: stronger tint (windows with a tabbed titlebar).
    Tabbed,
}

/// What the backend provides. All methods have no-op defaults.
pub trait WindowControl {
    /// client area, logical px
    fn size(&self) -> (f32, f32) {
        (0.0, 0.0)
    }
    fn set_size(&self, _w: f32, _h: f32) {}
    /// top-left of the window frame on the virtual screen, logical px
    fn position(&self) -> (f32, f32) {
        (0.0, 0.0)
    }
    fn set_position(&self, _x: f32, _y: f32) {}
    fn center(&self) {}
    fn set_topmost(&self, _on: bool) {}
    fn is_topmost(&self) -> bool {
        false
    }
    fn set_title(&self, _title: &str) {}
    /// the system drop shadow of a frameless window
    fn set_undecorated_shadow(&self, _on: bool) {}
    fn has_undecorated_shadow(&self) -> bool {
        false
    }
    fn minimize(&self) {}
    fn maximize(&self) {}
    fn restore(&self) {}
    fn close(&self) {}
    /// Really exit, even when `set_close_hides` is on.
    fn quit(&self) {}
    fn set_visible(&self, _on: bool) {}
    fn is_visible(&self) -> bool {
        true
    }
    fn set_close_hides(&self, _on: bool) {}
    fn is_maximized(&self) -> bool {
        false
    }
    fn set_backdrop(&self, _b: Backdrop) -> bool {
        false
    }
    fn backdrop(&self) -> Backdrop {
        Backdrop::Opaque
    }
    /// Dark title bar / dark backdrop material.
    fn set_dark_mode(&self, _on: bool) {}
}

thread_local! {
    static WINDOW: RefCell<Option<Box<dyn WindowControl>>> = const { RefCell::new(None) };
    static TRANSLUCENT: Cell<bool> = const { Cell::new(false) };
}

pub fn set_window_control(c: Box<dyn WindowControl>) {
    WINDOW.with(|w| *w.borrow_mut() = Some(c));
}

/// True while a non-opaque backdrop is active: the renderer then clears to transparent so the
/// material shows through. Set by the backend.
pub fn set_translucent(on: bool) {
    TRANSLUCENT.with(|t| t.set(on));
}

pub fn translucent() -> bool {
    TRANSLUCENT.with(|t| t.get())
}

/// Handle to the application window (zero-sized; see the module docs).
#[derive(Clone, Copy, Debug)]
pub struct Window;

pub fn window() -> Window {
    Window
}

fn with<R>(default: R, f: impl FnOnce(&dyn WindowControl) -> R) -> R {
    WINDOW.with(|w| match &*w.borrow() {
        Some(c) => f(c.as_ref()),
        None => default,
    })
}

impl Window {
    pub fn size(&self) -> (f32, f32) {
        with((0.0, 0.0), |w| w.size())
    }
    /// Resize the client area (logical px).
    pub fn set_size(&self, w: f32, h: f32) {
        with((), |c| c.set_size(w, h))
    }
    pub fn position(&self) -> (f32, f32) {
        with((0.0, 0.0), |w| w.position())
    }
    pub fn set_position(&self, x: f32, y: f32) {
        with((), |c| c.set_position(x, y))
    }
    /// Center on the monitor the window is on.
    pub fn center(&self) {
        with((), |c| c.center())
    }
    /// Keep the window above all non-topmost windows.
    pub fn set_topmost(&self, on: bool) {
        with((), |c| c.set_topmost(on))
    }
    pub fn is_topmost(&self) -> bool {
        with(false, |w| w.is_topmost())
    }
    /// The system drop shadow (and the Windows 11 rounded corners) of a frameless window,
    /// like tao's `set_undecorated_shadow`. On by default; `WindowOptions::no_shadow` starts
    /// without. Windows with a system frame always have theirs.
    pub fn set_undecorated_shadow(&self, on: bool) {
        with((), |c| c.set_undecorated_shadow(on))
    }
    pub fn has_undecorated_shadow(&self) -> bool {
        with(false, |w| w.has_undecorated_shadow())
    }
    pub fn set_title(&self, title: &str) {
        with((), |c| c.set_title(title))
    }
    pub fn minimize(&self) {
        with((), |c| c.minimize())
    }
    pub fn maximize(&self) {
        with((), |c| c.maximize())
    }
    pub fn restore(&self) {
        with((), |c| c.restore())
    }
    /// Close like the X button (so `WM_CLOSE` cleanup still runs).
    pub fn close(&self) {
        with((), |c| c.close())
    }
    /// Exit the application now, even when closing the window only hides it.
    pub fn quit(&self) {
        with((), |c| c.quit())
    }
    /// Hide the window (it stays alive, e.g. behind a tray icon) or bring it back, restored
    /// and in front.
    pub fn set_visible(&self, on: bool) {
        with((), |c| c.set_visible(on))
    }
    pub fn is_visible(&self) -> bool {
        with(true, |w| w.is_visible())
    }
    /// The X button / `close()` hide the window instead of ending the app: the tray keeps it
    /// running. `quit()` still exits.
    pub fn set_close_hides(&self, on: bool) {
        with((), |c| c.set_close_hides(on))
    }
    pub fn is_maximized(&self) -> bool {
        with(false, |w| w.is_maximized())
    }
    /// Returns false if the window can't do it (not created transparent, or the OS is too old).
    pub fn set_backdrop(&self, b: Backdrop) -> bool {
        with(false, |c| c.set_backdrop(b))
    }
    pub fn backdrop(&self) -> Backdrop {
        with(Backdrop::Opaque, |w| w.backdrop())
    }
    /// A non-opaque backdrop is showing: leave your root background transparent.
    pub fn is_translucent(&self) -> bool {
        translucent()
    }
    pub fn set_dark_mode(&self, on: bool) {
        with((), |c| c.set_dark_mode(on))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    struct Fake(Rc<Cell<(f32, f32)>>);
    impl WindowControl for Fake {
        fn set_size(&self, w: f32, h: f32) {
            self.0.set((w, h));
        }
        fn size(&self) -> (f32, f32) {
            self.0.get()
        }
    }

    #[test]
    fn no_window_is_a_noop_and_an_installed_one_is_used() {
        assert_eq!(window().size(), (0.0, 0.0));
        window().set_size(10.0, 10.0);
        assert!(!window().set_backdrop(Backdrop::Mica));
        let cell = Rc::new(Cell::new((0.0, 0.0)));
        set_window_control(Box::new(Fake(cell.clone())));
        window().set_size(640.0, 480.0);
        assert_eq!(window().size(), (640.0, 480.0));
        assert_eq!(cell.get(), (640.0, 480.0));
    }
}
