//! Desktop capture for glass over the desktop: a snapshot of the whole screen, grabbed with GDI.
//!
//! The window is left out of the capture with `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`, so the glass
//! never sees itself (it is also left out of screenshots and recordings meanwhile). Windows 10 2004 or newer.
//! The snapshot is taken when the window is activated (and, if asked, every so often); moving or resizing the window
//! afterwards only moves the crop of it that the glass reads, so nothing is captured per frame.

use std::ffi::c_void;

pub const TIMER_ID: usize = 0x6C61;
/// one-shot "paint again in a while" timer (toasts timing out)
pub const WAKE_ID: usize = 0x7761;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_ACTIVATE: u32 = 0x0006;
/// the first snapshot after the glass is turned on
const FIRST_MS: u32 = 100;
const WDA_NONE: u32 = 0;
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
const SRCCOPY: u32 = 0x00CC_0020;
const CAPTUREBLT: u32 = 0x4000_0000;

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_ppm: i32,
    y_ppm: i32,
    clr_used: u32,
    clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn CreateDIBSection(
        hdc: *mut c_void,
        bmi: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    fn SelectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
    fn DeleteObject(obj: *mut c_void) -> i32;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn BitBlt(
        dst: *mut c_void,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: *mut c_void,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    fn SetWindowDisplayAffinity(hwnd: *mut c_void, affinity: u32) -> i32;
    fn SetTimer(hwnd: *mut c_void, id: usize, ms: u32, f: *mut c_void) -> usize;
    fn KillTimer(hwnd: *mut c_void, id: usize) -> i32;
    fn ClientToScreen(hwnd: *mut c_void, p: *mut Point) -> i32;
    fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    fn IsIconic(hwnd: *mut c_void) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
}

#[cfg(feature = "wgc")]
#[link(name = "user32")]
unsafe extern "system" {
    fn EnumDisplayMonitors(
        hdc: *mut c_void,
        clip: *const c_void,
        f: unsafe extern "system" fn(*mut c_void, *mut c_void, *const Rect, isize) -> i32,
        data: isize,
    ) -> i32;
}

#[cfg(feature = "wgc")]
#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// A monitor in virtual-screen pixels.
#[cfg(feature = "wgc")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// the system handle (`HMONITOR`)
    pub handle: *mut c_void,
    /// left edge
    pub x: i32,
    /// top edge
    pub y: i32,
    /// width in pixels
    pub w: u32,
    /// height in pixels
    pub h: u32,
}

/// Every monitor that is part of the desktop.
#[cfg(feature = "wgc")]
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(
        m: *mut c_void,
        _: *mut c_void,
        r: *const Rect,
        data: isize,
    ) -> i32 {
        let out = unsafe { &mut *(data as *mut Vec<Monitor>) };
        let r = unsafe { &*r };
        out.push(Monitor {
            handle: m,
            x: r.left,
            y: r.top,
            w: (r.right - r.left).max(0) as u32,
            h: (r.bottom - r.top).max(0) as u32,
        });
        1
    }
    let mut out: Vec<Monitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            each,
            &mut out as *mut Vec<Monitor> as isize,
        );
    }
    out
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: *mut c_void, attr: u32, value: *const c_void, size: u32) -> i32;
}

/// Hide the window from screen capture (or show it again). False when the system refuses (too old).
pub fn exclude_from_capture(hwnd: *mut c_void, on: bool) -> bool {
    unsafe {
        SetWindowDisplayAffinity(hwnd, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) != 0
    }
}

pub fn start_timer(hwnd: *mut c_void, ms: u32) {
    unsafe {
        SetTimer(hwnd, TIMER_ID, ms.max(1), std::ptr::null_mut());
    }
}

/// Fire `WM_TIMER` with `WAKE_ID` once, `ms` from now (a new call replaces a pending one).
pub fn start_wake(hwnd: *mut c_void, ms: u32) {
    unsafe {
        SetTimer(hwnd, WAKE_ID, ms.max(1), std::ptr::null_mut());
    }
}

pub fn stop_wake(hwnd: *mut c_void) {
    unsafe {
        KillTimer(hwnd, WAKE_ID);
    }
}

/// A short timer for the first snapshot.
pub fn start_first_timer(hwnd: *mut c_void) {
    start_timer(hwnd, FIRST_MS);
}

/// The whole desktop (all monitors): left, top, width, height in pixels.
pub fn virtual_screen() -> (i32, i32, u32, u32) {
    unsafe {
        (
            GetSystemMetrics(76),
            GetSystemMetrics(77),
            GetSystemMetrics(78).max(1) as u32,
            GetSystemMetrics(79).max(1) as u32,
        )
    }
}

/// Ask for Windows 11's rounded corners (a frameless window may not have them by itself).
pub fn round_corners(hwnd: *mut c_void) {
    // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2; older systems just refuse
    let pref: i32 = 2;
    unsafe {
        DwmSetWindowAttribute(hwnd, 33, &pref as *const i32 as *const c_void, 4);
    }
}

pub fn stop_timer(hwnd: *mut c_void) {
    unsafe {
        KillTimer(hwnd, TIMER_ID);
    }
}

/// The window is on screen and could show glass.
pub fn showing(hwnd: *mut c_void) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

/// Top-left of the client area in screen pixels.
pub fn client_origin(hwnd: *mut c_void) -> (i32, i32) {
    let mut p = Point::default();
    unsafe {
        ClientToScreen(hwnd, &mut p);
    }
    (p.x, p.y)
}

/// A top-down BGRA bitmap of a given size that screen regions are copied into.
pub struct Grab {
    dc: *mut c_void,
    bmp: *mut c_void,
    old: *mut c_void,
    bits: *mut c_void,
    w: u32,
    h: u32,
}

impl Grab {
    pub fn new(w: u32, h: u32) -> Option<Grab> {
        if w == 0 || h == 0 {
            return None;
        }
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let bmi = BitmapInfo {
                header: BitmapInfoHeader {
                    size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    width: w as i32,
                    height: -(h as i32),
                    planes: 1,
                    bit_count: 32,
                    compression: 0,
                    size_image: 0,
                    x_ppm: 0,
                    y_ppm: 0,
                    clr_used: 0,
                    clr_important: 0,
                },
                colors: [0],
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            Some(Grab {
                dc,
                bmp,
                old,
                bits,
                w,
                h,
            })
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }

    /// Copy the screen rectangle at (`x`, `y`) of this bitmap's size into it.
    pub fn capture(&mut self, x: i32, y: i32) -> bool {
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                return false;
            }
            let ok = BitBlt(
                self.dc,
                0,
                0,
                self.w as i32,
                self.h as i32,
                screen,
                x,
                y,
                SRCCOPY | CAPTUREBLT,
            ) != 0;
            ReleaseDC(std::ptr::null_mut(), screen);
            ok
        }
    }

    /// BGRA pixels (alpha is 0), row after row, top first.
    pub fn bytes(&self) -> &[u8] {
        unsafe {
            std::slice::from_raw_parts(
                self.bits as *const u8,
                self.w as usize * self.h as usize * 4,
            )
        }
    }
}

impl Drop for Grab {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

/// How the desktop picture behind the glass is captured.
#[cfg(feature = "wgc")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureMode {
    /// GDI `BitBlt` of the whole screen (works everywhere; the default).
    Gdi,
    /// Windows.Graphics.Capture (needs the `wgc` feature; falls back to GDI if it can't start).
    Wgc,
}

/// WGC unless `GUI_CAPTURE=gdi`.
#[cfg(feature = "wgc")]
pub fn capture_mode() -> CaptureMode {
    let gdi = std::env::var("GUI_CAPTURE").is_ok_and(|v| v.eq_ignore_ascii_case("gdi"));
    if gdi {
        CaptureMode::Gdi
    } else {
        CaptureMode::Wgc
    }
}

/// The desktop bitmap the glass reads, from either capture method.
pub enum Source {
    /// GDI
    Gdi(Grab),
    /// Windows.Graphics.Capture
    #[cfg(feature = "wgc")]
    Wgc(Box<crate::wgc::WgcGrab>),
}

impl Source {
    /// A source for the virtual screen at (`vx`, `vy`) of `w` x `h` pixels, by the chosen mode.
    pub fn new(w: u32, h: u32, vx: i32, vy: i32) -> Option<Source> {
        #[cfg(feature = "wgc")]
        if capture_mode() == CaptureMode::Wgc {
            match crate::wgc::WgcGrab::new(&monitors(), (vx, vy), (w, h)) {
                Ok(g) => return Some(Source::Wgc(Box::new(g))),
                Err(e) => eprintln!("gui: Windows.Graphics.Capture failed ({e:?}); using GDI"),
            }
        }
        let _ = (vx, vy);
        Grab::new(w, h).map(Source::Gdi)
    }

    /// Size of the bitmap.
    pub fn size(&self) -> (u32, u32) {
        match self {
            Source::Gdi(g) => g.size(),
            #[cfg(feature = "wgc")]
            Source::Wgc(g) => g.size(),
        }
    }

    /// Bring the bitmap up to date (`x`, `y`: top left of the virtual screen).
    pub fn capture(&mut self, x: i32, y: i32) -> bool {
        match self {
            Source::Gdi(g) => g.capture(x, y),
            #[cfg(feature = "wgc")]
            Source::Wgc(g) => g.capture(),
        }
    }

    /// Whether the bitmap may have changed since this was last asked. GDI can't tell (always
    /// true: the caller compares); WGC knows from the frames it received.
    pub fn fresh(&mut self) -> bool {
        match self {
            Source::Gdi(_) => true,
            #[cfg(feature = "wgc")]
            Source::Wgc(g) => g.fresh(),
        }
    }

    /// BGRA pixels, top row first.
    pub fn bytes(&self) -> &[u8] {
        match self {
            Source::Gdi(g) => g.bytes(),
            #[cfg(feature = "wgc")]
            Source::Wgc(g) => g.bytes(),
        }
    }

    /// Which method this is, for the log.
    pub fn name(&self) -> &'static str {
        match self {
            Source::Gdi(_) => "gdi",
            #[cfg(feature = "wgc")]
            Source::Wgc(_) => "wgc",
        }
    }
}
