//! Keyboard shortcuts: a keymap of key combinations bound to actions on named elements.
//!
//! ```ignore
//! fn keys(&self) -> Keymap<Msg> {
//!     Keymap::new()
//!         .bind("/", Action::focus("search"))              // jump to the search box
//!         .bind("down", Action::focus("grid")).typing()      // also while typing in a field
//!         .bind("alt+right", Action::msg(Msg::NextPage)).repeat()
//!         .bind("enter", Action::nav("grid", Nav::Activate))
//! }
//! ```
//! Elements get their names from `.name("search")`.

use std::rc::Rc;

use gui_core::Hotkey;

/// An unparsable hotkey is skipped, not fatal: a typo in a shortcut must not crash the app.
/// It is reported once per spec on stderr (`keys()` runs on every key press).
pub(crate) fn warn_bad_hotkey(spec: &str) {
    thread_local! {
        static SEEN: std::cell::RefCell<std::collections::HashSet<String>> = Default::default();
    }
    if SEEN.with(|s| s.borrow_mut().insert(spec.to_string())) {
        eprintln!(
            "gui: ignoring invalid hotkey {spec:?} (examples: \"ctrl+k\", \"alt+right\", \"/\")"
        );
    }
}

/// Where the cursor of a virtual list / grid should go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    /// one cell left
    Left,
    /// one cell right
    Right,
    /// one row up
    Up,
    /// one row down (onto the last cell if the last row is short)
    Down,
    /// one page of rows up
    PageUp,
    /// one page of rows down
    PageDown,
    /// the first cell
    Home,
    /// the last cell
    End,
    /// run the list's `on_cell_activate` for the cursor cell
    Activate,
}

/// What a shortcut does.
pub enum Action<M> {
    /// Move keyboard focus to the element with this name.
    Focus(String),
    /// Click the element with this name (its click handler; a virtual list runs its
    /// `on_cell_activate`).
    Press(String),
    /// Move the cursor of the virtual list / grid with this name.
    Nav(String, Nav),
    /// Send a message.
    Msg(Rc<dyn Fn() -> M>),
    /// Take focus away from the focused element.
    Blur,
    /// Several actions in order (`Action::chain([Action::Blur, Action::msg(Msg::Go)])`).
    Chain(Vec<Action<M>>),
}

impl<M> Action<M> {
    /// Move keyboard focus to the element named `name`.
    pub fn focus(name: impl Into<String>) -> Self {
        Action::Focus(name.into())
    }

    /// Click the element named `name`.
    pub fn press(name: impl Into<String>) -> Self {
        Action::Press(name.into())
    }

    /// Move the cursor of the virtual list / grid named `name`.
    pub fn nav(name: impl Into<String>, nav: Nav) -> Self {
        Action::Nav(name.into(), nav)
    }

    /// Send `m` (cloned each time the shortcut fires).
    pub fn msg(m: M) -> Self
    where
        M: Clone + 'static,
    {
        Action::Msg(Rc::new(move || m.clone()))
    }

    /// Run these actions one after another, e.g. blur the text field, then send a message.
    pub fn chain(actions: impl IntoIterator<Item = Action<M>>) -> Self {
        Action::Chain(actions.into_iter().collect())
    }

    /// Like `msg` for messages that aren't `Clone`.
    pub fn send(f: impl Fn() -> M + 'static) -> Self {
        Action::Msg(Rc::new(f))
    }
}

pub(crate) struct Bind<M> {
    pub hotkey: Hotkey,
    pub action: Action<M>,
    /// fires while a text field is being typed in, even for a plain key
    pub typing: bool,
    /// fires again while the key is held
    pub repeat: bool,
    /// still fires while a modal overlay (a dialog) is open
    pub global: bool,
}

/// Key combinations and what they do. Return one from `App::keys`; it is asked on every key
/// press, so building it is cheap and may depend on app state (a mode, the current page).
pub struct Keymap<M> {
    pub(crate) binds: Vec<Bind<M>>,
}

impl<M> Default for Keymap<M> {
    fn default() -> Self {
        Keymap { binds: Vec::new() }
    }
}

impl<M> Keymap<M> {
    /// An empty keymap.
    pub fn new() -> Self {
        Self::default()
    }

    fn push(mut self, spec: &str, action: Action<M>) -> Self {
        let Some(hotkey) = Hotkey::parse(spec) else {
            warn_bad_hotkey(spec);
            return self;
        };
        self.binds.push(Bind {
            hotkey,
            action,
            typing: false,
            repeat: false,
            global: false,
        });
        self
    }

    /// Bind a combination. Plain keys (no ctrl / alt) are ignored while a text field has
    /// focus, so `"/"` can focus the search box without being typed into it. Earlier binds win.
    ///
    /// A `spec` that isn't a valid key combination (see `gui_core::Hotkey`) is skipped, with
    /// one warning on stderr, instead of panicking.
    pub fn bind(self, spec: &str, action: Action<M>) -> Self {
        self.push(spec, action)
    }

    /// Make the bind added last also fire while a text field has focus, even for a plain key
    /// (`"down"`, `"esc"`): `.bind("esc", Action::Blur).typing()`. A text field still gets the keys it
    /// uses itself first (cursor keys, editing, Enter), so `typing()` is for keys it leaves alone.
    pub fn typing(mut self) -> Self {
        if let Some(b) = self.binds.last_mut() {
            b.typing = true;
        }
        self
    }

    /// Make the bind added last repeat while the key is held (paging, moving a cursor):
    /// `.bind("pagedown", Action::nav("list", Nav::PageDown)).repeat()`.
    pub fn repeat(mut self) -> Self {
        if let Some(b) = self.binds.last_mut() {
            b.repeat = true;
        }
        self
    }

    /// Make the bind added last fire even while a modal overlay (a dialog) is open. Without it
    /// the keymap is silent behind a dialog (quit, help, ... can opt in):
    /// `.bind("ctrl+q", Action::msg(Msg::Quit)).global()`.
    pub fn global(mut self) -> Self {
        if let Some(b) = self.binds.last_mut() {
            b.global = true;
        }
        self
    }

    /// Add the binds of another keymap after these.
    pub fn merge(mut self, other: Keymap<M>) -> Self {
        self.binds.extend(other.binds);
        self
    }
}

/// Where the cursor goes for `nav` (`None` = nowhere to go). `cur`: the current cell; `cols`:
/// cells per row; `page`: rows per screen.
pub(crate) fn nav_target(
    nav: Nav,
    cur: Option<usize>,
    count: usize,
    cols: usize,
    page: usize,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let last = count - 1;
    let cols = cols.max(1);
    let Some(c) = cur.map(|c| c.min(last)) else {
        // no cursor yet: any movement lands on the first cell (End: the last)
        return Some(if nav == Nav::End { last } else { 0 });
    };
    Some(match nav {
        Nav::Left => c.saturating_sub(1),
        Nav::Right => (c + 1).min(last),
        Nav::Up => {
            if c >= cols {
                c - cols
            } else {
                c
            }
        }
        Nav::Down => {
            if c + cols <= last {
                c + cols
            } else if c / cols < last / cols {
                last // the last row is short: land on its last cell
            } else {
                c
            }
        }
        Nav::PageUp => {
            let back = page.max(1) * cols;
            if c >= back { c - back } else { c % cols }
        }
        Nav::PageDown => {
            let fwd = page.max(1) * cols;
            if c + fwd <= last {
                c + fwd
            } else if c / cols < last / cols {
                last
            } else {
                c
            }
        }
        Nav::Home => 0,
        Nav::End => last,
        Nav::Activate => c,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_navigation() {
        // 10 cells, 4 columns: rows are 0-3, 4-7, 8-9
        let t = |nav, cur| nav_target(nav, cur, 10, 4, 2);
        assert_eq!(t(Nav::Down, None), Some(0));
        assert_eq!(t(Nav::End, None), Some(9));
        assert_eq!(t(Nav::Right, Some(3)), Some(4));
        assert_eq!(t(Nav::Left, Some(0)), Some(0));
        assert_eq!(t(Nav::Up, Some(2)), Some(2));
        assert_eq!(t(Nav::Up, Some(6)), Some(2));
        assert_eq!(t(Nav::Down, Some(5)), Some(9));
        assert_eq!(t(Nav::Down, Some(2)), Some(6));
        assert_eq!(t(Nav::Down, Some(9)), Some(9));
        assert_eq!(t(Nav::PageDown, Some(1)), Some(9));
        assert_eq!(t(Nav::PageUp, Some(9)), Some(1));
        assert_eq!(t(Nav::PageUp, Some(2)), Some(2));
        assert_eq!(t(Nav::Home, Some(7)), Some(0));
        assert_eq!(nav_target(Nav::Down, Some(1), 0, 4, 2), None);
        // a stale cursor past the end is clamped
        assert_eq!(nav_target(Nav::Left, Some(50), 10, 4, 2), Some(8));
    }
}
