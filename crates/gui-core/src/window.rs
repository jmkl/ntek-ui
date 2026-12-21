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
    /// Resize the client area, logical px.
    fn set_size(&self, _w: f32, _h: f32) {}
    /// top-left of the window frame on the virtual screen, logical px
    fn position(&self) -> (f32, f32) {
        (0.0, 0.0)
    }
    /// Move the window frame to `_x`, `_y` on the virtual screen, logical px.
    fn set_position(&self, _x: f32, _y: f32) {}
    /// Center on the monitor the window is on.
    fn center(&self) {}
    /// Keep the window above all non-topmost windows (or stop doing so).
    fn set_topmost(&self, _on: bool) {}
    /// Whether the window is topmost.
    fn is_topmost(&self) -> bool {
        false
    }
    /// Set the title bar / taskbar text.
    fn set_title(&self, _title: &str) {}
    /// Set the title bar and taskbar icon.
    fn set_icon(&self, _icon: &crate::WindowIcon) {}
    /// the system drop shadow of a frameless window
    fn set_undecorated_shadow(&self, _on: bool) {}
    /// Whether the system shadow is on.
    fn has_undecorated_shadow(&self) -> bool {
        false
    }
    /// Minimize to the taskbar.
    fn minimize(&self) {}
    /// Maximize the window.
    fn maximize(&self) {}
    /// Restore from minimized or maximized.
    fn restore(&self) {}
    /// Close like the X button.
    fn close(&self) {}
    /// Really exit, even when `set_close_hides` is on.
    fn quit(&self) {}
    /// Show or hide the window (it stays alive).
    fn set_visible(&self, _on: bool) {}
    /// Restore if minimized, show if hidden, and raise above the other windows.
    fn bring_to_front(&self) {}
    /// Whether the window is visible.
    fn is_visible(&self) -> bool {
        true
    }
    /// Make the X button / `close` hide the window instead of ending the app.
    fn set_close_hides(&self, _on: bool) {}
    /// Whether the window is maximized.
    fn is_maximized(&self) -> bool {
        false
    }
    /// Whether this is the window the user is working in (the foreground window).
    fn is_focused(&self) -> bool {
        false
    }
    /// Switch the backdrop material; `false` if that isn't possible.
    fn set_backdrop(&self, _b: Backdrop) -> bool {
        false
    }
    /// The active backdrop material.
    fn backdrop(&self) -> Backdrop {
        Backdrop::Opaque
    }
    /// Glass over the desktop: capture what is behind the window and hand it to `Glass::desktop()` elements.
    fn set_desktop_glass(&self, _on: bool) -> bool {
        false
    }
    /// Whether glass over the desktop is on.
    fn desktop_glass(&self) -> bool {
        false
    }
    /// Dark title bar / dark backdrop material.
    fn set_dark_mode(&self, _on: bool) {}
}

thread_local! {
    static WINDOW: RefCell<Option<Box<dyn WindowControl>>> = const { RefCell::new(None) };
    static TRANSLUCENT: Cell<bool> = const { Cell::new(false) };
}

/// Install the backend's window control.
pub fn set_window_control(c: Box<dyn WindowControl>) {
    WINDOW.with(|w| *w.borrow_mut() = Some(c));
}

/// 0 = not decided yet (read `GUI_DEBUG_BOXES`), 1 = off, 2 = on
static DEBUG_BOXES: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Whether the hover outline + size tag is on: set by `GUI_DEBUG_BOXES=1` at start, or at run
/// time by [`Window::set_debug_boxes`]. Any thread.
pub fn debug_boxes() -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    match DEBUG_BOXES.load(Relaxed) {
        0 => {
            let on = std::env::var("GUI_DEBUG_BOXES").is_ok_and(|v| v != "0" && !v.is_empty());
            DEBUG_BOXES.store(if on { 2 } else { 1 }, Relaxed);
            on
        }
        v => v == 2,
    }
}

/// What another thread may ask of a named window (`window_named`). The window carries it out on
/// its own thread.
#[derive(Clone, Debug, PartialEq)]
pub enum RemoteCmd {
    /// restore, show and raise (see `Window::bring_to_front`)
    Front,
    /// show or hide (the window stays alive)
    Visible(bool),
    /// move the frame's top-left, logical px on the virtual screen
    Move(f32, f32),
    /// center on its monitor's work area
    Center,
    /// above all non-topmost windows
    Topmost(bool),
    /// client size, device px
    Size(i32, i32),
    /// the window title
    Title(String),
}

struct NamedEntry {
    send: Box<dyn Fn(RemoteCmd) + Send + Sync>,
    cursor: Box<dyn Fn() -> Option<((f32, f32), (f32, f32))> + Send + Sync>,
    focused: Box<dyn Fn() -> bool + Send + Sync>,
}

static NAMED: std::sync::Mutex<Option<std::collections::HashMap<String, NamedEntry>>> =
    std::sync::Mutex::new(None);
/// the name of the window opened first (see [`main_window`])
static MAIN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Backend: make a window reachable by `name`. A second window with the same name replaces it.
pub fn register_window(
    name: &str,
    send: impl Fn(RemoteCmd) + Send + Sync + 'static,
    cursor: impl Fn() -> Option<((f32, f32), (f32, f32))> + Send + Sync + 'static,
    focused: impl Fn() -> bool + Send + Sync + 'static,
) {
    NAMED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Default::default)
        .insert(name.to_string(), NamedEntry {
            send: Box::new(send),
            cursor: Box::new(cursor),
            focused: Box::new(focused),
        });
    let mut main = MAIN.lock().unwrap_or_else(|e| e.into_inner());
    if main.is_none() {
        *main = Some(name.to_string());
    }
}

/// Backend: the window is gone.
pub fn unregister_window(name: &str) {
    if let Some(m) = NAMED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(name);
    }
    let mut main = MAIN.lock().unwrap_or_else(|e| e.into_inner());
    if main.as_deref() == Some(name) {
        *main = None;
    }
}

/// The window that was opened **first**: the app's main window, even when others open later (an
/// overlay, a tool window). Works from **any thread**, like [`window_named`]; its calls do nothing
/// while no window is open. Use it for a key remapper or a socket thread in a one-window app; with
/// several windows name the one you mean with [`window_named`].
pub fn main_window() -> NamedWindow {
    NamedWindow(MAIN.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default())
}

/// A window picked by name, for several windows (one `run_with` per thread). Works from **any
/// thread**; every call is queued to the window and does nothing if no window has that name
/// (yet, or any more). Get one with [`window_named`].
#[derive(Clone, Debug)]
pub struct NamedWindow(String);

/// The window opened with `WindowOptions::name` = `name` (or, without one, with that title).
/// `gui::window()` is still "the window of this thread".
pub fn window_named(name: impl Into<String>) -> NamedWindow {
    NamedWindow(name.into())
}

impl NamedWindow {
    fn with<R>(&self, f: impl FnOnce(&NamedEntry) -> R) -> Option<R> {
        NAMED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|m| m.get(&self.0))
            .map(f)
    }
    fn send(&self, c: RemoteCmd) {
        self.with(|e| (e.send)(c));
    }
    /// Whether a window with this name is open.
    pub fn exists(&self) -> bool {
        self.with(|_| ()).is_some()
    }
    /// Restore, show, raise and focus it: like `Window::bring_to_front`, for this window only.
    pub fn bring_to_front(&self) {
        self.send(RemoteCmd::Front);
    }
    /// Show or hide it.
    pub fn set_visible(&self, on: bool) {
        self.send(RemoteCmd::Visible(on));
    }
    /// Move its frame's top-left (logical px, virtual screen).
    pub fn set_position(&self, x: f32, y: f32) {
        self.send(RemoteCmd::Move(x, y));
    }
    /// Center it on its monitor.
    pub fn center(&self) {
        self.send(RemoteCmd::Center);
    }
    /// Keep it above (or not above) the other windows.
    pub fn set_topmost(&self, on: bool) {
        self.send(RemoteCmd::Topmost(on));
    }
    /// Resize its client area (device px).
    pub fn set_size(&self, w: i32, h: i32) {
        self.send(RemoteCmd::Size(w, h));
    }
    /// Set its title.
    pub fn set_title(&self, title: impl Into<String>) {
        self.send(RemoteCmd::Title(title.into()));
    }
    /// The mouse cursor on the virtual screen (logical px, scaled for this window).
    pub fn cursor_position(&self) -> Option<(f32, f32)> {
        self.with(|e| (e.cursor)()).flatten().map(|c| c.0)
    }
    /// The mouse cursor relative to this window's client area.
    pub fn cursor_in_window(&self) -> Option<(f32, f32)> {
        self.with(|e| (e.cursor)()).flatten().map(|c| c.1)
    }
    /// Whether it is the window the user is working in (the foreground window); `false` when
    /// it is closed. Callable from any thread.
    pub fn is_focused(&self) -> bool {
        self.with(|e| (e.focused)()).unwrap_or(false)
    }
}

/// True while a non-opaque backdrop is active: the renderer then clears to transparent so the
/// material shows through. Set by the backend.
pub fn set_translucent(on: bool) {
    TRANSLUCENT.with(|t| t.set(on));
}

/// Whether a non-opaque backdrop is active.
pub fn translucent() -> bool {
    TRANSLUCENT.with(|t| t.get())
}

/// Handle to the application window (zero-sized; see the module docs).
#[derive(Clone, Copy, Debug)]
pub struct Window;

/// The handle to the application window.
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
    /// Client area size `(w, h)`, logical px; `(0, 0)` without a window.
    pub fn size(&self) -> (f32, f32) {
        with((0.0, 0.0), |w| w.size())
    }
    /// Resize the client area (logical px).
    pub fn set_size(&self, w: f32, h: f32) {
        with((), |c| c.set_size(w, h))
    }
    /// Top-left of the window frame on the virtual screen, logical px.
    pub fn position(&self) -> (f32, f32) {
        with((0.0, 0.0), |w| w.position())
    }
    /// Move the window frame to `x`, `y` on the virtual screen, logical px.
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
    /// Whether the window is topmost.
    pub fn is_topmost(&self) -> bool {
        with(false, |w| w.is_topmost())
    }
    /// The system drop shadow (and the Windows 11 rounded corners) of a frameless window,
    /// like tao's `set_undecorated_shadow`. On by default; `WindowOptions::no_shadow` starts
    /// without. Windows with a system frame always have theirs.
    pub fn set_undecorated_shadow(&self, on: bool) {
        with((), |c| c.set_undecorated_shadow(on))
    }
    /// Whether the frameless-window shadow is on.
    pub fn has_undecorated_shadow(&self) -> bool {
        with(false, |w| w.has_undecorated_shadow())
    }
    /// Set the window title.
    pub fn set_title(&self, title: &str) {
        with((), |c| c.set_title(title))
    }
    /// Set the icon shown in the title bar, the taskbar and Alt+Tab. Any `WindowIcon` works
    /// (an SVG in one color, or a decoded image), so it can change at run time, e.g. to show a
    /// status. For a fixed icon, `WindowOptions::icon_png` sets it at creation.
    pub fn set_icon(&self, icon: &crate::WindowIcon) {
        with((), |c| c.set_icon(icon))
    }
    /// Minimize to the taskbar.
    pub fn minimize(&self) {
        with((), |c| c.minimize())
    }
    /// Maximize the window.
    pub fn maximize(&self) {
        with((), |c| c.maximize())
    }
    /// Restore from minimized or maximized.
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
    /// Bring the window to the front: restored if minimized, shown if hidden (a tray app),
    /// raised above the other windows and given the keyboard focus, even when the app is in the
    /// background (a global hotkey, a key remapper, IPC): the input queue is attached to the
    /// foreground thread for the moment of the switch. Windows can still refuse in rare cases
    /// (a fullscreen game, an elevated foreground window); the window is then raised and its
    /// taskbar button flashes. Does not change `set_topmost`.
    pub fn bring_to_front(&self) {
        with((), |c| c.bring_to_front())
    }
    /// Turn the debug boxes on or off: the element under the pointer is outlined and tagged with
    /// its size (`W x H`, logical px). Same as starting with `GUI_DEBUG_BOXES=1`. Takes effect at
    /// the next repaint (moving the pointer is enough).
    pub fn set_debug_boxes(&self, on: bool) {
        DEBUG_BOXES.store(if on { 2 } else { 1 }, std::sync::atomic::Ordering::Relaxed);
    }
    /// Whether the debug boxes are on.
    pub fn debug_boxes(&self) -> bool {
        debug_boxes()
    }
    /// Flip the debug boxes; returns the new state.
    pub fn toggle_debug_boxes(&self) -> bool {
        let on = !debug_boxes();
        self.set_debug_boxes(on);
        on
    }
    /// The mouse cursor on the virtual screen, logical px (see [`NamedWindow::cursor_position`],
    /// the same from any thread).
    pub fn cursor_position(&self) -> Option<(f32, f32)> {
        window_named(crate::fx::current().unwrap_or_default()).cursor_position()
    }
    /// The mouse cursor relative to this window's client area (see [`NamedWindow::cursor_in_window`]).
    pub fn cursor_in_window(&self) -> Option<(f32, f32)> {
        window_named(crate::fx::current().unwrap_or_default()).cursor_in_window()
    }
    /// Whether the window is visible.
    pub fn is_visible(&self) -> bool {
        with(true, |w| w.is_visible())
    }
    /// Whether this is the window the user is working in (the foreground window). To react to
    /// changes instead of polling, implement `App::window_focus`.
    pub fn is_focused(&self) -> bool {
        with(false, |w| w.is_focused())
    }
    /// The X button / `close()` hide the window instead of ending the app: the tray keeps it
    /// running. `quit()` still exits.
    pub fn set_close_hides(&self, on: bool) {
        with((), |c| c.set_close_hides(on))
    }
    /// Whether the window is maximized.
    pub fn is_maximized(&self) -> bool {
        with(false, |w| w.is_maximized())
    }
    /// Returns false if the window can't do it (not created transparent, or the OS is too old).
    pub fn set_backdrop(&self, b: Backdrop) -> bool {
        with(false, |c| c.set_backdrop(b))
    }
    /// The active backdrop material.
    pub fn backdrop(&self) -> Backdrop {
        with(Backdrop::Opaque, |w| w.backdrop())
    }
    /// Turn glass over the desktop on or off (the window must have been created `transparent`, or with
    /// `desktop_glass`). The window is then left out of screen captures (screenshots, recordings), as it has to
    /// be for the glass not to see itself. False if it can't be done.
    pub fn set_desktop_glass(&self, on: bool) -> bool {
        with(false, |c| c.set_desktop_glass(on))
    }
    /// Whether glass over the desktop is on.
    pub fn desktop_glass(&self) -> bool {
        with(false, |w| w.desktop_glass())
    }
    /// A non-opaque backdrop is showing: leave your root background transparent.
    pub fn is_translucent(&self) -> bool {
        translucent()
    }
    /// Use the dark title bar and dark backdrop material (`true`) or the light ones.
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

#[cfg(test)]
mod named_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_named_window_gets_only_its_own_commands() {
        let a: Arc<Mutex<Vec<RemoteCmd>>> = Default::default();
        let b: Arc<Mutex<Vec<RemoteCmd>>> = Default::default();
        let (qa, qb) = (a.clone(), b.clone());
        register_window("t-main", move |c| qa.lock().unwrap().push(c), || None, || false);
        register_window(
            "t-overlay",
            move |c| qb.lock().unwrap().push(c),
            || Some(((1.0, 2.0), (3.0, 4.0))),
            || true,
        );
        // the first window opened is the main one, whatever opens later
        main_window().set_title("first");
        assert_eq!(*a.lock().unwrap(), vec![RemoteCmd::Title("first".into())]);
        a.lock().unwrap().clear();
        window_named("t-overlay").bring_to_front();
        window_named("t-main").set_position(5.0, 6.0);
        assert_eq!(*a.lock().unwrap(), vec![RemoteCmd::Move(5.0, 6.0)]);
        assert_eq!(*b.lock().unwrap(), vec![RemoteCmd::Front]);
        assert_eq!(window_named("t-overlay").cursor_in_window(), Some((3.0, 4.0)));
        assert_eq!(window_named("t-main").cursor_position(), None);
        assert!(window_named("t-overlay").is_focused());
        assert!(!window_named("t-main").is_focused());
        assert!(!window_named("t-nobody").is_focused());
        unregister_window("t-overlay");
        assert!(!window_named("t-overlay").exists());
        window_named("t-overlay").bring_to_front(); // nobody there: no effect, no panic
        assert_eq!(b.lock().unwrap().len(), 1);
        unregister_window("t-main");
    }
}
