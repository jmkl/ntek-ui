//! System tray (notification area) icon: an icon with a tooltip and a context menu, living
//! beside the window. The platform backend installs the real implementation; `tray()` is then
//! callable from anywhere on the UI thread, typically from `update`:
//!
//! ```ignore
//! gui::tray().show(TraySpec::new(TrayIcon::svg(APP_SVG, rgb(0x6366f1)), "My app").menu(vec![
//!     TrayItem::new(1, "Open"),
//!     TrayItem::separator(),
//!     TrayItem::new(2, "Quit"),
//! ]));
//! ```
//! What the user does with it comes back through `App::tray_event`.

use std::cell::RefCell;

use crate::{Color, Image};

/// The picture in the tray. Windows draws it 16x16 logical px (more on a high-DPI display).
#[derive(Clone, Debug)]
pub enum TrayIcon {
    /// A colored bitmap, any size (it is scaled to fit).
    Image(Image),
    /// An SVG drawn in one color (the tray has no light / dark variant: pick a color that
    /// reads on both taskbars, or switch icons yourself).
    Svg {
        /// the SVG source text
        svg: String,
        /// the color it is drawn in
        color: Color,
    },
}

/// The same icon sources serve a window's title bar / taskbar icon (`Window::set_icon`).
pub type WindowIcon = TrayIcon;

impl TrayIcon {
    /// The icon as straight RGBA, `px` x `px`: an SVG is drawn in its color, an image is
    /// averaged down (alpha-weighted, so transparent edges do not darken the colors) or, when
    /// smaller than `px`, enlarged by repeating pixels. A 256 px logo would otherwise look
    /// jagged at 16 / 32 px.
    pub fn rgba(&self, px: u32) -> Vec<u8> {
        match self {
            TrayIcon::Svg { svg, color } => match crate::Icon::from_svg(svg) {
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
                // Box filter, alpha-weighted so transparent edges do not darken the colors; an
                // image smaller than `px` simply repeats pixels. A 256 px logo would otherwise look
                // jagged at 16 / 32 px.
                let (sw, sh) = (img.width.max(1), img.height.max(1));
                let mut out = vec![0u8; (px * px * 4) as usize];
                for y in 0..px {
                    let (y0, y1) = (y * sh / px, ((y + 1) * sh / px).max(y * sh / px + 1));
                    for x in 0..px {
                        let (x0, x1) = (x * sw / px, ((x + 1) * sw / px).max(x * sw / px + 1));
                        let (mut r, mut g, mut b, mut a, mut n) = (0f32, 0f32, 0f32, 0f32, 0f32);
                        for sy in y0..y1.min(sh) {
                            for sx in x0..x1.min(sw) {
                                let i = ((sy * sw + sx) * 4) as usize;
                                if let Some(p) = img.rgba.get(i..i + 4) {
                                    let al = p[3] as f32;
                                    r += p[0] as f32 * al;
                                    g += p[1] as f32 * al;
                                    b += p[2] as f32 * al;
                                    a += al;
                                    n += 1.0;
                                }
                            }
                        }
                        if n > 0.0 && a > 0.0 {
                            let d = ((y * px + x) * 4) as usize;
                            out[d] = (r / a).round() as u8;
                            out[d + 1] = (g / a).round() as u8;
                            out[d + 2] = (b / a).round() as u8;
                            out[d + 3] = (a / n).round() as u8;
                        }
                    }
                }
                out
            }
        }
    }
    /// An SVG icon drawn in `color`.
    pub fn svg(svg: impl Into<String>, color: Color) -> Self {
        TrayIcon::Svg {
            svg: svg.into(),
            color,
        }
    }

    /// A colored bitmap icon.
    pub fn image(img: Image) -> Self {
        TrayIcon::Image(img)
    }
}

/// One line of the tray's right-click menu. `id` comes back in `TrayEvent::Menu(id)`;
/// ids are 1 and up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayItem {
    /// id returned in `TrayEvent::Menu` (1 and up; 0 for a separator)
    pub id: u16,
    /// text of the menu line
    pub label: String,
    /// show a check mark
    pub checked: bool,
    /// greyed out and not selectable
    pub disabled: bool,
    /// a divider line instead of an item
    pub separator: bool,
}

impl TrayItem {
    /// A menu item with `id` (clamped to at least 1) and `label`, enabled and unchecked.
    pub fn new(id: u16, label: impl Into<String>) -> Self {
        TrayItem {
            id: id.max(1),
            label: label.into(),
            checked: false,
            disabled: false,
            separator: false,
        }
    }

    /// A divider line.
    pub fn separator() -> Self {
        TrayItem {
            id: 0,
            label: String::new(),
            checked: false,
            disabled: false,
            separator: true,
        }
    }

    /// Show or hide the check mark.
    pub fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }

    /// Grey the item out (`true`) or enable it.
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }
}

/// Everything the tray shows.
#[derive(Clone, Debug)]
pub struct TraySpec {
    /// picture shown in the tray
    pub icon: TrayIcon,
    /// shown on hover (Windows keeps the first 127 characters)
    pub tooltip: String,
    /// right-click menu (native popup); empty = none, the app gets `TrayEvent::RightClick`
    pub menu: Vec<TrayItem>,
}

impl TraySpec {
    /// A tray icon with `icon` and `tooltip` and no menu.
    pub fn new(icon: TrayIcon, tooltip: impl Into<String>) -> Self {
        TraySpec {
            icon,
            tooltip: tooltip.into(),
            menu: Vec::new(),
        }
    }

    /// Set the right-click menu items.
    pub fn menu(mut self, items: Vec<TrayItem>) -> Self {
        self.menu = items;
        self
    }
}

/// What the user did with the tray icon (see `App::tray_event`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// left click
    Click,
    /// left double click
    DoubleClick,
    /// middle click
    MiddleClick,
    /// right click (the menu, if any, was shown first)
    RightClick,
    /// a balloon / toast sent with `Tray::notify` was clicked
    BalloonClick,
    /// a menu item was chosen
    Menu(u16),
}

/// What the backend provides.
pub trait TrayControl {
    /// Show the icon (or update it); `None` removes it.
    fn set(&self, spec: Option<&TraySpec>);
    /// A balloon / toast notification from the icon.
    fn notify(&self, _title: &str, _text: &str) {}
}

thread_local! {
    static CONTROL: RefCell<Option<Box<dyn TrayControl>>> = const { RefCell::new(None) };
    static SPEC: RefCell<Option<TraySpec>> = const { RefCell::new(None) };
}

/// Install the backend's tray implementation, applying an icon requested earlier.
pub fn set_tray_control(c: Box<dyn TrayControl>) {
    // an icon asked for before the window existed (in `main`) appears now
    if let Some(spec) = SPEC.with(|s| s.borrow().clone()) {
        c.set(Some(&spec));
    }
    CONTROL.with(|t| *t.borrow_mut() = Some(c));
}

/// Handle to the tray icon (zero-sized; see the module docs). With no backend installed
/// (headless tests) every call only remembers the state.
#[derive(Clone, Copy, Debug)]
pub struct Tray;

/// The handle to the tray icon.
pub fn tray() -> Tray {
    Tray
}

impl Tray {
    fn apply(&self, spec: Option<TraySpec>) {
        CONTROL.with(|c| {
            if let Some(c) = &*c.borrow() {
                c.set(spec.as_ref());
            }
        });
        SPEC.with(|s| *s.borrow_mut() = spec);
    }

    fn edit(&self, f: impl FnOnce(&mut TraySpec)) {
        let Some(mut spec) = SPEC.with(|s| s.borrow().clone()) else {
            return;
        };
        f(&mut spec);
        self.apply(Some(spec));
    }

    /// Show the icon, or replace what it shows.
    pub fn show(&self, spec: TraySpec) {
        self.apply(Some(spec));
    }

    /// Remove the icon.
    pub fn hide(&self) {
        self.apply(None);
    }

    /// Whether the icon is currently shown.
    pub fn is_visible(&self) -> bool {
        SPEC.with(|s| s.borrow().is_some())
    }

    /// Change one part of a visible icon (no effect while hidden).
    pub fn set_tooltip(&self, tooltip: impl Into<String>) {
        let t = tooltip.into();
        self.edit(|s| s.tooltip = t);
    }

    /// Replace the icon.
    pub fn set_icon(&self, icon: TrayIcon) {
        self.edit(|s| s.icon = icon);
    }

    /// Replace the right-click menu.
    pub fn set_menu(&self, items: Vec<TrayItem>) {
        self.edit(|s| s.menu = items);
    }

    /// A balloon notification (a toast on Windows 10/11) from the icon. Needs it to be visible.
    pub fn notify(&self, title: &str, text: &str) {
        CONTROL.with(|c| {
            if let Some(c) = &*c.borrow() {
                c.notify(title, text);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    struct Fake(Rc<RefCell<Vec<String>>>);
    impl TrayControl for Fake {
        fn set(&self, spec: Option<&TraySpec>) {
            self.0.borrow_mut().push(match spec {
                Some(s) => format!("{}|{}", s.tooltip, s.menu.len()),
                None => "removed".into(),
            });
        }
        fn notify(&self, title: &str, text: &str) {
            self.0.borrow_mut().push(format!("notify:{title}:{text}"));
        }
    }

    #[test]
    fn partial_updates_resend_the_whole_spec() {
        let log = Rc::new(RefCell::new(Vec::new()));
        set_tray_control(Box::new(Fake(log.clone())));
        let t = tray();
        t.set_tooltip("ignored: nothing shown yet");
        assert!(log.borrow().is_empty() && !t.is_visible());
        let icon = TrayIcon::svg("<svg/>", Color::TRANSPARENT);
        t.show(TraySpec::new(icon, "a").menu(vec![TrayItem::new(1, "x")]));
        t.set_tooltip("b");
        t.set_menu(vec![TrayItem::new(1, "x"), TrayItem::separator()]);
        t.notify("t", "x");
        t.hide();
        assert_eq!(
            *log.borrow(),
            ["a|1", "b|1", "b|2", "notify:t:x", "removed"]
        );
        assert!(!t.is_visible());
    }

    fn img(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> TrayIcon {
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                v.extend(f(x, y));
            }
        }
        TrayIcon::image(crate::Image::from_rgba(w, h, v).unwrap())
    }

    #[test]
    fn a_large_icon_is_averaged_not_sampled() {
        // 16x16 checkerboard of red and transparent, down to 8x8: every pixel is half-covered
        // red, and the color stays red (transparent pixels do not darken it)
        let i = img(16, 16, |x, y| {
            if (x + y) % 2 == 0 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 0, 0]
            }
        });
        let out = i.rgba(8);
        for p in out.chunks_exact(4) {
            assert_eq!(p[..3], [255, 0, 0]);
            assert!((126..=129).contains(&p[3]), "alpha {}", p[3]);
        }
    }

    #[test]
    fn a_small_icon_is_enlarged_by_repeating_pixels() {
        let i = img(2, 2, |x, y| [(x * 100) as u8, (y * 100) as u8, 0, 255]);
        let out = i.rgba(8);
        assert_eq!(out.len(), 8 * 8 * 4);
        assert_eq!(out[..4], [0, 0, 0, 255]); // top-left stays the top-left source pixel
        let last = (8 * 8 - 1) * 4;
        assert_eq!(out[last..last + 4], [100, 100, 0, 255]);
    }
}
