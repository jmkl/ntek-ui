//! Notification-area icon through `Shell_NotifyIconW`, with a native popup menu.
//! Declared by hand like the rest of `sys`.

use std::ffi::c_void;

use gui_core::{TrayIcon, TrayItem, TraySpec};

/// Private message the shell sends for tray activity (low word of lParam = mouse message).
pub const WM_TRAY: u32 = 0x8003;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_NCDESTROY: u32 = 0x0082;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONUP: u32 = 0x0208;

const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x1;
const NIF_ICON: u32 = 0x2;
const NIF_TIP: u32 = 0x4;
const NIF_INFO: u32 = 0x10;
const NIIF_INFO: u32 = 1;
const ICON_ID: u32 = 1;

#[repr(C)]
struct NotifyIconData {
    cb_size: u32,
    hwnd: *mut c_void,
    id: u32,
    flags: u32,
    callback: u32,
    icon: *mut c_void,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u8; 16],
    balloon_icon: *mut c_void,
}

#[repr(C)]
struct IconInfo {
    is_icon: i32,
    x: u32,
    y: u32,
    mask: *mut c_void,
    color: *mut c_void,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(msg: u32, data: *const NotifyIconData) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateBitmap(w: i32, h: i32, planes: u32, bpp: u32, bits: *const c_void) -> *mut c_void;
    fn DeleteObject(obj: *mut c_void) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateIconIndirect(info: *const IconInfo) -> *mut c_void;
    fn DestroyIcon(icon: *mut c_void) -> i32;
    fn CreatePopupMenu() -> *mut c_void;
    fn DestroyMenu(menu: *mut c_void) -> i32;
    fn AppendMenuW(menu: *mut c_void, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: *mut c_void,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: *mut c_void,
        rect: *const c_void,
    ) -> i32;
    fn GetCursorPos(p: *mut Point) -> i32;
    fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
    fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    fn IsIconic(hwnd: *mut c_void) -> i32;
}

/// What the window keeps of its tray icon.
#[derive(Default)]
pub struct TrayState {
    added: bool,
    icon: usize, // HICON
    pub menu: Vec<TrayItem>,
    last: Option<TraySpec>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn fill<const N: usize>(dst: &mut [u16; N], s: &str) {
    for (d, c) in dst.iter_mut().zip(s.encode_utf16().take(N - 1)) {
        *d = c;
    }
}

/// The `TaskbarCreated` broadcast: Explorer restarted, icons must be added again.
pub fn taskbar_created_message() -> u32 {
    unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) }
}

/// Straight RGBA -> HICON, scaled to `px` x `px` (nearest, the sources are small).
fn make_icon(icon: &TrayIcon, px: u32) -> *mut c_void {
    let px = px.max(8);
    let rgba: Vec<u8> = match icon {
        TrayIcon::Svg { svg, color } => match gui_core::Icon::from_svg(svg) {
            Ok(i) => {
                let img = i.raster(px, px, 0.0);
                let mut out = img.rgba.as_ref().clone();
                for p in out.chunks_exact_mut(4) {
                    let a = p[3] as f32 / 255.0 * color.a;
                    p[0] = (color.r * 255.0).round() as u8;
                    p[1] = (color.g * 255.0).round() as u8;
                    p[2] = (color.b * 255.0).round() as u8;
                    p[3] = (a * 255.0).round() as u8;
                }
                out
            }
            Err(_) => vec![0; (px * px * 4) as usize],
        },
        TrayIcon::Image(img) => {
            let (sw, sh) = (img.width.max(1), img.height.max(1));
            let mut out = vec![0u8; (px * px * 4) as usize];
            for y in 0..px {
                for x in 0..px {
                    let (sx, sy) = (x * sw / px, y * sh / px);
                    let s = ((sy * sw + sx) * 4) as usize;
                    let d = ((y * px + x) * 4) as usize;
                    if let Some(p) = img.rgba.get(s..s + 4) {
                        out[d..d + 4].copy_from_slice(p);
                    }
                }
            }
            out
        }
    };
    // BGRA for the color bitmap; the 1-bpp mask is unused with an alpha bitmap (all zero)
    let mut bgra = rgba;
    for p in bgra.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    let mask = vec![0u8; ((px as usize).div_ceil(16) * 2) * px as usize];
    unsafe {
        let color = CreateBitmap(px as i32, px as i32, 1, 32, bgra.as_ptr().cast());
        let mask = CreateBitmap(px as i32, px as i32, 1, 1, mask.as_ptr().cast());
        let info = IconInfo {
            is_icon: 1,
            x: 0,
            y: 0,
            mask,
            color,
        };
        let h = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        h
    }
}

fn data(hwnd: *mut c_void, flags: u32) -> NotifyIconData {
    NotifyIconData {
        cb_size: std::mem::size_of::<NotifyIconData>() as u32,
        hwnd,
        id: ICON_ID,
        flags,
        callback: WM_TRAY,
        icon: std::ptr::null_mut(),
        tip: [0; 128],
        state: 0,
        state_mask: 0,
        info: [0; 256],
        version: 0,
        info_title: [0; 64],
        info_flags: 0,
        guid: [0; 16],
        balloon_icon: std::ptr::null_mut(),
    }
}

impl TrayState {
    /// Show / update (`Some`) or remove (`None`) the icon. `px`: icon size in device pixels.
    pub fn set(&mut self, hwnd: *mut c_void, spec: Option<TraySpec>, px: u32) {
        let Some(spec) = spec else {
            self.remove(hwnd);
            self.last = None;
            self.menu.clear();
            return;
        };
        let new_icon = make_icon(&spec.icon, px);
        let mut d = data(hwnd, NIF_MESSAGE | NIF_ICON | NIF_TIP);
        d.icon = new_icon;
        fill(&mut d.tip, &spec.tooltip);
        unsafe {
            let mut ok = Shell_NotifyIconW(if self.added { NIM_MODIFY } else { NIM_ADD }, &d);
            if self.added && ok == 0 {
                // the shell lost it (Explorer restarted): add it again
                ok = Shell_NotifyIconW(NIM_ADD, &d);
            }
            if ok == 0 || new_icon.is_null() {
                eprintln!(
                    "tray: Shell_NotifyIconW failed (ok={ok}, icon={})",
                    if new_icon.is_null() { "none" } else { "made" }
                );
            }
            if self.icon != 0 {
                DestroyIcon(self.icon as *mut c_void);
            }
        }
        self.icon = new_icon as usize;
        self.added = true;
        self.menu = spec.menu.clone();
        self.last = Some(spec);
    }

    /// Explorer came back: put the icon up again.
    pub fn readd(&mut self, hwnd: *mut c_void, px: u32) {
        if let Some(spec) = self.last.clone() {
            self.added = false;
            self.set(hwnd, Some(spec), px);
        }
    }

    pub fn notify(&self, hwnd: *mut c_void, title: &str, text: &str) {
        if !self.added {
            return;
        }
        let mut d = data(hwnd, NIF_INFO);
        fill(&mut d.info_title, title);
        fill(&mut d.info, text);
        d.info_flags = NIIF_INFO;
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    pub fn remove(&mut self, hwnd: *mut c_void) {
        if self.added {
            let d = data(hwnd, 0);
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &d);
            }
            self.added = false;
        }
        if self.icon != 0 {
            unsafe {
                DestroyIcon(self.icon as *mut c_void);
            }
            self.icon = 0;
        }
    }
}

/// The native popup at the cursor. A pick arrives as `WM_COMMAND` with the item id.
pub fn show_menu(hwnd: *mut c_void, items: &[TrayItem]) {
    const MF_STRING: u32 = 0;
    const MF_GRAYED: u32 = 1;
    const MF_CHECKED: u32 = 8;
    const MF_SEPARATOR: u32 = 0x800;
    const TPM_RIGHTBUTTON: u32 = 2;
    const TPM_BOTTOMALIGN: u32 = 0x20;
    const TPM_RIGHTALIGN: u32 = 8;
    unsafe {
        let menu = CreatePopupMenu();
        for it in items {
            if it.separator {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            } else {
                let mut f = MF_STRING;
                if it.checked {
                    f |= MF_CHECKED;
                }
                if it.disabled {
                    f |= MF_GRAYED;
                }
                AppendMenuW(menu, f, it.id as usize, wide(&it.label).as_ptr());
            }
        }
        let mut p = Point { x: 0, y: 0 };
        GetCursorPos(&mut p);
        // required, or the menu never closes when the user clicks elsewhere
        SetForegroundWindow(hwnd);
        TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN,
            p.x,
            p.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, 0 /* WM_NULL */, 0, 0);
        DestroyMenu(menu);
    }
}

/// Hide, or show restored and in front.
pub fn set_visible(hwnd: *mut c_void, on: bool) {
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    unsafe {
        if !on {
            ShowWindow(hwnd, SW_HIDE);
        } else {
            ShowWindow(
                hwnd,
                if IsIconic(hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            SetForegroundWindow(hwnd);
        }
    }
}

pub fn is_visible(hwnd: *mut c_void) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 }
}
