//! Windows backend on windows-window: window + message loop, WM_* -> `gui_runtime::Runtime`.
//! To support another windowing crate, write a sibling backend like this one.

#![warn(missing_docs)]

mod desktop;
mod diag;
mod sys;
mod tray;
#[cfg(feature = "webview")]
mod web;
#[cfg(feature = "wgc")]
mod wgc;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::ffi::c_void;
use std::rc::Rc;

use gui_core::{Backdrop, Event, KeyEvent, MouseButton, Point, WindowRole, resize_edge};
use gui_render::win32_handles;
use gui_runtime::{Host, Runtime};
use gui_ui::App;

/// The system clipboard as seen by widgets.
struct WinClipboard(*mut c_void);

impl gui_core::Clipboard for WinClipboard {
    fn get(&self) -> Option<String> {
        sys::clipboard_get(self.0)
    }
    fn set(&self, text: &str) {
        sys::clipboard_set(self.0, text)
    }
}

struct WinHost {
    #[cfg(feature = "webview")]
    web: web::WebManager,
    hwnd: *mut c_void,
    /// WM_MOUSELEAVE tracking is one-shot; re-arm on the next move.
    tracking_leave: Cell<bool>,
    /// First half of a UTF-16 surrogate pair from WM_CHAR.
    high_surrogate: Cell<u16>,
    /// the last Alt+key press was taken by the UI (its WM_SYSCHAR is swallowed)
    sys_consumed: Cell<bool>,
    /// custom titlebar: no system caption/borders (see `WindowOptions`); with the shadow on,
    /// `ctl` also tells `WM_NCCALCSIZE` to leave a frame strip for DWM to hang it on
    frameless: bool,
    ctl: Rc<CtlShared>,
    /// WM_NCMOUSELEAVE tracking is one-shot, like the client one
    nc_tracking: Cell<bool>,
    /// caption button (HT* code) the left button went down on
    nc_pressed: Cell<Option<isize>>,
    /// glass over the desktop: the bitmap screen regions are copied into, and the last frame sent
    grab: RefCell<Option<desktop::Source>>,
    last_frame: RefCell<Vec<u8>>,
    /// the desktop's top left (virtual screen) the last snapshot starts at
    snap_origin: Cell<(i32, i32)>,
}

/// Window changes asked for by the app. They can't run inside the window procedure (the
/// calls send messages back to it), so they wait here until the current message is done.
enum Cmd {
    Size(i32, i32),
    Move(i32, i32),
    Center,
    Topmost(bool),
    Title(String),
    Icon(gui_core::WindowIcon),
    Backdrop(Backdrop),
    Dark(bool),
    Shadow(bool),
    Visible(bool),
    Front,
    DesktopGlass(bool),
    Tray(Option<gui_core::TraySpec>),
    TrayNotify(String, String),
    /// Windows may have reset the frame (activation, restore, composition): put it back
    ReassertFrame,
}

struct CtlShared {
    queue: RefCell<VecDeque<Cmd>>,
    frameless: bool,
    /// created with a composited surface, so backdrops can work
    transparent: bool,
    /// `WindowOptions::transparent` was set: the renderer always clears to transparent and the
    /// app's own root element supplies any background
    clear_transparent: bool,
    backdrop: Cell<Backdrop>,
    dark: Cell<bool>,
    /// the system shadow of a frameless window
    shadow: Cell<bool>,
    /// the X button hides the window instead of closing it (tray apps)
    close_hides: Cell<bool>,
    /// the desktop behind the window is being captured for `Glass::desktop()` elements
    desktop_glass: Cell<bool>,
    /// re-take the snapshot this often (ms); 0 = only when the window is activated
    desktop_refresh: Cell<u32>,
    /// the HICONs (small, big) this window's icon was made of; 0 = none
    window_icons: Cell<[usize; 2]>,
    tray: RefCell<tray::TrayState>,
    taskbar_created: Cell<u32>,
    /// what other threads asked of this window (`gui::window_named`), run on WM_REMOTE
    remote: Arc<Mutex<VecDeque<gui_core::RemoteCmd>>>,
    /// the name it is registered under
    name: String,
    #[cfg(feature = "webview")]
    web: web::WebManager,
}

impl CtlShared {
    /// Title bar / taskbar icon: a big and a small one, made at the window's DPI. The handles
    /// are ours, so the ones they replace are destroyed.
    fn set_icon(&self, hwnd: *mut c_void, icon: &gui_core::WindowIcon) {
        let (big, small) = sys::icon_sizes(hwnd);
        let new = [tray::make_icon(icon, small), tray::make_icon(icon, big)];
        for (kind, h) in [(0usize, new[0]), (1, new[1])] {
            sys::set_window_icon(hwnd, kind, h);
        }
        let old = self.window_icons.replace([new[0] as usize, new[1] as usize]);
        for h in old.into_iter().filter(|h| *h != 0) {
            sys::destroy_icon(h as *mut c_void);
        }
    }

    fn apply(&self, hwnd: *mut c_void, cmd: Cmd) {
        match cmd {
            Cmd::Size(w, h) => sys::resize_client(
                hwnd,
                w,
                h,
                self.frameless,
                self.shadow.get() && self.backdrop.get() == Backdrop::Opaque,
            ),
            Cmd::Move(x, y) => sys::move_to(hwnd, x, y),
            Cmd::Center => sys::center(hwnd),
            Cmd::Topmost(on) => sys::set_topmost(hwnd, on),
            Cmd::Title(t) => sys::set_title(hwnd, &t),
            Cmd::Icon(i) => self.set_icon(hwnd, &i),
            Cmd::Dark(on) => {
                self.dark.set(on);
                sys::set_dark_mode(hwnd, on);
            }
            Cmd::Visible(on) => tray::set_visible(hwnd, on),
            Cmd::Front => sys::bring_to_front(hwnd),
            Cmd::DesktopGlass(want) => {
                // the window must be out of the capture, or the glass would see itself
                let on = want && desktop::exclude_from_capture(hwnd, true);
                if on {
                    desktop::round_corners(hwnd);
                    desktop::start_first_timer(hwnd);
                } else {
                    desktop::stop_timer(hwnd);
                    desktop::exclude_from_capture(hwnd, false);
                    if want {
                        eprintln!(
                            "desktop glass: this Windows cannot leave the window out of screen capture"
                        );
                    }
                }
                self.desktop_glass.set(on);
                gui_core::set_translucent(
                    on || self.clear_transparent || self.backdrop.get() != Backdrop::Opaque,
                );
                sys::invalidate(hwnd);
            }
            Cmd::Tray(spec) => {
                let px = sys::small_icon_px(hwnd);
                self.tray.borrow_mut().set(hwnd, spec, px);
            }
            Cmd::TrayNotify(title, text) => self.tray.borrow().notify(hwnd, &title, &text),
            Cmd::Shadow(on) => {
                self.shadow.set(on);
                sys::apply_shadow(hwnd, self.frameless, on, self.backdrop.get(), true);
            }
            Cmd::ReassertFrame => sys::apply_shadow(
                hwnd,
                self.frameless,
                self.shadow.get(),
                self.backdrop.get(),
                false,
            ),
            Cmd::Backdrop(b) => {
                diag::log(&format!(
                    "backdrop {b:?}: before  {}",
                    sys::geometry_report(hwnd)
                ));
                let ok = sys::set_backdrop(hwnd, b, self.frameless, self.shadow.get());
                // the material's light/dark variant is read when it is applied
                sys::set_dark_mode(hwnd, self.dark.get());
                let shown = if ok { b } else { Backdrop::Opaque };
                self.backdrop.set(shown);
                // `set_backdrop`'s frame change ran WM_NCCALCSIZE with the *previous* backdrop
                // still cached, which decides whether the shadow's frame strip exists; re-run
                // it now that the cached value is the one actually shown
                sys::apply_shadow(hwnd, self.frameless, self.shadow.get(), shown, true);
                // translucent = clear to transparent so the material shows through
                gui_core::set_translucent(
                    shown != Backdrop::Opaque || self.desktop_glass.get() || self.clear_transparent,
                );
                if shown != Backdrop::Opaque && !sys::is_zoomed(hwnd) {
                    sys::nudge_size(hwnd);
                }
                diag::log(&format!(
                    "backdrop {b:?}: after   {}",
                    sys::geometry_report(hwnd)
                ));
                sys::invalidate(hwnd);
            }
        }
    }

    fn drain(&self, hwnd: *mut c_void) {
        // one at a time: applying a command re-enters the window procedure, which may queue more
        loop {
            let next = self.queue.borrow_mut().pop_front();
            match next {
                Some(c) => self.apply(hwnd, c),
                None => break,
            }
        }
        #[cfg(feature = "webview")]
        self.web.flush();
    }
}

thread_local! {
    static SUB: RefCell<Option<(Rc<CtlShared>, isize)>> = const { RefCell::new(None) };
}

/// Sits in front of the window crate's procedure. Window commands run here, not inside its
/// message callback: they send messages back to the window (WM_SIZE, WM_NCCALCSIZE, ...),
/// and sent from inside the callback those would be dropped, leaving the frame half-updated.
unsafe extern "system" fn sub_proc(
    hwnd: *mut c_void,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let (shared, prev) = match SUB.with(|s| s.borrow().clone()) {
        Some(v) => v,
        None => return sys::def_proc(hwnd, msg, wparam, lparam),
    };
    if msg == sys::WM_DRAIN {
        shared.drain(hwnd);
        return 0;
    }
    if msg == sys::WM_REMOTE {
        let cmds: Vec<gui_core::RemoteCmd> = shared
            .remote
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default();
        let scale = sys::window_scale(hwnd);
        for c in cmds {
            use gui_core::RemoteCmd as R;
            shared.apply(
                hwnd,
                match c {
                    R::Front => Cmd::Front,
                    R::Visible(on) => Cmd::Visible(on),
                    R::Move(x, y) => Cmd::Move((x * scale).round() as i32, (y * scale).round() as i32),
                    R::Center => Cmd::Center,
                    R::Topmost(on) => Cmd::Topmost(on),
                    R::Size(w, h) => Cmd::Size(w, h),
                    R::Title(t) => Cmd::Title(t),
                },
            );
        }
        return 0;
    }
    // right click on the tray icon: the popup menu runs here, outside the app's message
    // callback (it is a modal loop); the pick comes back as WM_COMMAND
    if msg == tray::WM_TRAY && (lparam as u32 & 0xFFFF) == tray::WM_RBUTTONUP {
        let items = shared.tray.borrow().menu.clone();
        if !items.is_empty() {
            tray::show_menu(hwnd, &items);
        }
    }
    let tb = shared.taskbar_created.get();
    if tb != 0 && msg == tb {
        let px = sys::small_icon_px(hwnd);
        shared.tray.borrow_mut().readd(hwnd, px);
    }
    if msg == tray::WM_NCDESTROY {
        gui_core::unregister_window(&shared.name);
        shared.tray.borrow_mut().remove(hwnd);
    }
    let r = sys::call_proc(prev, hwnd, msg, wparam, lparam);
    // Windows can drop a frameless window's shadow when it is activated, restored from
    // maximized, or when composition changes: put it back once the message is done
    if shared.frameless
        && (msg == sys::WM_ACTIVATE
            || msg == sys::WM_DWMCOMPOSITIONCHANGED
            || (msg == sys::WM_SIZE && wparam != 1/* not SIZE_MINIMIZED */))
    {
        let mut q = shared.queue.borrow_mut();
        if !matches!(q.back(), Some(Cmd::ReassertFrame)) {
            q.push_back(Cmd::ReassertFrame);
            drop(q);
            sys::post_drain(hwnd);
        }
    }
    r
}

struct WinCtl {
    hwnd: *mut c_void,
    shared: Rc<CtlShared>,
}

impl WinCtl {
    fn push(&self, c: Cmd) {
        self.shared.queue.borrow_mut().push_back(c);
        // handled by `sub_proc` once the current message is completely finished
        sys::post_drain(self.hwnd);
    }
    fn scale(&self) -> f32 {
        sys::window_scale(self.hwnd)
    }
}

struct WinTray {
    hwnd: *mut c_void,
    shared: Rc<CtlShared>,
}

impl gui_core::TrayControl for WinTray {
    fn set(&self, spec: Option<&gui_core::TraySpec>) {
        self.shared
            .queue
            .borrow_mut()
            .push_back(Cmd::Tray(spec.cloned()));
        sys::post_drain(self.hwnd);
    }
    fn notify(&self, title: &str, text: &str) {
        self.shared
            .queue
            .borrow_mut()
            .push_back(Cmd::TrayNotify(title.to_string(), text.to_string()));
        sys::post_drain(self.hwnd);
    }
}

impl gui_core::WindowControl for WinCtl {
    fn size(&self) -> (f32, f32) {
        let (w, h) = sys::client_size(self.hwnd);
        let s = self.scale();
        (w as f32 / s, h as f32 / s)
    }
    fn set_size(&self, w: f32, h: f32) {
        let s = self.scale();
        self.push(Cmd::Size(
            (w * s).round().max(1.0) as i32,
            (h * s).round().max(1.0) as i32,
        ));
    }
    fn position(&self) -> (f32, f32) {
        let r = sys::window_rect(self.hwnd);
        let s = self.scale();
        (r.left as f32 / s, r.top as f32 / s)
    }
    fn set_position(&self, x: f32, y: f32) {
        let s = self.scale();
        self.push(Cmd::Move((x * s).round() as i32, (y * s).round() as i32));
    }
    fn center(&self) {
        self.push(Cmd::Center);
    }
    fn set_topmost(&self, on: bool) {
        self.push(Cmd::Topmost(on));
    }
    fn is_topmost(&self) -> bool {
        sys::is_topmost(self.hwnd)
    }
    fn set_title(&self, title: &str) {
        self.push(Cmd::Title(title.to_string()));
    }
    fn set_icon(&self, icon: &gui_core::WindowIcon) {
        self.push(Cmd::Icon(icon.clone()));
    }
    fn set_undecorated_shadow(&self, on: bool) {
        self.push(Cmd::Shadow(on));
    }
    fn has_undecorated_shadow(&self) -> bool {
        self.shared.frameless && self.shared.shadow.get()
    }
    fn minimize(&self) {
        sys::post_command(self.hwnd, sys::WindowCmd::Minimize);
    }
    fn maximize(&self) {
        sys::post_command(self.hwnd, sys::WindowCmd::Maximize);
    }
    fn restore(&self) {
        sys::post_command(self.hwnd, sys::WindowCmd::Restore);
    }
    fn close(&self) {
        sys::post_command(self.hwnd, sys::WindowCmd::Close);
    }
    fn quit(&self) {
        self.shared.close_hides.set(false);
        sys::post_command(self.hwnd, sys::WindowCmd::Close);
    }
    fn set_visible(&self, on: bool) {
        self.push(Cmd::Visible(on));
    }
    fn bring_to_front(&self) {
        self.push(Cmd::Front);
    }
    fn is_visible(&self) -> bool {
        tray::is_visible(self.hwnd)
    }
    fn set_close_hides(&self, on: bool) {
        self.shared.close_hides.set(on);
    }
    fn is_maximized(&self) -> bool {
        sys::is_zoomed(self.hwnd)
    }
    fn is_focused(&self) -> bool {
        sys::is_foreground(self.hwnd)
    }
    fn set_backdrop(&self, b: Backdrop) -> bool {
        if b != Backdrop::Opaque && !self.shared.transparent {
            return false;
        }
        self.push(Cmd::Backdrop(b));
        true
    }
    fn backdrop(&self) -> Backdrop {
        self.shared.backdrop.get()
    }
    fn set_dark_mode(&self, on: bool) {
        self.push(Cmd::Dark(on));
    }
    fn set_desktop_glass(&self, on: bool) -> bool {
        if on && !self.shared.transparent {
            return false;
        }
        self.push(Cmd::DesktopGlass(on));
        true
    }
    fn desktop_glass(&self) -> bool {
        self.shared.desktop_glass.get()
    }
}

/// Window creation options.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowOptions {
    /// Draw the titlebar yourself. There are no system caption/borders (with the shadow on, a
    /// frame-thickness strip stays non-client for DWM); mark the drag
    /// area and the caption buttons with `Element::window_role` (or use `widgets::titlebar`).
    /// Resizing, dragging, snapping, double-click-to-maximize, the shadow and the Windows 11
    /// snap-layout flyout still come from the OS.
    pub frameless: bool,
    /// Present through DirectComposition so the window can be see-through. Required for any
    /// `backdrop` other than `Opaque`, and for switching backdrops at runtime with
    /// `window().set_backdrop(..)`. (A composited surface can't be captured by RenderDoc.)
    ///
    /// The window is cleared to transparent: there is no root background colour, the app's own
    /// root element (`div().bg(..)`) provides whatever it wants to be opaque.
    pub transparent: bool,
    /// Initial system material behind the window (implies `transparent`). The UI must leave
    /// its root background transparent for it to show: check `window().is_translucent()`.
    pub backdrop: Backdrop,
    /// Dark title bar / dark system material (follow your theme with `window().set_dark_mode`).
    pub dark_mode: bool,
    /// A frameless window starts without its system shadow (`window().set_undecorated_shadow(..)`
    /// changes it later). By default it has one.
    pub no_shadow: bool,
    /// Glass over the desktop: the window is see-through, and what is behind it is captured (about 30 times a
    /// second, only when it changes) for `Glass::pane().desktop()` elements. Implies `transparent`. The window is
    /// left out of screenshots and recordings meanwhile. Toggle later with `window().set_desktop_glass(..)`.
    pub desktop_glass: bool,
    /// With `desktop_glass`: take a new snapshot of the screen this often (ms). 0 (default): only when the window
    /// is activated, which is cheap and enough unless something behind it keeps changing.
    pub desktop_refresh_ms: u32,
    /// Start topmost (`WS_EX_TOPMOST`): above all non-topmost windows.
    pub topmost: bool,
    /// Click-through overlay style (`WS_EX_LAYERED | WS_EX_TRANSPARENT |
    /// WS_EX_TOOLWINDOW`): mouse input passes to windows below and no
    /// taskbar button is shown. For overlays that must never steal clicks.
    pub click_through: bool,
    /// Never take focus/activation (`WS_EX_NOACTIVATE`). For overlays.
    pub no_activate: bool,
    /// Place the window bottom-center of its monitor's work area with
    /// this logical-px margin from the bottom edge, instead of the OS
    /// default placement.
    pub bottom_center: Option<f32>,
    /// The name `gui::window_named(name)` finds this window by (several windows, one per thread).
    /// Default: the title.
    pub name: Option<&'static str>,
    /// Open with the window frame's top-left at `(x, y)` on the virtual screen (logical px, the
    /// scale of the monitor the window first appears on; negative values are monitors left of or
    /// above the primary). Use it to restore the last position (`window().position()`, saved at
    /// exit). A saved spot on a monitor that is gone is moved back onto a screen.
    /// `bottom_center` wins over this, and this over `center`.
    pub position: Option<(f32, f32)>,
    /// Open centered on the work area of the monitor the OS first chooses.
    pub center: bool,
    /// The window's icon (title bar, taskbar, Alt+Tab) as the bytes of a PNG file:
    /// `icon_png: Some(include_bytes!("../assets/icon.png"))`. Use a square image, 256 px is
    /// plenty (it is scaled down for each use). To change it later, `window().set_icon(..)`.
    /// The icon of the `.exe` file in Explorer is a separate resource, see the book chapter
    /// "Window icon".
    pub icon_png: Option<&'static [u8]>,
}

/// Width of the invisible resize grip along a frameless window's edges, logical px.
const RESIZE_BORDER: f32 = 6.0;

impl Host for WinHost {
    #[cfg(feature = "webview")]
    fn sync_native_views(&self, views: &[gui_core::NativeView]) {
        self.web.sync(self.hwnd, views);
    }

    fn request_redraw(&self) {
        sys::invalidate(self.hwnd);
    }

    fn request_redraw_after(&self, ms: u32) {
        desktop::start_wake(self.hwnd, ms);
    }
}

type Rt<A> = Runtime<A, WinHost>;

/// Combine WM_CHAR UTF-16 units into chars (handles surrogate pairs).
fn decode_char(host: &WinHost, unit: u16) -> Option<char> {
    match unit {
        0xD800..=0xDBFF => {
            host.high_surrogate.set(unit);
            None
        }
        0xDC00..=0xDFFF => {
            let hi = host.high_surrogate.replace(0);
            if hi == 0 {
                return None;
            }
            char::decode_utf16([hi, unit]).next().and_then(|r| r.ok())
        }
        _ => char::from_u32(unit as u32),
    }
}

/// Non-client messages of a frameless window. `Some` = handled, skip the default procedure.
fn handle_frame<A: App>(rt: &mut Rt<A>, msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
    let hwnd = rt.host().hwnd;
    // with the shadow on (and no system backdrop covering the frame) a frame-thickness strip
    // stays non-client for DWM to hang the shadow on (see `sys::nccalcsize_frameless`)
    let leave_frame = {
        let ctl = &rt.host().ctl;
        ctl.shadow.get() && ctl.backdrop.get() == Backdrop::Opaque
    };
    let client_pos = |lp: isize| {
        let (x, y) = sys::screen_to_client(hwnd, lp);
        Point { x, y }
    };
    match msg {
        // no system caption or borders; only the frame strip for the shadow (if any) is kept
        sys::WM_NCCALCSIZE => {
            if wparam != 0 {
                sys::nccalcsize_frameless(hwnd, lparam, leave_frame);
                if diag::flags().nc_redraw {
                    return Some(0x0300); // WVR_REDRAW: no bit copy, repaint everything
                }
            }
            Some(0)
        }
        // Without a frame strip, never let the system paint a caption over our client area
        // (it would show up after size / title changes). With the strip, DefWindowProc must
        // paint it: swallowing WM_NCPAINT leaves the strip unpainted white in DWM's bitmap.
        sys::WM_NCPAINT if !leave_frame => Some(0),
        // Everything is drawn by us, so there is nothing for DefWindowProc to paint. Calling it
        // makes DWM redraw its classic inactive frame (a light edge on the right / bottom under
        // Mica / Acrylic). TRUE = proceed with the activation change.
        sys::WM_NCACTIVATE => Some(1),
        sys::WM_SETTEXT => Some(sys::set_text_quiet(hwnd, wparam, lparam)),
        sys::WM_NCHITTEST => {
            let p = client_pos(lparam);
            let (w, h) = rt.size();
            if !sys::is_zoomed(hwnd) {
                let border = RESIZE_BORDER * rt.scale();
                if let Some(e) = resize_edge(p, (w as f32, h as f32), border) {
                    return Some(sys::ht_for_edge(e));
                }
            }
            Some(match rt.window_role_at(p) {
                Some(WindowRole::Drag) => sys::HTCAPTION,
                Some(WindowRole::Minimize) => sys::HTMINBUTTON,
                Some(WindowRole::Maximize) => sys::HTMAXBUTTON,
                Some(WindowRole::Close) => sys::HTCLOSE,
                None => sys::HTCLIENT,
            })
        }
        // hover feedback while the pointer is over the caption buttons (client mouse
        // messages don't arrive there)
        sys::WM_NCMOUSEMOVE => {
            let host = rt.host();
            if !host.nc_tracking.get() {
                host.nc_tracking.set(true);
                sys::track_nc_leave(hwnd);
            }
            rt.event(Event::MouseMove(client_pos(lparam)));
            None
        }
        sys::WM_NCMOUSELEAVE => {
            let host = rt.host();
            host.nc_tracking.set(false);
            if host.nc_pressed.take().is_some() {
                // pressed, then left: clear the pressed look without a click
                rt.event(Event::MouseUp {
                    pos: Point {
                        x: -1.0e4,
                        y: -1.0e4,
                    },
                    button: MouseButton::Left,
                    mods: sys::modifiers(),
                });
            }
            rt.event(Event::MouseLeave);
            None
        }
        // the caption buttons are handled here (pressed look, then act on release over the
        // same button); everything else, i.e. dragging the caption, is left to the system
        sys::WM_NCLBUTTONDOWN | sys::WM_NCLBUTTONDBLCLK
            if sys::is_caption_button(wparam as isize) =>
        {
            rt.host().nc_pressed.set(Some(wparam as isize));
            rt.event(Event::MouseDown {
                pos: client_pos(lparam),
                button: MouseButton::Left,
                mods: sys::modifiers(),
            });
            Some(0)
        }
        sys::WM_NCLBUTTONUP => {
            let pressed = rt.host().nc_pressed.take()?;
            rt.event(Event::MouseUp {
                pos: client_pos(lparam),
                button: MouseButton::Left,
                mods: sys::modifiers(),
            });
            if pressed == wparam as isize {
                sys::caption_action(hwnd, pressed);
            }
            Some(0)
        }
        _ => None,
    }
}

/// Where the window's top left is in the desktop snapshot: all a move or resize changes.
fn desktop_origin<A: App>(rt: &mut Rt<A>) {
    let (x, y, sx, sy) = {
        let host = rt.host();
        let (x, y) = desktop::client_origin(host.hwnd);
        let (sx, sy) = host.snap_origin.get();
        (x, y, sx, sy)
    };
    rt.set_desktop_origin((x - sx) as f32, (y - sy) as f32);
}

/// Take a snapshot of the whole desktop (the window itself is left out of it) and hand it to the renderer when it
/// differs from the last one.
fn desktop_capture<A: App>(rt: &mut Rt<A>) {
    let started = std::time::Instant::now();
    let (vw, vh, snap) = {
        let host = rt.host();
        if !host.ctl.desktop_glass.get() {
            // glass is off: let go of the capture session (WGC keeps the screen captured)
            host.grab.borrow_mut().take();
            return;
        }
        if !desktop::showing(host.hwnd) {
            return;
        }
        let (vx, vy, vw, vh) = desktop::virtual_screen();
        let mut grab = host.grab.borrow_mut();
        if grab.as_ref().is_none_or(|g| g.size() != (vw, vh)) {
            *grab = desktop::Source::new(vw, vh, vx, vy);
            if let Some(g) = grab.as_ref() {
                diag::log(&format!("desktop capture: {}", g.name()));
            }
            host.last_frame.borrow_mut().clear();
        }
        let Some(g) = grab.as_mut() else { return };
        if !g.capture(vx, vy) {
            // the monitors changed under a WGC session: start over on the next snapshot
            *grab = None;
            return;
        }
        host.snap_origin.set((vx, vy));
        if !g.fresh() {
            return; // no new frame since the last snapshot
        }
        let mut last = host.last_frame.borrow_mut();
        if last.as_slice() == g.bytes() {
            return; // nothing changed since the last snapshot
        }
        last.clear();
        last.extend_from_slice(g.bytes());
        (vw, vh, last.clone())
    };
    diag::log(&format!(
        "desktop snapshot {:.1} ms",
        started.elapsed().as_secs_f64() * 1000.0
    ));
    rt.set_desktop(snap, vw, vh);
    desktop_origin(rt);
}

fn handle<A: App>(rt: &mut Rt<A>, msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
    if rt.host().frameless {
        if let Some(r) = handle_frame(rt, msg, wparam, lparam) {
            return Some(r);
        }
    }
    let hwnd = rt.host().hwnd;
    // glass over the desktop: the snapshot stays, the window's place in it follows the drag: present right now
    if msg == sys::WM_MOVE && rt.host().ctl.desktop_glass.get() {
        desktop_origin(rt);
        sys::validate(hwnd);
        rt.paint();
    }
    if (msg == sys::WM_SIZE || msg == sys::WM_PAINT) && rt.host().ctl.desktop_glass.get() {
        desktop_origin(rt);
    }
    let pos = |lp: isize| {
        let (x, y) = sys::lparam_xy(lp);
        Point { x, y }
    };
    match msg {
        // the modal move/size loop: low-latency presenting while an edge is being dragged
        #[cfg(feature = "webview")]
        sys::WM_MOVE => rt.host().web.window_moved(),
        // other threads sent messages through a `Proxy`: run them through `update`
        sys::WM_PROXY => {
            for m in gui_core::proxy::take::<A::Msg>() {
                rt.message(m);
            }
            return Some(0);
        }
        // pages reported something: hand it to the app
        #[cfg(feature = "webview")]
        sys::WM_WEB => {
            for (name, event) in rt.host().web.take_events() {
                rt.web_event(&name, event);
            }
            return Some(0);
        }
        sys::WM_CLOSE if rt.host().ctl.close_hides.get() => {
            // tray app: the X hides the window, `window().quit()` ends it
            rt.host()
                .ctl
                .queue
                .borrow_mut()
                .push_back(Cmd::Visible(false));
            sys::post_drain(hwnd);
            return Some(0);
        }
        tray::WM_TRAY => {
            use gui_core::TrayEvent as T;
            let ev = match lparam as u32 & 0xFFFF {
                tray::WM_LBUTTONUP => Some(T::Click),
                tray::WM_LBUTTONDBLCLK => Some(T::DoubleClick),
                tray::WM_RBUTTONUP => Some(T::RightClick),
                tray::WM_MBUTTONUP => Some(T::MiddleClick),
                _ => None,
            };
            if let Some(ev) = ev {
                rt.tray_event(ev);
            }
            return Some(0);
        }
        // a native menu pick (the tray menu is the only menu)
        tray::WM_COMMAND if lparam == 0 && (wparam >> 16) == 0 && (wparam & 0xFFFF) != 0 => {
            rt.tray_event(gui_core::TrayEvent::Menu((wparam & 0xFFFF) as u16));
            return Some(0);
        }
        #[cfg(feature = "webview")]
        sys::WM_CLOSE => {
            rt.host().web.close_all();
            return None; // the window still closes
        }
        desktop::WM_TIMER if wparam == desktop::WAKE_ID => {
            desktop::stop_wake(hwnd);
            sys::invalidate(hwnd);
            return Some(0);
        }
        desktop::WM_TIMER if wparam == desktop::TIMER_ID => {
            desktop_capture(rt);
            let ms = rt.host().ctl.desktop_refresh.get();
            if ms == 0 {
                desktop::stop_timer(hwnd); // the first snapshot was all that was asked for
            } else {
                desktop::start_timer(hwnd, ms);
            }
            return Some(0);
        }
        // the window came to the front: what is behind it may have changed
        desktop::WM_ACTIVATE => {
            let active = (wparam & 0xFFFF) != 0; // WA_INACTIVE is 0
            // the window came to the front: what is behind it may have changed
            if active && rt.host().ctl.desktop_glass.get() {
                desktop_capture(rt);
            }
            rt.event(Event::WindowActive(active));
            return None;
        }
        sys::WM_ENTERSIZEMOVE => {
            diag::log("ENTERSIZEMOVE");
            if !diag::flags().no_live {
                rt.set_live_resize(true)
            }
        }
        sys::WM_EXITSIZEMOVE => {
            diag::log("EXITSIZEMOVE");
            if !diag::flags().no_live {
                rt.set_live_resize(false)
            }
        }
        sys::WM_SIZE => {
            // a minimized window reports 0 x 0: keep the last real size
            if wparam != sys::SIZE_MINIMIZED {
                let (w, h) = sys::lparam_size(lparam);
                rt.set_maximized(wparam == sys::SIZE_MAXIMIZED);
                rt.resize(w, h);
                if gui_core::translucent() {
                    sys::clear_window(hwnd); // newly exposed area starts transparent, not white
                }
                // Present a frame of the new size *now*. Waiting for WM_PAINT (low priority,
                // behind the stream of WM_SIZE) lets the compositor stretch the old frame
                // to the new size, which shows up as flicker while dragging an edge.
                if !diag::flags().no_sync_paint {
                    sys::validate(hwnd);
                    let t = std::time::Instant::now();
                    rt.paint();
                    if diag::flags().trace {
                        let (cw, ch) = sys::client_size(hwnd);
                        let wr = sys::window_rect(hwnd);
                        diag::log(&format!(
                            "WM_SIZE lparam={w}x{h} client={cw}x{ch} win=({},{})-({},{}) paint={:.2}ms resize={:.2} ui={:.2} gpu={:.2}",
                            wr.left,
                            wr.top,
                            wr.right,
                            wr.bottom,
                            t.elapsed().as_secs_f64() * 1000.0,
                            rt.timing().0,
                            rt.timing().1,
                            rt.timing().2
                        ));
                    }
                } else {
                    diag::log(&format!("WM_SIZE lparam={w}x{h} (no sync paint)"));
                }
            }
        }
        sys::WM_SETTINGCHANGE => {
            // Animation / Transparency effects or a contrast theme was switched
            gui_core::set_accessibility(sys::read_accessibility());
            sys::invalidate(hwnd);
        }
        sys::WM_DPICHANGED => {
            rt.set_scale((wparam & 0xFFFF) as f32 / 96.0);
            sys::apply_suggested_rect(hwnd, lparam); // triggers WM_SIZE
        }
        sys::WM_PAINT => {
            sys::validate(hwnd);
            // the surface must match the client area exactly; a composited (DirectComposition)
            // surface doesn't stretch, so any drift shows as an unpainted strip along an edge
            let (cw, ch) = sys::client_size(hwnd);
            if cw > 0 && ch > 0 && (cw as u32, ch as u32) != rt.size() {
                diag::log(&format!(
                    "size drift: surface {:?} client {cw}x{ch}, resizing",
                    rt.size()
                ));
                rt.resize(cw as u32, ch as u32);
            }
            let t = std::time::Instant::now();
            rt.paint();
            if diag::flags().trace {
                diag::log(&format!(
                    "WM_PAINT paint={:.2}ms",
                    t.elapsed().as_secs_f64() * 1000.0
                ));
            }
        }
        // Under a system backdrop the window's own bitmap must be black: DWM treats black as
        // transparent there. Whatever else is in it (the class brush's white, from before the
        // first frame or from a size change) shows up as a stale opaque block.
        sys::WM_ERASEBKGND => {
            if gui_core::translucent() {
                sys::fill_black(wparam as *mut c_void, hwnd);
            }
            return Some(1);
        }
        // over the client area the cursor is whatever the element under the pointer asks for;
        // resize borders and caption buttons keep the system's
        sys::WM_SETCURSOR if (lparam & 0xFFFF) == sys::HTCLIENT => {
            sys::set_cursor(rt.cursor());
            return Some(1);
        }

        // ---- mouse ----
        sys::WM_MOUSEMOVE => {
            let host = rt.host();
            if !host.tracking_leave.get() {
                host.tracking_leave.set(true);
                sys::track_mouse_leave(hwnd);
            }
            rt.event(Event::MouseMove(pos(lparam)));
        }
        sys::WM_MOUSELEAVE => {
            rt.host().tracking_leave.set(false);
            rt.event(Event::MouseLeave);
        }
        sys::WM_LBUTTONDOWN | sys::WM_RBUTTONDOWN | sys::WM_MBUTTONDOWN => {
            sys::capture(hwnd);
            rt.event(Event::MouseDown {
                pos: pos(lparam),
                button: sys::button_of(msg),
                mods: sys::modifiers(),
            });
        }
        sys::WM_LBUTTONUP | sys::WM_RBUTTONUP | sys::WM_MBUTTONUP => {
            sys::release_capture();
            rt.event(Event::MouseUp {
                pos: pos(lparam),
                button: sys::button_of(msg),
                mods: sys::modifiers(),
            });
        }
        sys::WM_MOUSEWHEEL | sys::WM_MOUSEHWHEEL => {
            let (x, y) = sys::screen_to_client(hwnd, lparam);
            let n = sys::wheel_notches(wparam);
            let (dx, dy) = if msg == sys::WM_MOUSEWHEEL {
                (0.0, n)
            } else {
                (n, 0.0)
            };
            rt.event(Event::Wheel {
                pos: Point { x, y },
                dx,
                dy,
            });
        }

        // ---- keyboard ----
        // Alt+key arrives as WM_SYSKEYDOWN. The UI gets it first (Alt+arrows are shortcuts);
        // whatever it doesn't take (Alt+F4, Alt+Space, a bare Alt) goes to Windows.
        sys::WM_SYSKEYDOWN | sys::WM_SYSKEYUP => {
            let ke = KeyEvent {
                key: sys::map_vk(wparam as u32),
                mods: sys::modifiers(),
                repeat: sys::is_repeat(lparam),
            };
            if msg == sys::WM_SYSKEYDOWN {
                let taken = rt.event(Event::KeyDown(ke));
                rt.host().sys_consumed.set(taken);
                if !taken {
                    return None;
                }
            } else {
                rt.event(Event::KeyUp(ke));
                return None;
            }
        }
        // the character that goes with a shortcut the UI took must not beep
        sys::WM_SYSCHAR => {
            if !rt.host().sys_consumed.replace(false) {
                return None;
            }
        }
        sys::WM_KEYDOWN | sys::WM_KEYUP => {
            // F12: save the next frame as a PNG (works for glass-over-desktop windows, which
            // screen capture can't see)
            if msg == sys::WM_KEYDOWN && wparam == 0x7B && !sys::is_repeat(lparam) {
                use std::sync::atomic::{AtomicU32, Ordering};
                static N: AtomicU32 = AtomicU32::new(0);
                let n = N.fetch_add(1, Ordering::Relaxed) + 1;
                gui_core::request_screenshot(format!("gui-screenshot-{n}.png"));
                rt.host().request_redraw();
            }
            let ke = KeyEvent {
                key: sys::map_vk(wparam as u32),
                mods: sys::modifiers(),
                repeat: sys::is_repeat(lparam),
            };
            rt.event(if msg == sys::WM_KEYDOWN {
                Event::KeyDown(ke)
            } else {
                Event::KeyUp(ke)
            });
        }
        sys::WM_CHAR => {
            if let Some(c) = decode_char(rt.host(), wparam as u16) {
                if !c.is_control() {
                    rt.event(Event::Char(c));
                }
            }
        }
        sys::WM_SETFOCUS | sys::WM_KILLFOCUS => {
            rt.event(Event::WindowFocus(msg == sys::WM_SETFOCUS));
            return None; // default handling still wants this
        }
        _ => return None,
    }
    Some(0)
}

/// Why the application could not start.
#[derive(Debug)]
pub enum Error {
    /// the window backend's error, as text (it doesn't export a nameable error type)
    Window(String),
    /// the GPU renderer could not be set up
    Gpu(gui_render::GpuError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Window(e) => write!(f, "could not create the window: {e}"),
            Error::Gpu(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Create a window and run the app until it is closed. `size` is logical px.
pub fn run<A: App + 'static>(title: &str, size: (i32, i32), app: A) -> Result<(), Error> {
    run_with(title, size, WindowOptions::default(), app)
}

/// `run` with options (custom titlebar). With `frameless`, `size` is the client area (the outer
/// window grows by the frame strip when the shadow is on).
pub fn run_with<A: App + 'static>(
    title: &str,
    size: (i32, i32),
    options: WindowOptions,
    app: A,
) -> Result<(), Error> {
    // WebView2 needs a single-threaded COM apartment on the UI thread, set up before the window
    #[cfg(feature = "webview")]
    let _apartment =
        windows_core::init_sta().map_err(|e| Error::Window(format!("COM init failed: {e:?}")))?;

    let runtime: Rc<RefCell<Option<Rt<A>>>> = Rc::new(RefCell::new(None));

    sys::enable_dpi_awareness();
    gui_core::set_accessibility(sys::read_accessibility());
    sys::set_clear_transparent(options.transparent);

    let transparent =
        options.transparent || options.desktop_glass || options.backdrop != Backdrop::Opaque;
    let ctl = Rc::new(CtlShared {
        queue: RefCell::new(VecDeque::new()),
        remote: Arc::new(Mutex::new(VecDeque::new())),
        name: options.name.map_or_else(|| title.to_string(), str::to_string),
        frameless: options.frameless,
        transparent,
        clear_transparent: options.transparent,
        backdrop: Cell::new(Backdrop::Opaque),
        dark: Cell::new(false),
        shadow: Cell::new(!options.no_shadow),
        close_hides: Cell::new(false),
        desktop_glass: Cell::new(false),
        desktop_refresh: Cell::new(options.desktop_refresh_ms),
        window_icons: Cell::new([0; 2]),
        tray: RefCell::new(tray::TrayState::default()),
        taskbar_created: Cell::new(tray::taskbar_created_message()),
        #[cfg(feature = "webview")]
        web: web::WebManager::default(),
    });
    let rt = runtime.clone();
    let mut builder = windows_window::Window::new(title)
        .client_size(size.0, size.1)
        .quit_on_close(true)
        .on_message(
            move |_hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize| -> Option<isize> {
                // messages that arrive during creation, or re-entrantly, are ignored
                let mut guard = rt.try_borrow_mut().ok()?;
                handle(guard.as_mut()?, msg, wparam, lparam)
            },
        );
    let mut ex_style: u32 = 0;
    if options.topmost {
        ex_style |= 0x0000_0008; // WS_EX_TOPMOST
    }
    if options.no_activate {
        ex_style |= 0x0800_0000; // WS_EX_NOACTIVATE
    }
    if options.click_through {
        ex_style |= 0x0008_0000 | 0x0000_0020 | 0x0000_0080; // LAYERED | TRANSPARENT | TOOLWINDOW
    }
    if ex_style != 0 {
        builder = builder.ex_style(ex_style);
    }
    let window = builder.create().map_err(|e| Error::Window(format!("{e:?}")))?;

    let hwnd = window.hwnd();
    let scale = sys::window_scale(hwnd);

    // `size` is logical. If the window came up at that many *device* pixels, grow it.
    // (If windows-window already scaled it, the client is big enough and we leave it.)
    let want = (
        (size.0 as f32 * scale).round() as i32,
        (size.1 as f32 * scale).round() as i32,
    );
    if window.client_size().0 < want.0 - 2 {
        sys::set_client_size(hwnd, want.0, want.1, (scale * 96.0).round() as u32);
    }

    if let Some(png) = options.icon_png {
        match gui_core::Image::from_png(png) {
            Ok(img) => ctl.set_icon(hwnd, &gui_core::WindowIcon::image(img)),
            Err(e) => eprintln!("gui: WindowOptions::icon_png is not a PNG this decoder reads: {e}"),
        }
    }

    let prev = sys::subclass(hwnd, sub_proc);
    SUB.with(|s| *s.borrow_mut() = Some((ctl.clone(), prev)));
    let wake_hwnd = hwnd as usize;
    // the window's name first: the waker, the effects and the proxy mailbox are all per window
    gui_core::fx::set_window_name(&ctl.name);
    gui_core::proxy::set_waker::<A::Msg>(move || sys::post_proxy(wake_hwnd));
    gui_core::set_clipboard(Box::new(WinClipboard(hwnd)));
    #[cfg(feature = "webview")]
    gui_core::set_web_control(Box::new(web::WebCtl::new(ctl.web.clone(), hwnd)));
    gui_core::set_tray_control(Box::new(WinTray {
        hwnd,
        shared: ctl.clone(),
    }));
    {
        let h = hwnd as usize;
        let q = ctl.remote.clone();
        gui_core::register_window(
            &ctl.name,
            move |c| {
                if let Ok(mut q) = q.lock() {
                    q.push_back(c);
                }
                sys::post_remote(h);
            },
            move || sys::cursor(h as *mut c_void),
            move || sys::is_foreground(h as *mut c_void),
        );
    }
    gui_core::set_window_control(Box::new(WinCtl {
        hwnd,
        shared: ctl.clone(),
    }));
    let (w, h) = window.client_size();
    let fail = |e: gui_render::GpuError| {
        // no console when started from Explorer: say it where the user will see it
        sys::error_box(hwnd, title, &e.to_string());
        Error::Gpu(e)
    };
    let (display, window_handle) = win32_handles(hwnd).map_err(fail)?;
    let created = Runtime::new(
        app,
        WinHost {
            #[cfg(feature = "webview")]
            web: ctl.web.clone(),
            hwnd,
            tracking_leave: Cell::new(false),
            high_surrogate: Cell::new(0),
            sys_consumed: Cell::new(false),
            frameless: options.frameless,
            ctl: ctl.clone(),
            nc_tracking: Cell::new(false),
            nc_pressed: Cell::new(None),
            grab: RefCell::new(None),
            last_frame: RefCell::new(Vec::new()),
            snap_origin: Cell::new((0, 0)),
        },
        display,
        window_handle,
        (w.max(1) as u32, h.max(1) as u32),
        scale,
        transparent,
    )
    .map_err(fail)?;
    if options.transparent {
        gui_core::set_translucent(true);
    }
    *runtime.borrow_mut() = Some(created);
    if options.frameless {
        // from here on there is no system caption/borders; WM_NCCALCSIZE / WM_SIZE follow.
        // With the shadow on the outer window grows by the frame strip so the client area
        // stays exactly `want`.
        sys::apply_frameless(hwnd, want.0, want.1, ctl.shadow.get());
        sys::apply_shadow(hwnd, true, ctl.shadow.get(), Backdrop::Opaque, true);
    }
    if options.transparent {
        sys::extend_transparent(hwnd);
    }
    // the start position, once the window has its final size (it decides where "centered" is)
    if let Some(margin) = options.bottom_center {
        sys::bottom_center(hwnd, (margin * scale).round() as i32);
    } else if let Some((x, y)) = options.position {
        sys::move_onto_screen(hwnd, (x * scale).round() as i32, (y * scale).round() as i32);
    } else if options.center {
        sys::center(hwnd);
    }
    ctl.apply(hwnd, Cmd::Dark(options.dark_mode));
    if options.backdrop != Backdrop::Opaque {
        ctl.apply(hwnd, Cmd::Backdrop(options.backdrop));
    }
    if options.desktop_glass {
        ctl.apply(hwnd, Cmd::DesktopGlass(true));
    }
    sys::invalidate(hwnd);
    // anything a thread sent before the window was ready
    sys::post_proxy(wake_hwnd);

    windows_window::run();
    Ok(())
}
