//! Text measuring + rasterizing through GDI (hand-declared FFI, no extra dependencies).
//! "Segoe UI" through GDI, 2x2 supersampled: glyphs are drawn at twice the size and box-filtered
//! down, which gives smooth grayscale edges whatever the system's ClearType settings and
//! half-pixel glyph advances. Metrics come from the same 2x font, so layout and pixels agree.
//! Swap for DirectWrite later without touching callers: the contract is `measure` (px size)
//! and `rasterize` (R8 coverage bitmap of that size).

#![warn(missing_docs)]

use std::collections::HashMap;
use std::ffi::c_void;

use gui_core::{FontId, TextMeasure, font};

type Handle = *mut c_void;

#[repr(C)]
struct Size {
    cx: i32,
    cy: i32,
}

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

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: Handle) -> Handle;
    fn DeleteDC(hdc: Handle) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        char_set: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> Handle;
    fn SelectObject(hdc: Handle, obj: Handle) -> Handle;
    fn DeleteObject(obj: Handle) -> i32;
    fn GetTextExtentPoint32W(hdc: Handle, s: *const u16, count: i32, size: *mut Size) -> i32;
    fn CreateDIBSection(
        hdc: Handle,
        bmi: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: Handle,
        offset: u32,
    ) -> Handle;
    fn SetTextColor(hdc: Handle, color: u32) -> u32;
    fn SetBkMode(hdc: Handle, mode: i32) -> i32;
    fn TextOutW(hdc: Handle, x: i32, y: i32, s: *const u16, count: i32) -> i32;
    fn GdiFlush() -> i32;
    fn AddFontMemResourceEx(
        data: *const c_void,
        len: u32,
        reserved: *mut c_void,
        count: *mut u32,
    ) -> Handle;
}

const DEFAULT_CHARSET: u32 = 1;
const ANTIALIASED_QUALITY: u32 = 4;
const TRANSPARENT: i32 = 1;
/// Supersampling factor per axis.
const SS: u32 = 2;

/// Coverage bitmap, one byte per pixel (0 = empty, 255 = full).
pub struct Bitmap {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Coverage values, row by row (`width * height` bytes).
    pub alpha: Vec<u8>,
}

/// Text measuring and rasterizing on top of GDI: fonts, sizes quantized to whole pixels, and measure caches.
pub struct TextSystem {
    dc: Handle,
    fonts: HashMap<(u32, FontId), Handle>,
    /// the face `measure` / `layout` use (`set_font`)
    cur: FontId,
    /// `font::epoch()` the caches below were built for
    epoch: u32,
    /// font files registered with GDI; they must stay alive as long as the process uses them
    loaded: Vec<Vec<u8>>,
    scale: f32,
    /// px -> text -> size; relayout measures the same words over and over
    measured: HashMap<(u32, FontId), HashMap<String, (f32, f32)>>,
    measured_len: usize,
    /// (px, font) -> vertical nudge that centers capital letters in the line box
    cap_shifts: HashMap<(u32, FontId), f32>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Sizes are quantized to whole pixels so measure and rasterize always agree.
pub fn quantize(size: f32) -> u32 {
    size.round().max(1.0) as u32
}

impl TextSystem {
    /// A text system using the default font at scale 1.
    pub fn new() -> Self {
        let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        assert!(!dc.is_null(), "CreateCompatibleDC failed");
        Self {
            dc,
            fonts: HashMap::new(),
            cur: FontId::DEFAULT,
            epoch: u32::MAX,
            loaded: Vec::new(),
            scale: 1.0,
            measured: HashMap::new(),
            measured_len: 0,
            cap_shifts: HashMap::new(),
        }
    }

    /// Device pixels per logical pixel. `measure` then takes/returns logical px.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale.max(0.1);
    }

    /// Register fonts loaded since last time and drop what was cached before them (a family
    /// measured before its file arrived was measured in a substitute).
    fn sync_fonts(&mut self) {
        let e = font::epoch();
        if e == self.epoch {
            return;
        }
        self.epoch = e;
        for bytes in font::take_pending() {
            let mut n = 0u32;
            unsafe {
                AddFontMemResourceEx(
                    bytes.as_ptr() as *const c_void,
                    bytes.len() as u32,
                    std::ptr::null_mut(),
                    &mut n,
                );
            }
            self.loaded.push(bytes);
        }
        for (_, f) in self.fonts.drain() {
            unsafe {
                DeleteObject(f);
            }
        }
        self.measured.clear();
        self.measured_len = 0;
        self.cap_shifts.clear();
    }

    /// Select the current font for `px` logical-pixel text: really `px * SS` device pixels.
    fn select(&mut self, px: u32) {
        self.sync_fonts();
        let px = px * SS;
        let dc = self.dc;
        let id = self.cur;
        let font = *self.fonts.entry((px, id)).or_insert_with(|| {
            let k = font::key(id);
            let face: Vec<u16> = font::family_of(k)
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            unsafe {
                CreateFontW(
                    -(px as i32),
                    0,
                    0,
                    0,
                    k.weight as i32,
                    k.italic as u32,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    0,
                    0,
                    ANTIALIASED_QUALITY,
                    0,
                    face.as_ptr(),
                )
            }
        });
        unsafe {
            SelectObject(dc, font);
        }
    }

    /// (width, height) in pixels, on a half-pixel grid.
    pub fn measure_px(&mut self, text: &str, px: u32) -> (f32, f32) {
        let mk = (px, self.cur);
        if let Some(&r) = self.measured.get(&mk).and_then(|m| m.get(text)) {
            return r;
        }
        let r = self.measure_px_uncached(text, px);
        if self.measured_len >= 16_384 {
            self.measured.clear(); // bounded; refills with whatever is on screen
            self.measured_len = 0;
        }
        self.measured
            .entry(mk)
            .or_default()
            .insert(text.to_string(), r);
        self.measured_len += 1;
        r
    }

    fn measure_px_uncached(&mut self, text: &str, px: u32) -> (f32, f32) {
        self.select(px);
        let w = wide(if text.is_empty() { " " } else { text });
        let mut size = Size { cx: 0, cy: 0 };
        unsafe {
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32, &mut size);
        }
        let cx = if text.is_empty() { 0 } else { size.cx.max(0) };
        (cx as f32 / SS as f32, size.cy.max(1) as f32 / SS as f32)
    }

    /// How far (px, whole pixels) text drawn at the top of its line box must move down so
    /// capital letters sit at the box's vertical centre. GDI's line box carries more room
    /// below the baseline than above the caps, so un-nudged text looks a touch high inside
    /// buttons and fields. Measured from the real glyphs of an "H".
    pub fn cap_shift(&mut self, px: u32, font: FontId) -> f32 {
        self.sync_fonts();
        if let Some(&v) = self.cap_shifts.get(&(px, font)) {
            return v;
        }
        let v = match self.rasterize("H", px, font) {
            Some(b) if b.width > 0 && b.height > 0 => {
                let w = b.width as usize;
                let inked = |row: usize| b.alpha[row * w..(row + 1) * w].iter().any(|&a| a > 96);
                let rows = b.height as usize;
                match (
                    (0..rows).find(|&r| inked(r)),
                    (0..rows).rev().find(|&r| inked(r)),
                ) {
                    (Some(top), Some(bot)) => {
                        let ink_mid = (top + bot + 1) as f32 / 2.0;
                        (rows as f32 / 2.0 - ink_mid).round().clamp(-4.0, 4.0)
                    }
                    _ => 0.0,
                }
            }
            _ => 0.0,
        };
        self.cap_shifts.insert((px, font), v);
        v
    }

    /// Draw `text` in `font` into an R8 coverage bitmap. None for empty text.
    pub fn rasterize(&mut self, text: &str, px: u32, font: FontId) -> Option<Bitmap> {
        let prev = std::mem::replace(&mut self.cur, font);
        let r = self.rasterize_current(text, px);
        self.cur = prev;
        r
    }

    fn rasterize_current(&mut self, text: &str, px: u32) -> Option<Bitmap> {
        if text.is_empty() {
            return None;
        }
        self.select(px);
        let w16 = wide(text);
        let mut size = Size { cx: 0, cy: 0 };
        unsafe {
            GetTextExtentPoint32W(self.dc, w16.as_ptr(), w16.len() as i32, &mut size);
        }
        // hi-res canvas, a multiple of SS; +SS columns so overhang isn't clipped
        let round_up = |v: u32| v.div_ceil(SS) * SS;
        let hw = round_up(size.cx.max(1) as u32 + SS);
        let hh = round_up(size.cy.max(1) as u32);

        let bmi = BitmapInfo {
            header: BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: hw as i32,
                height: -(hh as i32), // top-down
                planes: 1,
                bit_count: 32,
                compression: 0, // BI_RGB
                size_image: 0,
                x_ppm: 0,
                y_ppm: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0],
        };

        unsafe {
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(self.dc, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                return None;
            }
            let old = SelectObject(self.dc, bmp);
            SetBkMode(self.dc, TRANSPARENT);
            SetTextColor(self.dc, 0x00FF_FFFF); // white on zeroed (black) bitmap
            TextOutW(self.dc, 0, 0, w16.as_ptr(), w16.len() as i32);
            GdiFlush();

            let src = std::slice::from_raw_parts(bits as *const u8, (hw * hh) as usize * 4);
            // BGRA; white text on black -> any color channel is the coverage (use green)
            let coverage = |x: u32, y: u32| src[((y * hw + x) * 4 + 1) as usize] as u32;
            let (width, height) = (hw / SS, hh / SS);
            let mut alpha = Vec::with_capacity((width * height) as usize);
            for y in 0..height {
                for x in 0..width {
                    let mut sum = 0;
                    for dy in 0..SS {
                        for dx in 0..SS {
                            sum += coverage(x * SS + dx, y * SS + dy);
                        }
                    }
                    alpha.push((sum / (SS * SS)) as u8);
                }
            }

            SelectObject(self.dc, old);
            DeleteObject(bmp);
            Some(Bitmap {
                width,
                height,
                alpha,
            })
        }
    }
}

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl TextMeasure for TextSystem {
    fn set_font(&mut self, font: FontId) {
        self.cur = font;
    }

    fn measure(&mut self, text: &str, size: f32) -> (f32, f32) {
        let (w, h) = self.measure_px(text, quantize(size * self.scale));
        (w / self.scale, h / self.scale)
    }
}

impl Drop for TextSystem {
    fn drop(&mut self) {
        unsafe {
            for (_, f) in self.fonts.drain() {
                DeleteObject(f);
            }
            DeleteDC(self.dc);
        }
    }
}
