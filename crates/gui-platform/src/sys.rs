//! The Win32 items we need, declared by hand so there is no `windows` crate dependency
//! yet. Swap for windows-rs whenever it's convenient.

use std::ffi::c_void;

use gui_core::{Key, Modifiers, MouseButton};

pub const WM_SIZE: u32 = 0x0005;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_DWMCOMPOSITIONCHANGED: u32 = 0x031E;
pub const WM_ENTERSIZEMOVE: u32 = 0x0231;
pub const WM_EXITSIZEMOVE: u32 = 0x0232;
pub const WM_DROPFILES: u32 = 0x0233;
pub const WM_NCCALCSIZE: u32 = 0x0083;
pub const WM_NCHITTEST: u32 = 0x0084;
pub const WM_NCMOUSEMOVE: u32 = 0x00A0;
pub const WM_NCLBUTTONDOWN: u32 = 0x00A1;
pub const WM_NCLBUTTONUP: u32 = 0x00A2;
pub const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
pub const WM_NCMOUSELEAVE: u32 = 0x02A2;
pub const SIZE_MINIMIZED: usize = 1;
pub const SIZE_MAXIMIZED: usize = 2;

// WM_NCHITTEST results
pub const HTCLIENT: isize = 1;
pub const HTCAPTION: isize = 2;
pub const HTMINBUTTON: isize = 8;
pub const HTMAXBUTTON: isize = 9;
pub const HTLEFT: isize = 10;
pub const HTRIGHT: isize = 11;
pub const HTTOP: isize = 12;
pub const HTTOPLEFT: isize = 13;
pub const HTTOPRIGHT: isize = 14;
pub const HTBOTTOM: isize = 15;
pub const HTBOTTOMLEFT: isize = 16;
pub const HTBOTTOMRIGHT: isize = 17;
pub const HTCLOSE: isize = 20;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_SYSCHAR: u32 = 0x0106;
pub const WM_CHAR: u32 = 0x0102;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_MOUSEHWHEEL: u32 = 0x020E;
pub const WM_MOVE: u32 = 0x0003;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_SETTINGCHANGE: u32 = 0x001A;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
struct Pt {
    x: i32,
    y: i32,
}

#[repr(C)]
struct TrackMouseEventT {
    size: u32,
    flags: u32,
    hwnd: *mut c_void,
    hover_time: u32,
}

#[repr(C)]
struct NcCalcSizeParams {
    rgrc: [Rect; 3],
    lppos: *mut c_void,
}

#[repr(C)]
struct Margins {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalFree(mem: *mut c_void) -> *mut c_void;
    fn GlobalLock(mem: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(mem: *mut c_void) -> i32;
    fn GetCurrentThreadId() -> u32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, win_ini: u32) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        hkey: isize,
        sub_key: *const u16,
        value: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        len: *mut u32,
    ) -> i32;
}

/// The user's accessibility settings: Animation effects (SPI_GETCLIENTAREAANIMATION),
/// Transparency effects (`EnableTransparency` under the Personalize key) and a high contrast
/// theme (SPI_GETHIGHCONTRAST).
pub fn read_accessibility() -> gui_core::Accessibility {
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    const SPI_GETHIGHCONTRAST: u32 = 0x0042;
    const HCF_HIGHCONTRASTON: u32 = 1;
    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x10;
    #[repr(C)]
    struct HighContrast {
        size: u32,
        flags: u32,
        scheme: *mut u16,
    }
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    unsafe {
        let mut animate: i32 = 1;
        let ok = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut animate as *mut i32 as *mut c_void,
            0,
        );
        let mut hc = HighContrast {
            size: std::mem::size_of::<HighContrast>() as u32,
            flags: 0,
            scheme: std::ptr::null_mut(),
        };
        let hc_ok = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.size,
            &mut hc as *mut HighContrast as *mut c_void,
            0,
        );
        let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let val = wide("EnableTransparency");
        let mut data: u32 = 1;
        let mut len = 4u32;
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut c_void,
            &mut len,
        );
        gui_core::Accessibility {
            reduce_motion: ok != 0 && animate == 0,
            reduce_transparency: r == 0 && data == 0,
            high_contrast: hc_ok != 0 && hc.flags & HCF_HIGHCONTRASTON != 0,
        }
    }
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmExtendFrameIntoClientArea(hwnd: *mut c_void, margins: *const Margins) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
    fn IsZoomed(hwnd: *mut c_void) -> i32;
    fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn InvalidateRect(hwnd: *mut c_void, rect: *const c_void, erase: i32) -> i32;
    fn ValidateRect(hwnd: *mut c_void, rect: *const c_void) -> i32;
    fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
    fn GetWindowLongW(hwnd: *mut c_void, index: i32) -> i32;
    fn AdjustWindowRectExForDpi(
        rect: *mut Rect,
        style: u32,
        menu: i32,
        ex_style: u32,
        dpi: u32,
    ) -> i32;
    fn SetWindowPos(
        hwnd: *mut c_void,
        after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
    fn IsIconic(hwnd: *mut c_void) -> i32;
    fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
    fn AttachThreadInput(from: u32, to: u32, attach: i32) -> i32;
    fn BringWindowToTop(hwnd: *mut c_void) -> i32;
    fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    fn AllowSetForegroundWindow(pid: u32) -> i32;
    fn SetActiveWindow(hwnd: *mut c_void) -> *mut c_void;
    fn SetFocus(hwnd: *mut c_void) -> *mut c_void;
    fn GetFocus() -> *mut c_void;
    fn OpenClipboard(hwnd: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(format: u32) -> *mut c_void;
    fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
    fn LoadCursorW(instance: *mut c_void, name: usize) -> *mut c_void;
    fn SetCursor(cursor: *mut c_void) -> *mut c_void;
    fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    fn GetClientRect(hwnd: *mut c_void, rect: *mut Rect) -> i32;
    fn GetWindowRect(hwnd: *mut c_void, rect: *mut Rect) -> i32;
    fn GetKeyState(vk: i32) -> i16;
    fn SetCapture(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseCapture() -> i32;
    fn ScreenToClient(hwnd: *mut c_void, pt: *mut Pt) -> i32;
    fn GetCursorPos(pt: *mut Pt) -> i32;
    fn TrackMouseEvent(t: *mut TrackMouseEventT) -> i32;
}

const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const TME_LEAVE: u32 = 0x0002;
const TME_NONCLIENT: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const SM_CXSIZEFRAME: i32 = 32;
const SM_CYSIZEFRAME: i32 = 33;
const SM_CXPADDEDBORDER: i32 = 92;
const WM_SYSCOMMAND: u32 = 0x0112;
const SC_MINIMIZE: usize = 0xF020;
const SC_MAXIMIZE: usize = 0xF030;
const SC_CLOSE: usize = 0xF060;
const SC_RESTORE: usize = 0xF120;

pub fn invalidate(hwnd: *mut c_void) {
    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

pub fn validate(hwnd: *mut c_void) {
    unsafe {
        ValidateRect(hwnd, std::ptr::null());
    }
}

/// Modal error box, for failures before there is any UI of our own to show them in.
pub fn error_box(hwnd: *mut c_void, title: &str, text: &str) {
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (t, c) = (wide(text), wide(title));
    unsafe {
        MessageBoxW(hwnd, t.as_ptr(), c.as_ptr(), 0x10); // MB_ICONERROR
    }
}

/// Client-area size as the OS reports it right now.
pub fn client_size(hwnd: *mut c_void) -> (i32, i32) {
    let mut r = Rect::default();
    unsafe {
        GetClientRect(hwnd, &mut r);
    }
    (r.right - r.left, r.bottom - r.top)
}

/// Outer window rectangle in screen coordinates.
pub fn window_rect(hwnd: *mut c_void) -> Rect {
    let mut r = Rect::default();
    unsafe {
        GetWindowRect(hwnd, &mut r);
    }
    r
}

/// (x, y) from an LPARAM, signed.
pub fn lparam_xy(lparam: isize) -> (f32, f32) {
    let x = (lparam & 0xFFFF) as u16 as i16 as f32;
    let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as f32;
    (x, y)
}

/// (width, height) from the LPARAM of WM_SIZE.
pub fn lparam_size(lparam: isize) -> (u32, u32) {
    ((lparam & 0xFFFF) as u32, ((lparam >> 16) & 0xFFFF) as u32)
}

// ---------- DPI / window size ----------

/// Call before creating any window. Fails harmlessly if awareness was already set.
pub fn enable_dpi_awareness() {
    const PER_MONITOR_AWARE_V2: isize = -4;
    unsafe {
        SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2);
    }
}

/// Device pixels per logical pixel for this window's monitor (1.0 = 96 dpi).
pub fn window_scale(hwnd: *mut c_void) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

/// Resize the window so its *client* area is `w` x `h` device pixels.
pub fn set_client_size(hwnd: *mut c_void, w: i32, h: i32, dpi: u32) {
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut r = Rect {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        AdjustWindowRectExForDpi(&mut r, style, 0, ex, dpi);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Apply the OS-suggested rect from WM_DPICHANGED (`lparam` points at a RECT).
pub fn apply_suggested_rect(hwnd: *mut c_void, lparam: isize) {
    unsafe {
        let r = *(lparam as *const Rect);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

// ---------- mouse ----------

/// Give keyboard focus back to our own window if something else has it. An embedded web view
/// is a child window that keeps the keyboard after it was used; clicking our own UI does not
/// move it by itself, so typing would go to the page instead of the field that was clicked.
pub fn take_focus(hwnd: *mut c_void) {
    unsafe {
        if GetFocus() != hwnd {
            SetFocus(hwnd);
        }
    }
}

/// Keep receiving mouse messages while a button is held, even outside the window.
pub fn capture(hwnd: *mut c_void) {
    unsafe {
        SetCapture(hwnd);
    }
}

pub fn release_capture() {
    unsafe {
        ReleaseCapture();
    }
}

/// Ask for one WM_MOUSELEAVE when the pointer leaves the client area.
pub fn track_mouse_leave(hwnd: *mut c_void) {
    let mut t = TrackMouseEventT {
        size: std::mem::size_of::<TrackMouseEventT>() as u32,
        flags: TME_LEAVE,
        hwnd,
        hover_time: 0,
    };
    unsafe {
        TrackMouseEvent(&mut t);
    }
}

pub fn button_of(msg: u32) -> MouseButton {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP => MouseButton::Left,
        WM_RBUTTONDOWN | WM_RBUTTONUP => MouseButton::Right,
        _ => MouseButton::Middle,
    }
}

/// Wheel messages carry *screen* coordinates; convert to client device pixels.
pub fn screen_to_client(hwnd: *mut c_void, lparam: isize) -> (f32, f32) {
    let (x, y) = lparam_xy(lparam);
    let mut p = Pt {
        x: x as i32,
        y: y as i32,
    };
    unsafe {
        ScreenToClient(hwnd, &mut p);
    }
    (p.x as f32, p.y as f32)
}

/// Wheel notches from the WPARAM of WM_MOUSEWHEEL / WM_MOUSEHWHEEL.
pub fn wheel_notches(wparam: usize) -> f32 {
    ((wparam >> 16) as u16 as i16) as f32 / 120.0
}

// ---------- keyboard ----------

fn down(vk: i32) -> bool {
    unsafe { GetKeyState(vk) < 0 }
}

pub fn modifiers() -> Modifiers {
    Modifiers {
        shift: down(0x10),
        ctrl: down(0x11),
        alt: down(0x12),
    }
}

/// Virtual-key code -> `Key`.
pub fn map_vk(vk: u32) -> Key {
    match vk {
        0x08 => Key::Backspace,
        0x09 => Key::Tab,
        0x0D => Key::Enter,
        0x1B => Key::Escape,
        0x20 => Key::Space,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0x23 => Key::End,
        0x24 => Key::Home,
        0x25 => Key::Left,
        0x26 => Key::Up,
        0x27 => Key::Right,
        0x28 => Key::Down,
        0x2E => Key::Delete,
        0x70..=0x7B => Key::F((vk - 0x6F) as u8),
        // OEM punctuation keys, named by their unshifted US-layout character
        0xBA => Key::Char(';'),
        0xBB => Key::Char('='),
        0xBC => Key::Char(','),
        0xBD => Key::Char('-'),
        0xBE => Key::Char('.'),
        0xBF => Key::Char('/'),
        0xC0 => Key::Char('`'),
        0xDB => Key::Char('['),
        0xDC => Key::Char('\\'),
        0xDD => Key::Char(']'),
        0xDE => Key::Char('\''),
        0x30..=0x39 | 0x41..=0x5A => Key::Char((vk as u8 as char).to_ascii_lowercase()),
        other => Key::Other(other),
    }
}

/// Bit 30 of a key message's LPARAM: the key was already down (auto-repeat).
pub fn is_repeat(lparam: isize) -> bool {
    (lparam >> 30) & 1 == 1
}

// ---------- custom (frameless) titlebar ----------

pub fn is_zoomed(hwnd: *mut c_void) -> bool {
    unsafe { IsZoomed(hwnd) != 0 }
}

/// Whether `hwnd` is the foreground window (the one the user is working in). Any thread.
pub fn is_foreground(hwnd: *mut c_void) -> bool {
    unsafe { GetForegroundWindow() == hwnd }
}

/// Frame strip sizes for the shadow (see `nccalcsize_frameless`): `(side, bottom, top)` insets
/// in device px - a frame thickness on the sides / bottom, and one scaled px on top (Windows 11
/// obscures the top 1-2 rows otherwise; the same empirical formula tao/GPUI use).
fn frame_strip(hwnd: *mut c_void) -> (i32, i32, i32) {
    unsafe {
        let dpi = GetDpiForWindowSafe(hwnd);
        let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        let fx = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + pad;
        let fy = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + pad;
        let top = ((dpi as f32 / 96.0).round() as i32).max(1);
        (fx, fy, top)
    }
}

/// Extra outer size a shadowed frameless window needs so its *client* area keeps the size the
/// app asked for: the non-client strip below is part of the window rect, not of the client.
pub fn shadow_insets(hwnd: *mut c_void) -> (i32, i32) {
    let (fx, fy, top) = frame_strip(hwnd);
    (2 * fx, top + fy)
}

/// `WM_NCCALCSIZE` with wParam TRUE: normally make the client area the whole window, i.e. no
/// system caption and borders. With `leave_frame` (the shadow is on) a frame-thickness strip
/// stays non-client on the sides / bottom and a scaled px on top instead: that strip is the
/// frame DWM hangs the drop shadow (and the 1px border) on. If the client area covers the
/// whole window there is no frame, and DWM draws no shadow however its attributes are set -
/// which is why tao/GPUI/winit all keep the strip in `WM_NCCALCSIZE` rather than relying on
/// `DwmExtendFrameIntoClientArea`. A maximized window is positioned by Windows `frame` px
/// outside the screen on every side, so it is pulled back in either way; otherwise its edges
/// would be cut off.
pub fn nccalcsize_frameless(hwnd: *mut c_void, lparam: isize, leave_frame: bool) {
    unsafe {
        let zoomed = IsZoomed(hwnd) != 0;
        if !zoomed && !leave_frame {
            return;
        }
        let (fx, fy, top) = frame_strip(hwnd);
        let p = &mut *(lparam as *mut NcCalcSizeParams);
        p.rgrc[0].left += fx;
        p.rgrc[0].right -= fx;
        p.rgrc[0].top += if zoomed { fy } else { top };
        p.rgrc[0].bottom -= fy;
    }
}

/// Switch an existing window to the custom frame: keep the native window styles (so snapping
/// and the animations keep working), size the window to `w` x `h` device px of *client* area -
/// plus the frame strip when `leave_frame` keeps one for the shadow - and re-run NCCALCSIZE.
pub fn apply_frameless(hwnd: *mut c_void, w: i32, h: i32, leave_frame: bool) {
    unsafe {
        let m = frame_margins(gui_core::Backdrop::Opaque);
        DwmExtendFrameIntoClientArea(hwnd, &m);
        let (ow, oh) = if leave_frame {
            let (dx, dy) = shadow_insets(hwnd);
            (w + dx, h + dy)
        } else {
            (w, h)
        };
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            ow,
            oh,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// One-shot `WM_NCMOUSELEAVE` request, the non-client twin of `track_mouse_leave`.
pub fn track_nc_leave(hwnd: *mut c_void) {
    let mut t = TrackMouseEventT {
        size: std::mem::size_of::<TrackMouseEventT>() as u32,
        flags: TME_LEAVE | TME_NONCLIENT,
        hwnd,
        hover_time: 0,
    };
    unsafe {
        TrackMouseEvent(&mut t);
    }
}

pub fn is_caption_button(code: isize) -> bool {
    matches!(code, HTMINBUTTON | HTMAXBUTTON | HTCLOSE)
}

/// Do what clicking a caption button means. Posted, not sent: the resulting messages must not
/// re-enter the window procedure while it is still borrowed.
pub fn caption_action(hwnd: *mut c_void, code: isize) {
    let sc = match code {
        HTMINBUTTON => SC_MINIMIZE,
        HTMAXBUTTON if is_zoomed(hwnd) => SC_RESTORE,
        HTMAXBUTTON => SC_MAXIMIZE,
        HTCLOSE => SC_CLOSE,
        _ => return,
    };
    unsafe {
        PostMessageW(hwnd, WM_SYSCOMMAND, sc, 0);
    }
}

pub fn ht_for_edge(e: gui_core::ResizeEdge) -> isize {
    use gui_core::ResizeEdge::*;
    match e {
        Left => HTLEFT,
        Right => HTRIGHT,
        Top => HTTOP,
        Bottom => HTBOTTOM,
        TopLeft => HTTOPLEFT,
        TopRight => HTTOPRIGHT,
        BottomLeft => HTBOTTOMLEFT,
        BottomRight => HTBOTTOMRIGHT,
    }
}

// ---------- clipboard / cursor ----------

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;
pub const WM_SETCURSOR: u32 = 0x0020;

/// Closes the clipboard on every exit path.
struct ClipboardGuard;
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

fn open_clipboard(hwnd: *mut c_void) -> Option<ClipboardGuard> {
    // another process may hold it for a moment
    for _ in 0..5 {
        if unsafe { OpenClipboard(hwnd) } != 0 {
            return Some(ClipboardGuard);
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    None
}

/// Plain text from the clipboard (CRLF kept as is; the caller normalises).
pub fn clipboard_get(hwnd: *mut c_void) -> Option<String> {
    let _g = open_clipboard(hwnd)?;
    unsafe {
        let h = GetClipboardData(CF_UNICODETEXT);
        if h.is_null() {
            return None;
        }
        let p = GlobalLock(h) as *const u16;
        if p.is_null() {
            return None;
        }
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
        GlobalUnlock(h);
        Some(s)
    }
}

pub fn clipboard_set(hwnd: *mut c_void, text: &str) {
    let Some(_g) = open_clipboard(hwnd) else {
        return;
    };
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
        if mem.is_null() {
            return;
        }
        let p = GlobalLock(mem) as *mut u16;
        if p.is_null() {
            GlobalFree(mem);
            return;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
        GlobalUnlock(mem);
        EmptyClipboard();
        // on success the system owns `mem`; on failure it is still ours
        if SetClipboardData(CF_UNICODETEXT, mem).is_null() {
            GlobalFree(mem);
        }
    }
}

/// Set the system cursor to a stock shape.
pub fn set_cursor(icon: gui_core::CursorIcon) {
    use gui_core::CursorIcon as C;
    if icon == C::Hidden {
        // SetCursor(NULL): the app draws its own cursor.
        unsafe { SetCursor(std::ptr::null_mut()) };
        return;
    }
    let id = match icon {
        C::Arrow => 32512,
        C::Text => 32513,
        C::Pointer => 32649,
        C::ResizeH => 32644,
        C::ResizeV => 32645,
        C::NotAllowed => 32648,
        C::Hidden => 32512, // handled above; unreachable
    };
    unsafe {
        SetCursor(LoadCursorW(std::ptr::null_mut(), id));
    }
}

// ---------- window control (see gui_core::Window) ----------

#[repr(C)]
struct MonitorInfo {
    size: u32,
    monitor: Rect,
    work: Rect,
    flags: u32,
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmGetWindowAttribute(hwnd: *mut c_void, attr: u32, value: *mut c_void, size: u32) -> i32;
    fn DwmSetWindowAttribute(hwnd: *mut c_void, attr: u32, value: *const c_void, size: u32) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowTextW(hwnd: *mut c_void, text: *const u16) -> i32;
    fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, value: isize) -> isize;
    fn CallWindowProcW(
        prev: isize,
        hwnd: *mut c_void,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize;
    fn SetWindowLongW(hwnd: *mut c_void, index: i32, value: i32) -> i32;
    fn MonitorFromRect(rect: *const Rect, flags: u32) -> *mut c_void;
    fn MonitorFromWindow(hwnd: *mut c_void, flags: u32) -> *mut c_void;
    fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
}

const SWP_NOSIZE: u32 = 0x0001;
const HWND_TOPMOST: isize = -1;
const HWND_NOTOPMOST: isize = -2;
const WS_EX_TOPMOST: u32 = 0x0000_0008;

/// Set the client area to `w` x `h` device px. A shadowed frameless window keeps a
/// frame-thickness non-client strip (see `nccalcsize_frameless`), so its outer rect grows by
/// the strip; without the shadow the client area is the whole window and it is sized directly.
pub fn resize_client(hwnd: *mut c_void, w: i32, h: i32, frameless: bool, leave_frame: bool) {
    if frameless {
        let (ow, oh) = if leave_frame {
            let (dx, dy) = shadow_insets(hwnd);
            (w + dx, h + dy)
        } else {
            (w, h)
        };
        unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                ow,
                oh,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    } else {
        set_client_size(hwnd, w, h, GetDpiForWindowSafe(hwnd));
    }
}

#[allow(non_snake_case)]
fn GetDpiForWindowSafe(hwnd: *mut c_void) -> u32 {
    let d = unsafe { GetDpiForWindow(hwnd) };
    if d == 0 { 96 } else { d }
}

/// Size of a small icon (tray) at the window's DPI, device px.
pub fn small_icon_px(hwnd: *mut c_void) -> u32 {
    const SM_CXSMICON: i32 = 49;
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindowSafe(hwnd)).max(16) as u32 }
}

/// Move the window frame's top-left to (x, y) on the virtual screen, device px.
pub fn move_to(hwnd: *mut c_void, x: i32, y: i32) {
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Move the window's top-left to `(x, y)` (device px, virtual screen). If that leaves less than a
/// 64 px square of the window on any monitor (a saved position from a monitor that is gone), the
/// window is put on the nearest monitor's work area instead, as far as needed to be reachable.
pub fn move_onto_screen(hwnd: *mut c_void, x: i32, y: i32) {
    unsafe {
        let r = window_rect(hwnd);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let probe = Rect {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let m = MonitorFromRect(&probe, 2); // MONITOR_DEFAULTTONEAREST
        let mut info = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            monitor: Rect::default(),
            work: Rect::default(),
            flags: 0,
        };
        if m.is_null() || GetMonitorInfoW(m, &mut info) == 0 {
            move_to(hwnd, x, y);
            return;
        }
        // keep a grabbable part of the window (its title strip) inside the work area
        const KEEP: i32 = 64;
        let wk = info.work;
        let x = x.clamp(wk.left + KEEP - w, wk.right - KEEP);
        let y = y.clamp(wk.top, wk.bottom - KEEP);
        move_to(hwnd, x, y);
    }
}

/// The mouse cursor: `(screen, client)` positions in logical px, or `None` if Windows has no
/// cursor position (a locked desktop). Safe from any thread.
pub fn cursor(hwnd: *mut c_void) -> Option<((f32, f32), (f32, f32))> {
    unsafe {
        let mut p = Pt { x: 0, y: 0 };
        if GetCursorPos(&mut p) == 0 {
            return None;
        }
        let k = window_scale(hwnd).max(0.01);
        let screen = (p.x as f32 / k, p.y as f32 / k);
        let mut c = p;
        ScreenToClient(hwnd, &mut c);
        Some((screen, (c.x as f32 / k, c.y as f32 / k)))
    }
}

/// Center the window on the work area of its monitor.
pub fn center(hwnd: *mut c_void) {
    unsafe {
        let m = MonitorFromWindow(hwnd, 2); // MONITOR_DEFAULTTONEAREST
        let mut info = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            monitor: Rect::default(),
            work: Rect::default(),
            flags: 0,
        };
        if m.is_null() || GetMonitorInfoW(m, &mut info) == 0 {
            return;
        }
        let r = window_rect(hwnd);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let x = info.work.left + ((info.work.right - info.work.left) - w) / 2;
        let y = info.work.top + ((info.work.bottom - info.work.top) - h) / 2;
        move_to(hwnd, x, y);
    }
}

/// Place the window bottom-center of its monitor's work area, `margin`
/// device px above the work-area bottom edge.
pub fn bottom_center(hwnd: *mut c_void, margin: i32) {
    unsafe {
        let m = MonitorFromWindow(hwnd, 2); // MONITOR_DEFAULTTONEAREST
        let mut info = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            monitor: Rect::default(),
            work: Rect::default(),
            flags: 0,
        };
        if m.is_null() || GetMonitorInfoW(m, &mut info) == 0 {
            return;
        }
        let r = window_rect(hwnd);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let x = info.work.left + ((info.work.right - info.work.left) - w) / 2;
        let y = info.work.bottom - h - margin;
        move_to(hwnd, x, y);
    }
}

pub fn set_topmost(hwnd: *mut c_void, on: bool) {
    unsafe {
        SetWindowPos(
            hwnd,
            (if on { HWND_TOPMOST } else { HWND_NOTOPMOST }) as *mut c_void,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Put the window in front of the others and give it the keyboard focus, restored if minimized
/// and shown if hidden.
///
/// Windows only lets the foreground thread hand out the focus, so from the background a plain
/// `SetForegroundWindow` just flashes the taskbar. The usual way around it is to attach our
/// input queue to the foreground thread's for a moment: then we count as the foreground thread.
/// The brief topmost toggle raises the window visually even if the focus is still refused.
pub fn bring_to_front(hwnd: *mut c_void) {
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    let was_top = is_topmost(hwnd);
    unsafe {
        ShowWindow(
            hwnd,
            if IsIconic(hwnd) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        let fg = GetForegroundWindow();
        let fg_thread = if fg.is_null() || fg == hwnd {
            0
        } else {
            GetWindowThreadProcessId(fg, std::ptr::null_mut())
        };
        let me = GetCurrentThreadId();
        // A process may take the foreground only if it got the last input event. A synthetic
        // Alt press counts as that (the well-known trick); AllowSetForegroundWindow(ANY) is
        // cheap insurance next to it.
        AllowSetForegroundWindow(u32::MAX);
        keybd_event(0x12, 0, 0, 0); // VK_MENU down
        keybd_event(0x12, 0, 0x0002, 0); // ... and up (KEYEVENTF_KEYUP)
        let attached =
            fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
        set_topmost(hwnd, true);
        if !was_top {
            set_topmost(hwnd, false);
        }
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        SetActiveWindow(hwnd);
        SetFocus(hwnd);
        if attached {
            AttachThreadInput(me, fg_thread, 0);
        }
        if GetForegroundWindow() != hwnd {
            eprintln!(
                "gui: bring_to_front: Windows kept the focus elsewhere (the window was raised only)"
            );
        }
    }
}

pub fn is_topmost(hwnd: *mut c_void) -> bool {
    unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 }
}

pub fn set_title(hwnd: *mut c_void, title: &str) {
    let w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

/// Minimize / maximize / restore / close through the system menu commands, posted so the
/// resulting messages arrive after the current one is finished.
pub fn post_command(hwnd: *mut c_void, cmd: WindowCmd) {
    let sc = match cmd {
        WindowCmd::Minimize => SC_MINIMIZE,
        WindowCmd::Maximize => SC_MAXIMIZE,
        WindowCmd::Restore => SC_RESTORE,
        WindowCmd::Close => SC_CLOSE,
    };
    unsafe {
        PostMessageW(hwnd, WM_SYSCOMMAND, sc, 0);
    }
}

#[derive(Clone, Copy)]
pub enum WindowCmd {
    Minimize,
    Maximize,
    Restore,
    Close,
}

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
const DWMWA_NCRENDERING_POLICY: u32 = 2;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_CAPTION_COLOR: u32 = 35;

pub const WM_SETTEXT: u32 = 0x000C;
pub const WM_NCPAINT: u32 = 0x0085;
pub const WM_NCACTIVATE: u32 = 0x0086;
const WS_VISIBLE: u32 = 0x1000_0000;

pub fn def_proc(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// `WM_SETTEXT` of a frameless window. The default procedure repaints the (hidden) system
/// caption over our client area unless the window is invisible while it runs.
pub fn set_text_quiet(hwnd: *mut c_void, wparam: usize, lparam: isize) -> isize {
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        SetWindowLongW(hwnd, GWL_STYLE, (style & !WS_VISIBLE) as i32);
        let r = DefWindowProcW(hwnd, WM_SETTEXT, wparam, lparam);
        SetWindowLongW(hwnd, GWL_STYLE, style as i32);
        r
    }
}

pub fn set_dark_mode(hwnd: *mut c_void, on: bool) {
    let v: i32 = on as i32;
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &v as *const i32 as *const c_void,
            4,
        );
    }
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetStockObject(index: i32) -> *mut c_void;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn FillRect(hdc: *mut c_void, rect: *const Rect, brush: *mut c_void) -> i32;
    fn GetDC(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
}

/// Paint the client area of `hdc` black (alpha 0 as far as DWM is concerned).
pub fn fill_black(hdc: *mut c_void, hwnd: *mut c_void) {
    const BLACK_BRUSH: i32 = 4;
    if hdc.is_null() {
        return;
    }
    let mut r = Rect::default();
    unsafe {
        GetClientRect(hwnd, &mut r);
        FillRect(hdc, &r, GetStockObject(BLACK_BRUSH));
    }
}

/// Black out the window's own bitmap (see `fill_black`).
pub fn clear_window(hwnd: *mut c_void) {
    unsafe {
        let dc = GetDC(hwnd);
        if !dc.is_null() {
            fill_black(dc, hwnd);
            ReleaseDC(hwnd, dc);
        }
    }
}

/// What DWM considers the visible frame (DWMWA_EXTENDED_FRAME_BOUNDS), screen coordinates.
pub fn dwm_frame_bounds(hwnd: *mut c_void) -> Rect {
    let mut r = Rect::default();
    unsafe {
        DwmGetWindowAttribute(hwnd, 9, &mut r as *mut Rect as *mut c_void, 16);
    }
    r
}

/// One line describing the window geometry, for the trace log.
pub fn geometry_report(hwnd: *mut c_void) -> String {
    let w = window_rect(hwnd);
    let f = dwm_frame_bounds(hwnd);
    let (cw, ch) = client_size(hwnd);
    format!(
        "window=({},{})-({},{}) = {}x{}  dwm_frame=({},{})-({},{}) = {}x{}  client={}x{}  dpi={}  zoomed={}",
        w.left,
        w.top,
        w.right,
        w.bottom,
        w.right - w.left,
        w.bottom - w.top,
        f.left,
        f.top,
        f.right,
        f.bottom,
        f.right - f.left,
        f.bottom - f.top,
        cw,
        ch,
        GetDpiForWindowSafe(hwnd),
        is_zoomed(hwnd)
    )
}

/// Grow the window by one pixel and back. A user's drag-resize makes DWM recompute the
/// backdrop region (an unpainted strip along the right / bottom edge disappears); changing the
/// frame state alone doesn't, so do the same thing programmatically.
pub fn nudge_size(hwnd: *mut c_void) {
    let r = window_rect(hwnd);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
    unsafe {
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, w + 1, h + 1, flags);
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, w, h, flags);
    }
}

/// Select the DWM system backdrop behind the window (Windows 11 22H2+). Non-opaque materials
/// extend the frame over the whole client area so they show wherever the window's own bitmap
/// is black / transparent. Returns false when the system rejects it.
/// How far DWM's frame reaches into the client area. Only a system backdrop needs that (the
/// whole client area, so the material shows wherever our bitmap is transparent); with an
/// opaque backdrop the frame stays in the non-client strip `WM_NCCALCSIZE` leaves for the
/// shadow, and extending it 1px into the client (as this used to) neither creates that strip
/// nor a shadow - DWM derives the frame from the window rect minus the client rect.
/// `WindowOptions::transparent` was set: the client area must stay a see-through sheet even
/// with no backdrop material, or DWM shows its (black) window bitmap where we draw nothing.
static CLEAR_TRANSPARENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_clear_transparent(on: bool) {
    CLEAR_TRANSPARENT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Make the whole client area a see-through sheet (see `CLEAR_TRANSPARENT`).
pub fn extend_transparent(hwnd: *mut c_void) {
    let m = frame_margins(gui_core::Backdrop::Opaque);
    unsafe {
        DwmExtendFrameIntoClientArea(hwnd, &m);
    }
}

fn frame_margins(b: gui_core::Backdrop) -> Margins {
    if b != gui_core::Backdrop::Opaque
        || CLEAR_TRANSPARENT.load(std::sync::atomic::Ordering::Relaxed)
    {
        Margins {
            left: -1,
            right: -1,
            top: -1,
            bottom: -1,
        }
    } else {
        Margins {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
        }
    }
}

/// (Re)assert the DWM side of the shadow: non-client rendering follows `shadow`. The frame
/// itself comes from the non-client strip `nccalcsize_frameless` leaves when the shadow is on
/// (toggled through `SWP_FRAMECHANGED` here), not from the margins. Cheap enough to repeat
/// whenever Windows may have reset it (activation, restore from maximized, composition
/// changes).
pub fn apply_shadow(
    hwnd: *mut c_void,
    frameless: bool,
    shadow: bool,
    b: gui_core::Backdrop,
    frame_changed: bool,
) {
    if !frameless {
        return;
    }
    let margins = frame_margins(b);
    let policy: i32 = if shadow { 2 } else { 1 }; // DWMNCRP_ENABLED / DWMNCRP_DISABLED
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &policy as *const i32 as *const c_void,
            4,
        );
        DwmExtendFrameIntoClientArea(hwnd, &margins);
        if frame_changed {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

pub fn set_backdrop(
    hwnd: *mut c_void,
    b: gui_core::Backdrop,
    frameless: bool,
    shadow: bool,
) -> bool {
    use gui_core::Backdrop as B;
    let kind: i32 = match b {
        B::Opaque => 1, // DWMSBT_NONE
        B::Mica => 2,
        B::Acrylic => 3,
        B::Tabbed => 4,
    };
    let margins = frame_margins(b);
    let ok;
    unsafe {
        DwmExtendFrameIntoClientArea(hwnd, &margins);
        ok = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &kind as *const i32 as *const c_void,
            4,
        ) >= 0;
    }
    // the system's 1px window border (accent colored, grey when inactive) would outline the
    // see-through window; Windows 11 lets us switch it off
    let border: u32 = if b == B::Opaque {
        0xFFFF_FFFF // DWMWA_COLOR_DEFAULT
    } else {
        0xFFFF_FFFE // DWMWA_COLOR_NONE
    };
    unsafe {
        for attr in [DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR] {
            DwmSetWindowAttribute(hwnd, attr, &border as *const u32 as *const c_void, 4);
        }
    }
    // keep DWM drawing the frame itself: with its non-client rendering off the window gets the
    // classic "best performance" border instead
    let policy: i32 = if frameless && !shadow && b == B::Opaque {
        1 // DWMNCRP_DISABLED: no frame, no shadow
    } else {
        2 // DWMNCRP_ENABLED
    };
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &policy as *const i32 as *const c_void,
            4,
        );
    }
    if b != B::Opaque {
        clear_window(hwnd);
    }
    unsafe {
        // make DWM recompute the frame now (what a resize does)
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    ok
}

// ---------- subclassing ----------

pub type WndProc = unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize;

/// Put `proc` in front of the window's procedure; returns the previous one (to be passed to
/// `call_proc`). Runs outside the window crate's message callback, so work done there may
/// freely send messages to the window.
pub fn subclass(hwnd: *mut c_void, proc: WndProc) -> isize {
    const GWLP_WNDPROC: i32 = -4;
    unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc as usize as isize) }
}

pub fn call_proc(prev: isize, hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { CallWindowProcW(prev, hwnd, msg, wparam, lparam) }
}

/// Private message: "run the queued window commands".
pub const WM_DRAIN: u32 = 0x8001;

/// Private message: "run what `RemoteCmd`s were queued for this window" (any thread).
pub const WM_REMOTE: u32 = 0x8006;

pub fn post_remote(hwnd: usize) {
    unsafe {
        PostMessageW(hwnd as *mut c_void, WM_REMOTE, 0, 0);
    }
}

/// Private message: "messages from other threads are waiting" (see `gui_core::proxy`).
pub const WM_PROXY: u32 = 0x8004;

/// Wake the UI thread; safe from any thread (the window handle travels as an integer).
pub fn post_proxy(hwnd: usize) {
    unsafe {
        PostMessageW(hwnd as *mut c_void, WM_PROXY, 0, 0);
    }
}

/// Private message: "a web view reported something" (see `web.rs`).
pub const WM_WEB: u32 = 0x8002;

pub fn post_web(hwnd: *mut c_void) {
    unsafe {
        PostMessageW(hwnd, WM_WEB, 0, 0);
    }
}

pub fn post_drain(hwnd: *mut c_void) {
    unsafe {
        PostMessageW(hwnd, WM_DRAIN, 0, 0);
    }
}

/// `(big, small)` icon sizes in device pixels at this window's DPI.
pub fn icon_sizes(hwnd: *mut c_void) -> (u32, u32) {
    const SM_CXICON: i32 = 11;
    const SM_CXSMICON: i32 = 49;
    unsafe {
        let dpi = match GetDpiForWindow(hwnd) {
            0 => 96,
            d => d,
        };
        (
            GetSystemMetricsForDpi(SM_CXICON, dpi).max(16) as u32,
            GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(16) as u32,
        )
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyIcon(icon: *mut c_void) -> i32;
}

/// Give the window an icon: `kind` 0 = small (title bar), 1 = big (taskbar, Alt+Tab).
pub fn set_window_icon(hwnd: *mut c_void, kind: usize, icon: *mut c_void) {
    const WM_SETICON: u32 = 0x0080;
    unsafe {
        SendMessageW(hwnd, WM_SETICON, kind, icon as isize);
    }
}

pub fn destroy_icon(icon: *mut c_void) {
    unsafe {
        DestroyIcon(icon);
    }
}

// Win32 priority class constants (WinBase.h)
const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
const NORMAL_PRIORITY_CLASS: u32 = 0x0000_0020;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn SetPriorityClass(hProcess: *mut c_void, dwPriorityClass: u32) -> i32;
}

pub fn configure_lean_webview2_env() {
    unsafe {
        // Child msedgewebview2.exe processes inherit this priority class
        SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);

        // Must be set BEFORE WebViewHost::builder initializes WebView2
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--enable-features=IntensiveWakeUpThrottling \
             --disable-breakpad \
             --disable-component-update \
             --disable-domain-reliability \
             --disable-features=msWebOOUI,msPdfOOUI,CalculateNativeWinOcclusion \
             --js-flags=--max-old-space-size=128",
        );
    }
}

/// Optional helper to toggle process priority when your window minimizes/restores
pub fn set_webview_background_priority(is_minimized: bool) {
    let class = if is_minimized {
        IDLE_PRIORITY_CLASS
    } else {
        BELOW_NORMAL_PRIORITY_CLASS
    };
    unsafe {
        SetPriorityClass(GetCurrentProcess(), class);
    }
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn DragAcceptFiles(hwnd: *mut c_void, accept: i32);
    fn DragQueryFileW(hdrop: usize, file: u32, buf: *mut u16, cch: u32) -> u32;
    fn DragQueryPoint(hdrop: usize, pt: *mut DropPoint) -> i32;
    fn DragFinish(hdrop: usize);
}

#[repr(C)]
struct DropPoint {
    x: i32,
    y: i32,
}

pub fn enable_file_drop(hwnd: *mut c_void) {
    unsafe { DragAcceptFiles(hwnd, 1) };
}

pub fn read_dropped_files(hdrop: usize) -> (Vec<std::path::PathBuf>, gui_core::Point) {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    let mut pt = DropPoint { x: 0, y: 0 };
    unsafe {
        DragQueryPoint(hdrop, &mut pt);
    }
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0) };
    let mut paths = Vec::with_capacity(count as usize);
    for i in 0..count {
        let len = unsafe { DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0) };
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let written = unsafe { DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32) };
        if written > 0 {
            let os = OsString::from_wide(&buf[..written as usize]);
            paths.push(std::path::PathBuf::from(os));
        }
    }
    unsafe {
        DragFinish(hdrop);
    }
    (
        paths,
        gui_core::Point {
            x: pt.x as f32,
            y: pt.y as f32,
        },
    )
}
