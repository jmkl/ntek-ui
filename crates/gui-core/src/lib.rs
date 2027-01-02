//! Shared primitives: geometry, color, input events and the draw list.
//! No dependencies, no platform code.

#![warn(missing_docs)]

pub mod font;
pub mod png;
mod screenshot;
pub use font::{FamilyId, FontId, FontKey, LoadedFont};
pub use screenshot::{request_screenshot, take_screenshot};
mod svg;
pub use a11y::{
    Accessibility, accessibility, on_accessibility_change, reduce_motion, set_accessibility,
};
pub use svg::{Icon, icon_named, icon_svg, register_icon};
mod a11y;
pub mod fx;
pub mod proxy;
pub use proxy::{Proxy, proxy, proxy_to};
mod tray;
mod web;
mod window;
pub use tray::{
    Tray, TrayControl, TrayEvent, TrayIcon, TrayItem, TraySpec, WindowIcon, set_tray_control, tray,
};
pub use web::{
    BRIDGE_JS, WebCmd, WebControl, WebController, WebEvent, WebGuard, WebOptions, WebState,
    decode_incoming, init_script_source, init_scripts, json_string, origin_of, set_web_control,
    web,
};
pub use window::{
    Backdrop, NamedWindow, RemoteCmd, Window, WindowControl, debug_boxes, main_window,
    register_window, set_translucent, set_window_control, translucent, unregister_window, window,
    window_named,
};

/// A point in 2D space; logical px from the UI, device px as events leave a backend.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Horizontal coordinate, increasing to the right.
    pub x: f32,
    /// Vertical coordinate, increasing downward.
    pub y: f32,
}

/// A rectangle in logical px: top-left corner and size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// Left edge (same as `x`).
    pub fn left(&self) -> f32 {
        self.x
    }
    /// Top edge (same as `y`).
    pub fn top(&self) -> f32 {
        self.y
    }
    /// Right edge, `x + w`.
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    /// Bottom edge, `y + h`.
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    /// The middle of the rectangle.
    pub fn center(&self) -> Point {
        Point {
            x: self.x + self.w * 0.5,
            y: self.y + self.h * 0.5,
        }
    }
    /// This rectangle with its position taken relative to `origin`'s top-left: where it sits
    /// inside `origin`. `child.relative_to(&parent)` gives the offset to use with `.left(..)`
    /// / `.top(..)` (in px) on an absolutely placed child of `parent`.
    pub fn relative_to(&self, origin: &Rect) -> Rect {
        Rect {
            x: self.x - origin.x,
            y: self.y - origin.y,
            ..*self
        }
    }
    /// Grown by `d` px on every side (shrunk when negative).
    pub fn inflate(&self, d: f32) -> Rect {
        Rect {
            x: self.x - d,
            y: self.y - d,
            w: (self.w + 2.0 * d).max(0.0),
            h: (self.h + 2.0 * d).max(0.0),
        }
    }
    /// Whether the two overlap by more than zero area.
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    /// Whether `p` is inside (the right and bottom edges are outside).
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.x + self.w && p.y < self.y + self.h
    }

    /// The overlap of the two (zero-sized when they don't touch).
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = (self.x + self.w).min(o.x + o.w);
        let y1 = (self.y + self.h).min(o.y + o.h);
        Rect {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }
}

/// Corner radii in px: top-left, top-right, bottom-right, bottom-left (CSS order).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    /// Top-left radius, px.
    pub tl: f32,
    /// Top-right radius, px.
    pub tr: f32,
    /// Bottom-right radius, px.
    pub br: f32,
    /// Bottom-left radius, px.
    pub bl: f32,
}

impl Corners {
    /// Square corners: all four radii zero.
    pub const ZERO: Corners = Corners::all(0.0);
    /// All four corners set to radius `r` px.
    pub const fn all(r: f32) -> Corners {
        Corners {
            tl: r,
            tr: r,
            br: r,
            bl: r,
        }
    }
    /// The largest of the four radii.
    pub fn max(self) -> f32 {
        self.tl.max(self.tr).max(self.br).max(self.bl)
    }
    /// Every radius multiplied by `k`.
    pub fn scale(self, k: f32) -> Corners {
        Corners {
            tl: self.tl * k,
            tr: self.tr * k,
            br: self.br * k,
            bl: self.bl * k,
        }
    }
    /// Per-corner linear interpolation towards `o`; `t` = 0 gives `self`, 1 gives `o`.
    pub fn lerp(self, o: Corners, t: f32) -> Corners {
        let f = |a: f32, b: f32| a + (b - a) * t;
        Corners {
            tl: f(self.tl, o.tl),
            tr: f(self.tr, o.tr),
            br: f(self.br, o.br),
            bl: f(self.bl, o.bl),
        }
    }
    /// The radii as `[tl, tr, br, bl]`.
    pub fn to_array(self) -> [f32; 4] {
        [self.tl, self.tr, self.br, self.bl]
    }
}

impl From<f32> for Corners {
    fn from(r: f32) -> Corners {
        Corners::all(r)
    }
}
/// `(top_left, top_right, bottom_right, bottom_left)`
impl From<(f32, f32, f32, f32)> for Corners {
    fn from((tl, tr, br, bl): (f32, f32, f32, f32)) -> Corners {
        Corners { tl, tr, br, bl }
    }
}
impl From<[f32; 4]> for Corners {
    fn from([tl, tr, br, bl]: [f32; 4]) -> Corners {
        Corners { tl, tr, br, bl }
    }
}

/// Straight (non-premultiplied) sRGB-ish color, components 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// Red, 0..=1.
    pub r: f32,
    /// Green, 0..=1.
    pub g: f32,
    /// Blue, 0..=1.
    pub b: f32,
    /// Alpha, 0 (transparent) to 1 (opaque); not premultiplied.
    pub a: f32,
}

impl Color {
    /// Fully transparent black.
    pub const TRANSPARENT: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    /// Opaque white.
    pub const WHITE: Color = Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    /// Opaque black.
    pub const BLACK: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    /// `Color::hex(0x3b82f6)`
    pub const fn hex(rgb: u32) -> Color {
        Color {
            r: ((rgb >> 16) & 0xff) as f32 / 255.0,
            g: ((rgb >> 8) & 0xff) as f32 / 255.0,
            b: (rgb & 0xff) as f32 / 255.0,
            a: 1.0,
        }
    }

    /// The same color with its alpha replaced by `a` (see `mul_alpha` to scale it instead).
    pub fn with_alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
}

/// Free-function shorthand for `Color::hex`.
pub const fn rgb(hex: u32) -> Color {
    Color::hex(hex)
}

/// Text metrics provider (implemented by gui-text, used by layout).
/// Text broken into lines.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TextLayout {
    /// The text split into lines, soft wraps already applied.
    pub lines: Vec<String>,
    /// byte offset in the laid-out text where each line starts (a line is the verbatim text
    /// from there, minus the one space a soft wrap swallows at its end)
    pub starts: Vec<usize>,
    /// width of the widest line
    pub width: f32,
    /// height of one line, px
    pub line_height: f32,
}

impl TextLayout {
    /// Total height in px: `line_height` times the number of lines (at least one).
    pub fn height(&self) -> f32 {
        self.line_height * self.lines.len().max(1) as f32
    }

    /// (line, byte column within that line) of byte offset `idx` of the laid-out text. A
    /// position exactly at a soft wrap belongs to the later line (caret at its start); one
    /// on the swallowed space clamps to the end of the earlier line.
    pub fn locate(&self, idx: usize) -> (usize, usize) {
        let mut line = 0;
        for (i, &st) in self.starts.iter().enumerate() {
            if st <= idx {
                line = i;
            } else {
                break;
            }
        }
        let col = idx
            .saturating_sub(self.starts.get(line).copied().unwrap_or(0))
            .min(self.lines.get(line).map_or(0, |l| l.len()));
        (line, col)
    }

    /// Inverse of `locate`.
    pub fn offset(&self, line: usize, col: usize) -> usize {
        let line = line.min(self.lines.len().saturating_sub(1));
        self.starts.get(line).copied().unwrap_or(0)
            + col.min(self.lines.get(line).map_or(0, |l| l.len()))
    }
}

/// What a native view shows.
#[derive(Clone, Debug, PartialEq)]
pub enum NativeContent {
    /// An embedded browser (WebView2) showing `url`. With a `name`, application code can
    /// control it (`gui_core::web(name)`) and hears from it (`App::web_event`).
    Web {
        /// Address of the page to load.
        url: String,
        /// Name that lets application code control this view and receive its events; `None` = unnamed, fixed.
        name: Option<String>,
        /// init scripts, origin allowlist, context menu (named views only; fixed when the
        /// view is created)
        options: WebOptions,
    },
}

/// A native (OS-drawn) view that sits over the rectangle of a placeholder element. Native
/// views are separate child windows: they always draw *above* everything we render, take
/// their own input, and cannot be clipped to rounded corners or covered by overlays.
#[derive(Clone, Debug, PartialEq)]
pub struct NativeView {
    /// stable identity of the placeholder element
    pub key: u64,
    /// What the view shows.
    pub content: NativeContent,
    /// where it goes: logical px from the UI, device px by the time a `Host` sees it. Empty
    /// (zero size) when the view is scrolled out of sight, clipped away or covered by a modal.
    pub rect: Rect,
}

/// Mouse cursor shapes a style can ask for (`.cursor(..)`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CursorIcon {
    /// The standard arrow (default).
    #[default]
    Arrow,
    /// I-beam over editable or selectable text
    Text,
    /// pointing hand over clickable things
    Pointer,
    /// horizontal resize (left-right arrows)
    ResizeH,
    /// vertical resize (up-down arrows)
    ResizeV,
    /// "not allowed" / forbidden sign
    NotAllowed,
    /// no cursor at all — the app draws its own (a brush tip, a crosshair)
    Hidden,
}

thread_local! {
    static CLEAR_COLOR: std::cell::Cell<Color> = const { std::cell::Cell::new(Color {
        r: 0.06,
        g: 0.09,
        b: 0.16,
        a: 1.0,
    }) };
}

/// Color the window is cleared to before drawing (visible in slivers during a resize).
/// The theme sets this; the runtime reads it each frame.
pub fn set_clear_color(c: Color) {
    CLEAR_COLOR.with(|v| v.set(c));
}

/// The current clear color (see `set_clear_color`).
pub fn clear_color() -> Color {
    CLEAR_COLOR.with(|v| v.get())
}

thread_local! {
    static MEASURE: std::cell::Cell<Option<*mut (dyn TextMeasure + 'static)>> =
        const { std::cell::Cell::new(None) };
    static HANDLER_SIZE: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
}

/// Make `m` available to `with_text_measure` while `f` runs. The runtime wraps event handling
/// and `view()` in this, so widgets can measure text (caret placement, hit-testing) without
/// the measurer being threaded through every handler signature. `m` is exclusively borrowed
/// for the whole call, so nothing else can touch it meanwhile.
pub fn scope_text_measure<R>(m: &mut dyn TextMeasure, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<*mut (dyn TextMeasure + 'static)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            MEASURE.with(|c| c.set(self.0));
        }
    }
    // SAFETY: the erased lifetime is only observable between the `replace` below and the
    // `Restore` drop, both inside this call, while `m` is borrowed.
    let p: *mut (dyn TextMeasure + 'static) = unsafe {
        std::mem::transmute::<*mut (dyn TextMeasure + '_), *mut (dyn TextMeasure + 'static)>(
            m as *mut dyn TextMeasure,
        )
    };
    let _restore = Restore(MEASURE.with(|c| c.replace(Some(p))));
    f()
}

/// Measure text from inside an event handler or `view()`. `None` outside a
/// `scope_text_measure`, and when called re-entrantly from within the closure of another
/// `with_text_measure` (the measurer is lent out once at a time).
pub fn with_text_measure<R>(f: impl FnOnce(&mut dyn TextMeasure) -> R) -> Option<R> {
    struct Put(*mut (dyn TextMeasure + 'static));
    impl Drop for Put {
        fn drop(&mut self) {
            MEASURE.with(|c| c.set(Some(self.0)));
        }
    }
    let p = MEASURE.with(|c| c.take())?;
    let _put = Put(p);
    // SAFETY: `p` came from a live `scope_text_measure`, and `take` above makes this the only
    // outstanding reference until `_put` hands it back.
    Some(f(unsafe { &mut *p }))
}

/// `with_text_measure` with the measurer set to `font` for the duration (and back to the UI
/// font after): for widgets that measure their own text, like text inputs.
pub fn with_text_font<R>(font: FontId, f: impl FnOnce(&mut dyn TextMeasure) -> R) -> Option<R> {
    with_text_measure(|m| {
        m.set_font(font);
        let r = f(&mut *m);
        m.set_font(FontId::DEFAULT);
        r
    })
}

/// Size (w, h, logical px) of the element whose handler is running right now. Key and char
/// handlers have no geometry of their own; a text area needs its width to move the caret
/// between wrapped lines.
pub fn handler_size() -> (f32, f32) {
    HANDLER_SIZE.with(|c| c.get())
}

#[doc(hidden)]
pub fn set_handler_size(size: (f32, f32)) {
    HANDLER_SIZE.with(|c| c.set(size));
}

/// System clipboard, plain text. The platform backend installs one with `set_clipboard`;
/// widgets (text inputs) use `clipboard_text` / `set_clipboard_text` from their key handlers.
pub trait Clipboard {
    /// The clipboard's text, or `None` when it is empty or holds no text.
    fn get(&self) -> Option<String>;
    /// Replace the clipboard contents with `text`.
    fn set(&self, text: &str);
}

thread_local! {
    static CLIPBOARD: std::cell::RefCell<Option<Box<dyn Clipboard>>> =
        const { std::cell::RefCell::new(None) };
}

/// Install the clipboard for this (UI) thread.
pub fn set_clipboard(c: Box<dyn Clipboard>) {
    CLIPBOARD.with(|s| *s.borrow_mut() = Some(c));
}

/// Text on the installed clipboard, or `None` when there is none or no clipboard is installed.
pub fn clipboard_text() -> Option<String> {
    CLIPBOARD.with(|s| s.borrow().as_ref().and_then(|c| c.get()))
}

/// Put `text` on the installed clipboard (no-op without one).
pub fn set_clipboard_text(text: &str) {
    CLIPBOARD.with(|s| {
        if let Some(c) = s.borrow().as_ref() {
            c.set(text)
        }
    })
}

/// Measures and wraps text for layout; implemented by the text crate.
pub trait TextMeasure {
    /// Which face later `measure` / `layout` calls use (`FontId::DEFAULT` = the UI font). A
    /// stateful setting so the many measuring call sites stay `(text, size)`: whoever measures
    /// text in a specific font sets it first.
    fn set_font(&mut self, _font: FontId) {}

    /// (width, height) in px of `text` at font size `size` px (a single line).
    fn measure(&mut self, text: &str, size: f32) -> (f32, f32);

    /// Break `text` into lines at spaces so none is wider than `max_width` (`None`: only at
    /// '\n'). A word wider than `max_width` is split between characters. Widths are sums of
    /// word widths, so the result is stable when laid out again at its own `width`.
    ///
    /// A backend with real shaping (DirectWrite) overrides this and gets caret/hit-testing
    /// next to it; widgets only ever talk to this trait.
    fn layout(&mut self, text: &str, size: f32, max_width: Option<f32>) -> TextLayout {
        let line_height = self.measure("Ag", size).1;
        let space = self.measure(" ", size).0;
        let mut out = TextLayout {
            lines: Vec::new(),
            starts: Vec::new(),
            width: 0.0,
            line_height,
        };
        let mut base = 0usize; // byte offset of the current paragraph in `text`
        for para in text.split('\n') {
            let mut cur = String::new();
            let mut cur_start = base;
            let mut cur_w = 0.0f32;
            let mut words = 0usize;
            let mut woff = 0usize; // byte offset of the current word in the paragraph
            for word in para.split(' ') {
                let ww = if word.is_empty() {
                    0.0
                } else {
                    self.measure(word, size).0
                };
                if let Some(m) = max_width {
                    if words > 0 && cur_w + space + ww > m {
                        out.width = out.width.max(cur_w);
                        out.lines.push(std::mem::take(&mut cur));
                        out.starts.push(cur_start);
                        cur_start = base + woff;
                        cur_w = 0.0;
                        words = 0;
                    }
                }
                if words > 0 {
                    cur.push(' ');
                    cur_w += space;
                } else {
                    cur_start = base + woff;
                }
                // a lone word wider than the box: split it between characters
                match max_width {
                    Some(m) if words == 0 && ww > m => {
                        for (ci, ch) in word.char_indices() {
                            let cw = self.measure(ch.encode_utf8(&mut [0; 4]), size).0;
                            if cur_w + cw > m && !cur.is_empty() {
                                out.width = out.width.max(cur_w);
                                out.lines.push(std::mem::take(&mut cur));
                                out.starts.push(cur_start);
                                cur_start = base + woff + ci;
                                cur_w = 0.0;
                            }
                            cur.push(ch);
                            cur_w += cw;
                        }
                    }
                    _ => {
                        cur.push_str(word);
                        cur_w += ww;
                    }
                }
                words += 1;
                woff += word.len() + 1;
            }
            out.width = out.width.max(cur_w);
            out.lines.push(cur);
            out.starts.push(cur_start);
            base += para.len() + 1;
        }
        out
    }

    /// x of the caret in front of byte `idx` of a single line of text.
    fn caret_x(&mut self, line: &str, size: f32, idx: usize) -> f32 {
        let idx = idx.min(line.len());
        if idx == 0 {
            0.0
        } else {
            self.measure(&line[..idx], size).0
        }
    }

    /// Byte index (on a char boundary) in a single line whose caret position is closest to `x`.
    fn index_at(&mut self, line: &str, size: f32, x: f32) -> usize {
        if x <= 0.0 || line.is_empty() {
            return 0;
        }
        let bounds: Vec<usize> = line
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(line.len()))
            .collect();
        // prefix widths grow with the index: find the first boundary at or past x
        let (mut lo, mut hi) = (0usize, bounds.len() - 1);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.caret_x(line, size, bounds[mid]) < x {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo == 0 {
            return 0;
        }
        let right = self.caret_x(line, size, bounds[lo]);
        let left = self.caret_x(line, size, bounds[lo - 1]);
        if x - left < right - x {
            bounds[lo - 1]
        } else {
            bounds[lo]
        }
    }

    /// Width of the longest word: the narrowest a wrapping box can be without breaking words.
    fn min_content_width(&mut self, text: &str, size: f32) -> f32 {
        text.split_whitespace()
            .map(|w| self.measure(w, size).0)
            .fold(0.0, f32::max)
    }
}

/// Which mouse button an event refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    /// primary button
    Left,
    /// secondary button
    Right,
    /// wheel / middle button
    Middle,
}

thread_local! {
    static MODS: std::cell::Cell<Modifiers> = const { std::cell::Cell::new(Modifiers { shift: false, ctrl: false, alt: false }) };
}

/// The modifier keys as of the latest mouse or key event: ask it anywhere (a click handler, `view`,
/// `update`), like `event.ctrlKey` in a browser. `if gui::modifiers().ctrl { .. }`.
pub fn modifiers() -> Modifiers {
    MODS.with(|m| m.get())
}

thread_local! {
    static REPAINT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Ask for a repaint after the current event, without running `update` or `view`. For
/// self-contained views (`Element::paint_with`) whose state lives outside the app model: a
/// handler changes it and calls this, and the retained tree is painted again.
pub fn request_repaint() {
    REPAINT.with(|c| c.set(true));
}

/// Whether `request_repaint` was called since the last call (clears the flag). The UI calls
/// this after every event.
pub fn take_repaint() -> bool {
    REPAINT.with(|c| c.replace(false))
}

thread_local! {
    static REBUILD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Ask for `view()` to run again on the next paint — a stronger request than
/// [`request_repaint`], which only repaints the retained tree. Use it when
/// something changed *outside* `update` that the retained toolbar/bottom bar
/// also has to reflect (a background result landing during a paint, for
/// instance): the app's `view` rebuilds, so every element sees the new state.
/// The UI calls [`take_rebuild`] at the start of every paint.
pub fn request_rebuild() {
    REBUILD.with(|c| c.set(true));
}

/// Whether `request_rebuild` was called since the last call (clears the flag).
pub fn take_rebuild() -> bool {
    REBUILD.with(|c| c.replace(false))
}

/// Record the modifier state (the UI does this for every event that carries one).
pub fn set_modifiers(m: Modifiers) {
    MODS.with(|c| c.set(m));
}

/// Which modifier keys were held when an event happened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Shift is down.
    pub shift: bool,
    /// Ctrl is down.
    pub ctrl: bool,
    /// Alt is down.
    pub alt: bool,
}

/// Which part of a press-drag-release of a non-primary button an [`AuxEvent`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuxPhase {
    /// the button went down over the element
    Down,
    /// the pointer moved while the button is held (the element has captured it)
    Drag,
    /// the button was released
    Up,
}

/// A press, drag or release of the middle or right mouse button, for `Element::on_aux_pointer`.
#[derive(Clone, Copy, Debug)]
pub struct AuxEvent {
    /// `MouseButton::Middle` or `MouseButton::Right`
    pub button: MouseButton,
    /// down, drag or up
    pub phase: AuxPhase,
    /// where, relative to the element (the same fields as for the left button)
    pub pointer: PointerEvent,
}

/// What an element means to the window frame. With a frameless (custom titlebar) window the OS
/// asks "what is under this point?" before any mouse event, and these answers make the
/// native behavior work: dragging, double-click to maximize, snapping, and (Windows 11) the
/// snap-layout flyout over the maximize button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowRole {
    /// dragging here moves the window
    Drag,
    /// minimize button
    Minimize,
    /// maximize / restore
    Maximize,
    /// close button
    Close,
}

/// Which window edge or corner a point near the border grabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeEdge {
    /// left edge
    Left,
    /// right edge
    Right,
    /// top edge
    Top,
    /// bottom edge
    Bottom,
    /// top-left corner
    TopLeft,
    /// top-right corner
    TopRight,
    /// bottom-left corner
    BottomLeft,
    /// bottom-right corner
    BottomRight,
}

/// Resize grip under `p` for a window of `size` with `border`-wide edges (all in the same
/// unit), or None in the interior / outside.
pub fn resize_edge(p: Point, size: (f32, f32), border: f32) -> Option<ResizeEdge> {
    use ResizeEdge::*;
    if p.x < 0.0 || p.y < 0.0 || p.x >= size.0 || p.y >= size.1 {
        return None;
    }
    let l = p.x < border;
    let r = p.x >= size.0 - border;
    let t = p.y < border;
    let b = p.y >= size.1 - border;
    match (l, r, t, b) {
        (true, _, true, _) => Some(TopLeft),
        (_, true, true, _) => Some(TopRight),
        (true, _, _, true) => Some(BottomLeft),
        (_, true, _, true) => Some(BottomRight),
        (true, ..) => Some(Left),
        (_, true, ..) => Some(Right),
        (_, _, true, _) => Some(Top),
        (_, _, _, true) => Some(Bottom),
        _ => None,
    }
}

/// What pointer handlers receive. `local` is relative to the handler's element (top-left
/// origin, scroll offsets of ancestors accounted for) and may be negative or beyond `size`
/// while the pointer is captured and dragged outside the element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    /// logical px, window space
    pub pos: Point,
    /// position relative to the handler's element, logical px
    pub local: Point,
    /// the element's size, so `local.x / size.0` is a 0..1 fraction (sliders)
    pub size: (f32, f32),
    /// modifier keys held during the event
    pub mods: Modifiers,
    /// 1 for a single click, 2 for a double click, 3 for a triple click, ...
    pub click_count: u32,
}

/// Layout-independent key identity. Letters/digits arrive as lowercase `Char`.
/// Text typed by the user arrives separately as `Event::Char`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Tab key.
    Tab,
    /// Enter / Return key.
    Enter,
    /// Escape key.
    Escape,
    /// Space bar.
    Space,
    /// Backspace key.
    Backspace,
    /// Delete key.
    Delete,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Home key.
    Home,
    /// End key.
    End,
    /// Page Up key.
    PageUp,
    /// Page Down key.
    PageDown,
    /// A character key, lowercase for letters (the unshifted key).
    Char(char),
    /// Function key, `F(1)` ..= `F(12)`.
    F(u8),
    /// Backend-specific code for keys without a name above.
    Other(u32),
}

/// A key press or release.
#[derive(Clone, Copy, Debug)]
pub struct KeyEvent {
    /// which key
    pub key: Key,
    /// modifier keys held at the time
    pub mods: Modifiers,
    /// true when generated by auto-repeat while the key is held down
    pub repeat: bool,
}

/// Platform-independent input events. Positions are in device pixels when they leave a
/// backend; `gui-runtime` converts them to logical pixels before the UI sees them.
#[derive(Clone, Copy, Debug)]
pub enum Event {
    /// The pointer moved to this position.
    MouseMove(Point),
    /// A mouse button was pressed.
    MouseDown {
        /// where the pointer was
        pos: Point,
        /// which button
        button: MouseButton,
        /// modifier keys held at the time
        mods: Modifiers,
    },
    /// A mouse button was released.
    MouseUp {
        /// where the pointer was
        pos: Point,
        /// which button
        button: MouseButton,
        /// modifier keys held at the time
        mods: Modifiers,
    },
    /// The pointer left the window.
    MouseLeave,
    /// In notches ("lines"); `dy > 0` = scroll up/away, `dx > 0` = scroll right.
    Wheel {
        /// where the pointer is
        pos: Point,
        /// horizontal scroll in notches (positive = right)
        dx: f32,
        /// vertical scroll in notches (positive = up)
        dy: f32,
    },
    /// A key was pressed (or auto-repeated; see `KeyEvent::repeat`).
    KeyDown(KeyEvent),
    /// A key was released.
    KeyUp(KeyEvent),
    /// A typed character (already composed; never a control character).
    Char(char),
    /// The window gained (`true`) or lost (`false`) keyboard focus. Focus moving into a child
    /// window (a web view) counts as lost; for "is my window the active one" see `WindowActive`.
    WindowFocus(bool),
    /// The window became (`true`) or stopped being (`false`) the active window: the one the
    /// user is working in. Reaches the app as `App::window_focus`.
    WindowActive(bool),
}

/// Display list produced by the UI layer and consumed by the renderer.
#[derive(Clone, Debug)]
pub enum DrawCmd {
    /// A filled rectangle with optional border.
    Rect {
        /// the box
        rect: Rect,
        /// fill color
        color: Color,
        /// corner radii, px
        radius: Corners,
        /// border thickness, px (0 = none)
        border_width: f32,
        /// border color
        border_color: Color,
    },
    /// Not rendered yet (see README, "Text").
    Text {
        /// where the text is placed
        pos: Point,
        /// the text to draw
        text: String,
        /// font size, px
        size: f32,
        /// text color
        color: Color,
        /// which font face
        font: FontId,
    },
    /// Rect filled with a two-stop linear gradient. `dir` is a unit vector (CSS-style: `[0,1]`
    /// runs top to bottom); `from` is at the start corner/edge, `to` at the end.
    Gradient {
        /// the box
        rect: Rect,
        /// color at the start edge
        from: Color,
        /// color at the end edge
        to: Color,
        /// unit direction vector, e.g. `[0, 1]` for top to bottom
        dir: [f32; 2],
        /// corner radii, px
        radius: Corners,
        /// border thickness, px (0 = none)
        border_width: f32,
        /// border color
        border_color: Color,
    },
    /// Soft drop shadow of a rounded box. `rect` is the shadow's own box (already offset and
    /// spread); `blur` is the soft edge width in px. Draw it before the element it belongs to.
    Shadow {
        /// the shadow's own box (already offset and spread)
        rect: Rect,
        /// shadow color (including its opacity)
        color: Color,
        /// corner radius of the shadow box, px
        radius: f32,
        /// soft edge width, px
        blur: f32,
    },
    /// An RGBA image stretched over `rect`, multiplied by `tint` (white = unchanged).
    Image {
        /// where the image is drawn
        rect: Rect,
        /// the pixels
        image: Image,
        /// color multiplied into the image (white = unchanged)
        tint: Color,
        /// corner radii, px
        radius: Corners,
    },
    /// A straight line segment with round ends, anti-aliased: the building block of curves
    /// (a bezier is a few dozen of these). Overlapping segments blend twice, so draw curves in an
    /// opaque color, or with the alpha in the color you want at the joints.
    Line {
        /// start, logical px
        from: Point,
        /// end, logical px
        to: Point,
        /// stroke width, px
        width: f32,
        /// color
        color: Color,
    },
    /// Run a shader effect (`fx`) over everything drawn so far inside `rect`.
    Effect {
        /// the area it covers (logical px)
        rect: Rect,
        /// which shader and its parameters
        effect: fx::Effect,
        /// milliseconds since a timed effect started (`None`: it runs continuously)
        elapsed_ms: Option<f32>,
    },
    /// Start clipping to this rectangle (clips nest until the matching `PopClip`).
    PushClip(Rect),
    /// End the innermost clip.
    PopClip,
    /// A filled triangle (logical px).
    Triangle {
        /// the three corners
        points: [Point; 3],
        /// fill color
        color: Color,
    },
    /// A rectangle filled with a bilinear blend of four corner colors:
    /// top-left, top-right, bottom-left, bottom-right (logical px).
    GradientQuad {
        /// the box
        rect: Rect,
        /// corner colors: top-left, top-right, bottom-left, bottom-right
        colors: [Color; 4],
    },
    /// A two-color checkerboard (`cell` logical px squares), as shown
    /// behind transparency.
    Checker {
        /// the box
        rect: Rect,
        /// checker square size, logical px
        cell: f32,
        /// color of the top-left square
        a: Color,
        /// color of the other squares
        b: Color,
    },
}

/// Decoded RGBA8 (straight alpha) pixels. Cheap to clone; the renderer caches its GPU copy by `id`.
#[derive(Clone)]
pub struct Image {
    /// identity used by the renderer to cache the GPU copy
    pub id: u64,
    /// width in pixels
    pub width: u32,
    /// height in pixels
    pub height: u32,
    /// RGBA8 pixel data, straight alpha, row-major, `width * height * 4` bytes
    pub rgba: std::sync::Arc<Vec<u8>>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Image#{} {}x{}", self.id, self.width, self.height)
    }
}

/// How an image fills its box (like CSS `object-fit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ImageFit {
    /// Stretch to the box.
    #[default]
    Fill,
    /// Scale to fit inside, keeping the aspect ratio; centered.
    Contain,
    /// Scale to cover the box, keeping the aspect ratio; centered, overflow cropped.
    Cover,
}

impl ImageFit {
    /// The destination rect for an `iw`x`ih` image in `boxr`. For `Cover` it is larger than
    /// the box (the caller clips).
    pub fn dest(self, boxr: Rect, iw: f32, ih: f32) -> Rect {
        if self == ImageFit::Fill || iw <= 0.0 || ih <= 0.0 || boxr.w <= 0.0 || boxr.h <= 0.0 {
            return boxr;
        }
        let (sx, sy) = (boxr.w / iw, boxr.h / ih);
        let k = if self == ImageFit::Contain {
            sx.min(sy)
        } else {
            sx.max(sy)
        };
        let (w, h) = (iw * k, ih * k);
        Rect {
            x: boxr.x + (boxr.w - w) * 0.5,
            y: boxr.y + (boxr.h - h) * 0.5,
            w,
            h,
        }
    }
}

impl Image {
    /// Decode a PNG file's bytes (see `png` for what is supported).
    pub fn from_png(bytes: &[u8]) -> Result<Image, String> {
        let d = png::decode(bytes)?;
        Image::from_rgba(d.width, d.height, d.rgba).ok_or_else(|| "PNG: bad dimensions".to_string())
    }

    /// `rgba.len()` must be `width * height * 4`; returns None otherwise.
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Option<Image> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
            return None;
        }
        Some(Image {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            width,
            height,
            rgba: std::sync::Arc::new(rgba),
        })
    }
}

impl Color {
    /// The same color with its alpha multiplied by `k`.
    pub fn mul_alpha(self, k: f32) -> Color {
        Color {
            a: self.a * k,
            ..self
        }
    }

    /// Interpolate in premultiplied space so fades to/from transparent don't go muddy.
    pub fn lerp(self, o: Color, t: f32) -> Color {
        let pm = |c: Color| [c.r * c.a, c.g * c.a, c.b * c.a, c.a];
        let (a, b) = (pm(self), pm(o));
        let m = |i: usize| a[i] + (b[i] - a[i]) * t;
        let alpha = m(3);
        if alpha <= 0.0 {
            return Color::TRANSPARENT;
        }
        Color {
            r: m(0) / alpha,
            g: m(1) / alpha,
            b: m(2) / alpha,
            a: alpha,
        }
    }
}

#[cfg(test)]
mod rect_tests {
    use super::*;

    #[test]
    fn edges_center_and_relative() {
        let a = Rect {
            x: 10.0,
            y: 20.0,
            w: 30.0,
            h: 40.0,
        };
        assert_eq!(
            (a.left(), a.top(), a.right(), a.bottom()),
            (10.0, 20.0, 40.0, 60.0)
        );
        assert_eq!(a.center(), Point { x: 25.0, y: 40.0 });
        let parent = Rect {
            x: 5.0,
            y: 5.0,
            w: 100.0,
            h: 100.0,
        };
        let r = a.relative_to(&parent);
        assert_eq!((r.x, r.y, r.w, r.h), (5.0, 15.0, 30.0, 40.0));
        assert_eq!(
            a.inflate(2.0),
            Rect {
                x: 8.0,
                y: 18.0,
                w: 34.0,
                h: 44.0
            }
        );
        assert!(
            a.intersects(&parent)
                && !a.intersects(&Rect {
                    x: 40.0,
                    y: 0.0,
                    w: 5.0,
                    h: 5.0
                })
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lerp_endpoints() {
        let a = Color::hex(0xff0000);
        let b = Color::hex(0x0000ff);
        assert_eq!(a.lerp(b, 0.0), a);
        assert_eq!(a.lerp(b, 1.0), b);
    }

    #[test]
    fn fade_from_transparent_keeps_target_hue() {
        // straight-alpha lerp from transparent black would darken; premultiplied must not
        let c = Color::TRANSPARENT.lerp(Color::hex(0x3b82f6), 0.5);
        let t = Color::hex(0x3b82f6);
        assert!((c.r - t.r).abs() < 1e-5 && (c.g - t.g).abs() < 1e-5 && (c.b - t.b).abs() < 1e-5);
        assert!((c.a - 0.5).abs() < 1e-5);
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;

    /// 10 px per character, 20 px line height.
    struct Mono;
    impl TextMeasure for Mono {
        fn measure(&mut self, t: &str, _: f32) -> (f32, f32) {
            (t.chars().count() as f32 * 10.0, 20.0)
        }
    }

    fn lines(t: &str, w: Option<f32>) -> Vec<String> {
        Mono.layout(t, 14.0, w).lines
    }

    #[test]
    fn no_limit_only_breaks_at_newlines() {
        assert_eq!(lines("hello world", None), ["hello world"]);
        assert_eq!(lines("a\nb", None), ["a", "b"]);
        assert_eq!(lines("", None), [""]);
    }

    #[test]
    fn wraps_greedily_at_spaces() {
        // 10 chars per line = 100 px
        assert_eq!(
            lines("the quick brown fox", Some(100.0)),
            ["the quick", "brown fox"]
        );
        assert_eq!(lines("aaaa bbbb cccc", Some(95.0)), ["aaaa bbbb", "cccc"]);
        assert_eq!(lines("aaaa bbbb cccc", Some(140.0)), ["aaaa bbbb cccc"]);
        assert_eq!(lines("aaaa bbbb cccc", Some(139.0)), ["aaaa bbbb", "cccc"]);
        assert_eq!(lines("aaaa bbbb cccc", Some(1000.0)), ["aaaa bbbb cccc"]);
    }

    #[test]
    fn long_words_split_between_characters() {
        assert_eq!(lines("abcdefghij", Some(40.0)), ["abcd", "efgh", "ij"]);
        assert_eq!(lines("hi abcdefgh", Some(50.0)), ["hi", "abcde", "fgh"]);
    }

    #[test]
    fn width_and_height_follow_the_lines() {
        let l = Mono.layout("the quick brown fox", 14.0, Some(100.0));
        assert_eq!(l.width, 90.0);
        assert_eq!(l.height(), 40.0);
        // laying out again at its own width gives the same lines
        assert_eq!(Mono.layout("the quick brown fox", 14.0, Some(l.width)), l);
    }

    #[test]
    fn line_starts_point_back_into_the_text() {
        for (t, w) in [
            ("the quick brown fox", Some(100.0)),
            ("a\nbb\n\nccc", None),
            ("hi abcdefgh", Some(50.0)),
            ("aa  bb cc", Some(60.0)),
            ("", None),
        ] {
            let l = Mono.layout(t, 14.0, w);
            assert_eq!(l.lines.len(), l.starts.len());
            for (line, &st) in l.lines.iter().zip(&l.starts) {
                assert!(
                    t[st..].starts_with(line.as_str()),
                    "{t:?} line {line:?} at {st}"
                );
            }
        }
    }

    #[test]
    fn locate_and_offset_round_trip() {
        let l = Mono.layout("the quick brown fox", 14.0, Some(100.0)); // "the quick" / "brown fox"
        assert_eq!(l.locate(0), (0, 0));
        assert_eq!(l.locate(4), (0, 4));
        assert_eq!(l.locate(9), (0, 9)); // on the swallowed space: end of line 0
        assert_eq!(l.locate(10), (1, 0));
        assert_eq!(l.locate(13), (1, 3));
        assert_eq!(l.locate(19), (1, 9));
        for i in [0, 3, 9, 10, 15, 19] {
            let (ln, c) = l.locate(i);
            assert_eq!(l.offset(ln, c), i);
        }
        // a hard char split: the break position belongs to the later line
        let l = Mono.layout("abcdefghij", 14.0, Some(40.0));
        assert_eq!(l.locate(4), (1, 0));
        assert_eq!(l.locate(3), (0, 3));
    }

    #[test]
    fn caret_x_and_index_at() {
        assert_eq!(Mono.caret_x("hello", 14.0, 0), 0.0);
        assert_eq!(Mono.caret_x("hello", 14.0, 3), 30.0);
        assert_eq!(Mono.caret_x("hello", 14.0, 99), 50.0);
        assert_eq!(Mono.index_at("hello", 14.0, -5.0), 0);
        assert_eq!(Mono.index_at("hello", 14.0, 14.0), 1); // nearer to 10 than 20
        assert_eq!(Mono.index_at("hello", 14.0, 16.0), 2);
        assert_eq!(Mono.index_at("hello", 14.0, 400.0), 5);
        assert_eq!(Mono.index_at("", 14.0, 10.0), 0);
        // multi-byte chars: indices stay on boundaries
        let s = "aéb";
        assert_eq!(Mono.index_at(s, 14.0, 22.0), 3); // after 'é' (2 bytes)
        assert!(s.is_char_boundary(Mono.index_at(s, 14.0, 12.0)));
    }

    #[test]
    fn min_content_is_the_longest_word() {
        assert_eq!(Mono.min_content_width("a quick brown fox", 14.0), 50.0);
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    fn at(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    #[test]
    fn resize_edges_and_corners() {
        let size = (400.0, 300.0);
        let e = |x, y| resize_edge(at(x, y), size, 6.0);
        assert_eq!(e(200.0, 150.0), None);
        assert_eq!(e(2.0, 150.0), Some(ResizeEdge::Left));
        assert_eq!(e(397.0, 150.0), Some(ResizeEdge::Right));
        assert_eq!(e(200.0, 2.0), Some(ResizeEdge::Top));
        assert_eq!(e(200.0, 297.0), Some(ResizeEdge::Bottom));
        assert_eq!(e(2.0, 2.0), Some(ResizeEdge::TopLeft));
        assert_eq!(e(397.0, 2.0), Some(ResizeEdge::TopRight));
        assert_eq!(e(2.0, 297.0), Some(ResizeEdge::BottomLeft));
        assert_eq!(e(397.0, 297.0), Some(ResizeEdge::BottomRight));
        // just inside the border, and outside the window
        assert_eq!(e(6.0, 150.0), None);
        assert_eq!(e(-1.0, 150.0), None);
        assert_eq!(e(400.0, 150.0), None);
    }
}

/// A key plus modifiers, e.g. `"ctrl+k"`, `"alt+right"`, `"/"`, `"shift+f5"`.
///
/// Parsed from text (case-insensitive, `+`-separated): modifiers `ctrl`, `alt`, `shift`; keys
/// `a`-`z`, `0`-`9`, punctuation (`/ . , ; ' [ ] - = \``), `enter`, `esc`, `space`, `tab`,
/// `backspace`, `delete`, `left`/`right`/`up`/`down`, `home`, `end`, `pageup`, `pagedown`,
/// `f1`-`f12`. Punctuation keys are named by their unshifted US-layout character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    /// the key itself
    pub key: Key,
    /// modifier keys that must be held
    pub mods: Modifiers,
}

impl Hotkey {
    /// Parse text like `"ctrl+k"` (see above); `None` if it isn't a valid key spec.
    pub fn parse(spec: &str) -> Option<Hotkey> {
        let spec = spec.trim().to_ascii_lowercase();
        // "ctrl++" / "+": the key itself is '+'
        let (mods_part, key_part) = if spec == "+" {
            ("", "+")
        } else if let Some(head) = spec.strip_suffix("++") {
            (head, "+")
        } else {
            match spec.rfind('+') {
                Some(i) => (&spec[..i], &spec[i + 1..]),
                None => ("", spec.as_str()),
            }
        };
        let mut mods = Modifiers::default();
        for m in mods_part
            .split('+')
            .map(str::trim)
            .filter(|m| !m.is_empty())
        {
            match m {
                "ctrl" | "control" => mods.ctrl = true,
                "alt" | "option" => mods.alt = true,
                "shift" => mods.shift = true,
                _ => return None,
            }
        }
        let k = key_part.trim();
        let key = match k {
            "enter" | "return" => Key::Enter,
            "esc" | "escape" => Key::Escape,
            "space" => Key::Space,
            "tab" => Key::Tab,
            "backspace" => Key::Backspace,
            "delete" | "del" => Key::Delete,
            "left" => Key::Left,
            "right" => Key::Right,
            "up" => Key::Up,
            "down" => Key::Down,
            "home" => Key::Home,
            "end" => Key::End,
            "pageup" | "pgup" => Key::PageUp,
            "pagedown" | "pgdn" => Key::PageDown,
            f if f.len() >= 2
                && f.starts_with('f')
                && f[1..].chars().all(|c| c.is_ascii_digit()) =>
            {
                let n: u8 = f[1..].parse().ok()?;
                if !(1..=12).contains(&n) {
                    return None;
                }
                Key::F(n)
            }
            c if c.chars().count() == 1 => Key::Char(c.chars().next()?),
            _ => return None,
        };
        Some(Hotkey { key, mods })
    }

    /// Does this key press trigger the hotkey? Shift is ignored for punctuation (`"?"` is
    /// shift+`/` on some layouts, plain on others), compared exactly for everything else.
    pub fn matches(&self, ke: &KeyEvent) -> bool {
        if self.key != ke.key || self.mods.ctrl != ke.mods.ctrl || self.mods.alt != ke.mods.alt {
            return false;
        }
        match self.key {
            Key::Char(c) if !c.is_alphanumeric() => true,
            _ => self.mods.shift == ke.mods.shift,
        }
    }

    /// No ctrl / alt: the key also types text, so it must not fire while a text field is
    /// being typed into.
    pub fn is_plain(&self) -> bool {
        !self.mods.ctrl && !self.mods.alt
    }
}

#[cfg(test)]
mod hotkey_tests {
    use super::*;

    fn ke(key: Key, ctrl: bool, alt: bool, shift: bool) -> KeyEvent {
        KeyEvent {
            key,
            mods: Modifiers { shift, ctrl, alt },
            repeat: false,
        }
    }

    #[test]
    fn parses_names_and_modifiers() {
        let h = Hotkey::parse("Ctrl+Shift+K").unwrap();
        assert_eq!(h.key, Key::Char('k'));
        assert!(h.mods.ctrl && h.mods.shift && !h.mods.alt);
        assert_eq!(Hotkey::parse("alt+right").unwrap().key, Key::Right);
        assert_eq!(Hotkey::parse("/").unwrap().key, Key::Char('/'));
        assert_eq!(Hotkey::parse("f5").unwrap().key, Key::F(5));
        assert_eq!(Hotkey::parse("ctrl++").unwrap().key, Key::Char('+'));
        assert_eq!(Hotkey::parse("pgdn").unwrap().key, Key::PageDown);
        assert!(Hotkey::parse("f13").is_none());
        assert!(Hotkey::parse("cmd+k").is_none());
        assert!(Hotkey::parse("ctrl+nope").is_none());
        assert!(Hotkey::parse("").is_none());
    }

    #[test]
    fn matching_rules() {
        let slash = Hotkey::parse("/").unwrap();
        assert!(slash.matches(&ke(Key::Char('/'), false, false, false)));
        assert!(slash.matches(&ke(Key::Char('/'), false, false, true))); // shift ignored
        assert!(!slash.matches(&ke(Key::Char('/'), true, false, false)));
        let k = Hotkey::parse("ctrl+k").unwrap();
        assert!(k.matches(&ke(Key::Char('k'), true, false, false)));
        assert!(!k.matches(&ke(Key::Char('k'), true, false, true))); // shift exact for letters
        assert!(!k.matches(&ke(Key::Char('k'), false, false, false)));
        assert!(slash.is_plain() && !k.is_plain());
    }
}
