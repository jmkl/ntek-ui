//! Windows backend on windows-window: window + message loop, WM_* -> `gui_runtime::Runtime`.
//! To support another windowing crate, write a sibling backend like this one.

mod diag;
mod sys;
#[cfg(feature = "webview")]
mod web;

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use gui_core::{Event, KeyEvent, MouseButton, Point, WindowRole, resize_edge};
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
    /// custom titlebar: the client area is the whole window (see `WindowOptions`)
    frameless: bool,
    /// WM_NCMOUSELEAVE tracking is one-shot, like the client one
    nc_tracking: Cell<bool>,
    /// caption button (HT* code) the left button went down on
    nc_pressed: Cell<Option<isize>>,
}

/// Window creation options.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowOptions {
    /// Draw the titlebar yourself. The client area becomes the whole window; mark the drag
    /// area and the caption buttons with `Element::window_role` (or use `widgets::titlebar`).
    /// Resizing, dragging, snapping, double-click-to-maximize, the shadow and the Windows 11
    /// snap-layout flyout still come from the OS.
    pub frameless: bool,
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
    let client_pos = |lp: isize| {
        let (x, y) = sys::screen_to_client(hwnd, lp);
        Point { x, y }
    };
    match msg {
        // no system caption or borders: the whole window is client area
        sys::WM_NCCALCSIZE => {
            if wparam != 0 {
                sys::nccalcsize_frameless(hwnd, lparam);
                if diag::flags().nc_redraw {
                    return Some(0x0300); // WVR_REDRAW: no bit copy, repaint everything
                }
            }
            Some(0)
        }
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

fn handle<A: App>(rt: &mut Rt<A>, msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
    if rt.host().frameless {
        if let Some(r) = handle_frame(rt, msg, wparam, lparam) {
            return Some(r);
        }
    }
    let hwnd = rt.host().hwnd;
    let pos = |lp: isize| {
        let (x, y) = sys::lparam_xy(lp);
        Point { x, y }
    };
    match msg {
        // the modal move/size loop: low-latency presenting while an edge is being dragged
        #[cfg(feature = "webview")]
        sys::WM_MOVE => rt.host().web.window_moved(),
        #[cfg(feature = "webview")]
        sys::WM_CLOSE => {
            rt.host().web.close_all();
            return None; // the window still closes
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
        sys::WM_DPICHANGED => {
            rt.set_scale((wparam & 0xFFFF) as f32 / 96.0);
            sys::apply_suggested_rect(hwnd, lparam); // triggers WM_SIZE
        }
        sys::WM_PAINT => {
            sys::validate(hwnd);
            let t = std::time::Instant::now();
            rt.paint();
            if diag::flags().trace {
                diag::log(&format!(
                    "WM_PAINT paint={:.2}ms",
                    t.elapsed().as_secs_f64() * 1000.0
                ));
            }
        }
        sys::WM_ERASEBKGND => return Some(1),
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
        // (WM_SYSKEYDOWN is left to the default handler so Alt+F4 etc. keep working.)
        sys::WM_KEYDOWN | sys::WM_KEYUP => {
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

/// `run` with options (custom titlebar). With `frameless`, `size` is the whole window.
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

    let rt = runtime.clone();
    let window = windows_window::Window::new(title)
        .client_size(size.0, size.1)
        .quit_on_close(true)
        .on_message(
            move |_hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize| -> Option<isize> {
                // messages that arrive during creation, or re-entrantly, are ignored
                let mut guard = rt.try_borrow_mut().ok()?;
                handle(guard.as_mut()?, msg, wparam, lparam)
            },
        )
        .create()
        .map_err(|e| Error::Window(format!("{e:?}")))?;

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

    gui_core::set_clipboard(Box::new(WinClipboard(hwnd)));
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
            web: web::WebManager::default(),
            hwnd,
            tracking_leave: Cell::new(false),
            high_surrogate: Cell::new(0),
            frameless: options.frameless,
            nc_tracking: Cell::new(false),
            nc_pressed: Cell::new(None),
        },
        display,
        window_handle,
        (w.max(1) as u32, h.max(1) as u32),
        scale,
    )
    .map_err(fail)?;
    *runtime.borrow_mut() = Some(created);
    if options.frameless {
        // from here on the client area is the whole window; WM_NCCALCSIZE / WM_SIZE follow
        sys::apply_frameless(hwnd, want.0, want.1);
    }
    sys::invalidate(hwnd);

    windows_window::run();
    Ok(())
}
