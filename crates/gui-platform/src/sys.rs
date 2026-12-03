//! The Win32 items we need, declared by hand so there is no `windows` crate dependency
//! yet. Swap for windows-rs whenever it's convenient.

use std::ffi::c_void;

use gui_core::{Key, Modifiers, MouseButton};

pub const WM_SIZE: u32 = 0x0005;
pub const WM_ENTERSIZEMOVE: u32 = 0x0231;
pub const WM_EXITSIZEMOVE: u32 = 0x0232;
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

/// `WM_NCCALCSIZE` with wParam TRUE: make the client area the whole window, i.e. no system
/// caption and borders. A maximized window is positioned by Windows `frame` px outside the
/// screen on every side, so it is pulled back in; otherwise its edges would be cut off.
pub fn nccalcsize_frameless(hwnd: *mut c_void, lparam: isize) {
    unsafe {
        if IsZoomed(hwnd) == 0 {
            return;
        }
        let dpi = GetDpiForWindow(hwnd);
        let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        let fx = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + pad;
        let fy = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + pad;
        let p = &mut *(lparam as *mut NcCalcSizeParams);
        p.rgrc[0].left += fx;
        p.rgrc[0].right -= fx;
        p.rgrc[0].top += fy;
        p.rgrc[0].bottom -= fy;
    }
}

/// Switch an existing window to the custom frame: keep the native window styles (so snapping,
/// the shadow and the animations keep working), give the shadow a 1px frame to hang on, size
/// the window to exactly `w` x `h` device px (client == window now) and re-run NCCALCSIZE.
pub fn apply_frameless(hwnd: *mut c_void, w: i32, h: i32) {
    unsafe {
        let m = Margins {
            left: 0,
            right: 0,
            top: 1,
            bottom: 0,
        };
        DwmExtendFrameIntoClientArea(hwnd, &m);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            w,
            h,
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
    let id = match icon {
        C::Arrow => 32512,
        C::Text => 32513,
        C::Pointer => 32649,
        C::ResizeH => 32644,
        C::ResizeV => 32645,
        C::NotAllowed => 32648,
    };
    unsafe {
        SetCursor(LoadCursorW(std::ptr::null_mut(), id));
    }
}
