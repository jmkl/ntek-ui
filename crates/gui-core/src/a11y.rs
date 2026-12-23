//! The user's accessibility preferences, read from Windows and honored by the library:
//!
//! * **Reduce motion** (Settings → Accessibility → Visual effects → Animation effects off):
//!   transitions and one-shot animations jump to their end state at once. Looping animations
//!   (spinners) keep running, they are feedback, not decoration.
//! * **Reduce transparency** (Transparency effects off): translucent surfaces (`surface_alpha`) draw opaque, so
//!   widgets draw their ordinary opaque look.
//! * **High contrast** (a contrast theme on): borders and separators use the text color.
//!
//! Read the current values with [`accessibility`]. They are set by the platform at startup and
//! when Windows reports a settings change; for testing, the environment variables
//! `GUI_REDUCE_MOTION=1`, `GUI_REDUCE_TRANSPARENCY=1` and `GUI_HIGH_CONTRAST=1` force them on.

use std::cell::Cell;

/// The accessibility preferences in effect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accessibility {
    /// animations should not play
    pub reduce_motion: bool,
    /// translucent materials should be opaque
    pub reduce_transparency: bool,
    /// borders and separators should be clearly visible
    pub high_contrast: bool,
}

fn env(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

fn forced() -> Accessibility {
    Accessibility {
        reduce_motion: env("GUI_REDUCE_MOTION"),
        reduce_transparency: env("GUI_REDUCE_TRANSPARENCY"),
        high_contrast: env("GUI_HIGH_CONTRAST"),
    }
}

thread_local! {
    static A11Y: Cell<Accessibility> = Cell::new(forced());
    static LISTENER: std::cell::RefCell<Option<Box<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

/// Call `f` whenever the preferences change (the theme re-derives its palette there). One
/// listener: a later call replaces it.
pub fn on_accessibility_change(f: impl Fn() + 'static) {
    LISTENER.with(|l| *l.borrow_mut() = Some(Box::new(f)));
}

/// The accessibility preferences in effect now.
pub fn accessibility() -> Accessibility {
    A11Y.with(|a| a.get())
}

/// Set what the system reports (the environment variables still force a preference on). The
/// platform calls this; an app may too, to offer its own switches.
pub fn set_accessibility(a: Accessibility) {
    let f = forced();
    let new = Accessibility {
        reduce_motion: a.reduce_motion || f.reduce_motion,
        reduce_transparency: a.reduce_transparency || f.reduce_transparency,
        high_contrast: a.high_contrast || f.high_contrast,
    };
    if A11Y.with(|c| c.replace(new)) != new {
        // taken out while it runs: it may register itself again
        if let Some(f) = LISTENER.with(|l| l.borrow_mut().take()) {
            f();
            LISTENER.with(|l| {
                let mut l = l.borrow_mut();
                if l.is_none() {
                    *l = Some(f);
                }
            });
        }
    }
}

/// `accessibility().reduce_motion`
pub fn reduce_motion() -> bool {
    accessibility().reduce_motion
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_read() {
        set_accessibility(Accessibility {
            reduce_motion: true,
            ..Default::default()
        });
        assert!(reduce_motion() && !accessibility().high_contrast);
        set_accessibility(Accessibility::default());
        assert!(!reduce_motion());
    }
}
