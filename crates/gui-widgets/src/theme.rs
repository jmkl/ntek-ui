//! Color palettes. Widgets read the current palette while building their view, so switching
//! is `theme::set(Theme::Light)` inside `update` — the next `view()` picks it up.
//!
//! Use the accessors (`theme::accent()`, `theme::surface()`, ...) in your own views to follow
//! the theme too. To re-skin, edit the two `Palette` constants below.

use std::cell::Cell;

use gui_core::{Color, rgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub surface: Color,
    pub surface_hi: Color,
    pub surface_hover: Color,
    pub surface_lo: Color,
    pub surface_deep: Color,
    pub border: Color,
    pub border_hi: Color,
    pub text: Color,
    pub muted: Color,
    pub disabled_text: Color,
    pub accent: Color,
    pub accent_hi: Color,
    pub accent_lo: Color,
    pub focus: Color,
    pub danger: Color,
    pub danger_hi: Color,
    pub danger_lo: Color,
    pub success: Color,
    pub warning: Color,
    /// shadow color for elevated surfaces
    pub shadow: Color,
}

/// Slate + blue, dark.
pub const DARK: Palette = Palette {
    bg: rgb(0x0f172a),
    surface: rgb(0x1e293b),
    surface_hi: rgb(0x334155),
    surface_hover: rgb(0x475569),
    surface_lo: rgb(0x172033),
    surface_deep: rgb(0x0b1220),
    border: rgb(0x334155),
    border_hi: rgb(0x64748b),
    text: rgb(0xe2e8f0),
    muted: rgb(0x94a3b8),
    disabled_text: rgb(0x64748b),
    accent: rgb(0x3b82f6),
    accent_hi: rgb(0x60a5fa),
    accent_lo: rgb(0x2563eb),
    focus: rgb(0x93c5fd),
    danger: rgb(0xef4444),
    danger_hi: rgb(0xf87171),
    danger_lo: rgb(0xdc2626),
    success: rgb(0x22c55e),
    warning: rgb(0xf59e0b),
    shadow: Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.45,
    },
};

/// Slate + blue, light.
pub const LIGHT: Palette = Palette {
    bg: rgb(0xf1f5f9),
    surface: rgb(0xffffff),
    surface_hi: rgb(0xe2e8f0),
    surface_hover: rgb(0xcbd5e1),
    surface_lo: rgb(0xf8fafc),
    surface_deep: rgb(0xe2e8f0),
    border: rgb(0xcbd5e1),
    border_hi: rgb(0x94a3b8),
    text: rgb(0x0f172a),
    muted: rgb(0x64748b),
    disabled_text: rgb(0x94a3b8),
    accent: rgb(0x2563eb),
    accent_hi: rgb(0x3b82f6),
    accent_lo: rgb(0x1d4ed8),
    focus: rgb(0x60a5fa),
    danger: rgb(0xdc2626),
    danger_hi: rgb(0xef4444),
    danger_lo: rgb(0xb91c1c),
    success: rgb(0x16a34a),
    warning: rgb(0xd97706),
    shadow: Color {
        r: 0.06,
        g: 0.09,
        b: 0.16,
        a: 0.22,
    },
};

thread_local! {
    static CURRENT: Cell<Theme> = const { Cell::new(Theme::Dark) };
}

/// Switch the palette (also the window's clear color). Takes effect on the next `view()`.
pub fn set(t: Theme) {
    CURRENT.with(|c| c.set(t));
    gui_core::set_clear_color(palette().bg);
    // title bar and system backdrop follow
    gui_core::window().set_dark_mode(t == Theme::Dark);
}

pub fn current() -> Theme {
    CURRENT.with(|c| c.get())
}

pub fn toggle() {
    set(match current() {
        Theme::Dark => Theme::Light,
        Theme::Light => Theme::Dark,
    });
}

pub fn palette() -> Palette {
    match current() {
        Theme::Dark => DARK,
        Theme::Light => LIGHT,
    }
}

macro_rules! accessors {
    ($($name:ident),* $(,)?) => { $(
        #[inline]
        pub fn $name() -> Color {
            palette().$name
        }
    )* };
}

accessors!(
    bg,
    surface,
    surface_hi,
    surface_hover,
    surface_lo,
    surface_deep,
    border,
    border_hi,
    text,
    muted,
    disabled_text,
    accent,
    accent_hi,
    accent_lo,
    focus,
    danger,
    danger_hi,
    danger_lo,
    success,
    warning,
    shadow,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_changes_every_accessor_and_the_clear_color() {
        set(Theme::Dark);
        assert_eq!(bg(), DARK.bg);
        assert_eq!(gui_core::clear_color(), DARK.bg);
        toggle();
        assert_eq!(current(), Theme::Light);
        assert_eq!(text(), LIGHT.text);
        assert_eq!(gui_core::clear_color(), LIGHT.bg);
        set(Theme::Dark);
    }
}
