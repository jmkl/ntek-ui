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

impl TrayIcon {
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
}
