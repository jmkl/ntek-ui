//! The one-shot "paint again in a while" timer (toasts timing out, animations that wait).

use std::ffi::c_void;

/// `WM_TIMER` id of the redraw timer.
pub const WAKE_ID: usize = 0x7761;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_ACTIVATE: u32 = 0x0006;

#[link(name = "user32")]
unsafe extern "system" {
    fn SetTimer(hwnd: *mut c_void, id: usize, ms: u32, f: *mut c_void) -> usize;
    fn KillTimer(hwnd: *mut c_void, id: usize) -> i32;
}

/// Fire `WM_TIMER` with `WAKE_ID` once, `ms` from now (a new call replaces a pending one).
pub fn start_wake(hwnd: *mut c_void, ms: u32) {
    unsafe {
        SetTimer(hwnd, WAKE_ID, ms.max(1), std::ptr::null_mut());
    }
}

/// Cancel a pending wake.
pub fn stop_wake(hwnd: *mut c_void) {
    unsafe {
        KillTimer(hwnd, WAKE_ID);
    }
}
