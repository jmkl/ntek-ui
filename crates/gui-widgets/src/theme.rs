//! Themes. A theme is a set of DaisyUI-style semantic colors (`primary`, `base-100`,
//! `error-content`, ...) plus a few metrics (corner radii, control height, border width).
//! Widgets read the current theme while building their view, so switching is
//! `theme::apply("light")` inside `update`: the next `view()` picks it up.
//!
//! ```ignore
//! use gui::widgets::theme::{self as t, color};
//! div().bg(color::primary()).text_color(color::primary_content())
//! ```
//!
//! Define your own once at startup, then switch by name:
//!
//! ```ignore
//! t::define(t::ThemeDef {
//!     name: "brand".into(),
//!     dark: true,
//!     colors: t::Tokens { primary: rgb(0xff5a5f), ..t::Tokens::dark() },
//!     metrics: t::Metrics { radius_field: 3.0, ..t::Metrics::default() },
//!     ..t::ThemeDef::dark()
//! });
//! t::apply("brand");
//! ```
//!
//! Built in: `dark`, `light`, `ocean` (dark), `sand` (light), `glass` / `glass-light` (popups,
//! toasts and selected tabs are frosted glass). The flat accessors
//! (`theme::surface()`, `theme::muted()`, `theme::accent()` = primary, `theme::danger()` =
//! error, ...) are derived from the tokens for the widgets' own use and still work.

use std::cell::{Cell, RefCell};

use gui_core::{Color, rgb};
use gui_style::StyleRefinement;

/// The 20 DaisyUI semantic colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    /// main brand color: primary actions, focus, selection
    pub primary: Color,
    /// text and icons on `primary`
    pub primary_content: Color,
    /// second brand color
    pub secondary: Color,
    /// text and icons on `secondary`
    pub secondary_content: Color,
    /// third brand color, for highlights
    pub accent: Color,
    /// text and icons on `accent`
    pub accent_content: Color,
    /// neutral dark (or light) color for non-colored controls
    pub neutral: Color,
    /// text and icons on `neutral`
    pub neutral_content: Color,
    /// the page
    pub base_100: Color,
    /// raised surfaces (cards, panels)
    pub base_200: Color,
    /// borders, the most raised
    pub base_300: Color,
    /// text on the base colors
    pub base_content: Color,
    /// informational messages
    pub info: Color,
    /// text and icons on `info`
    pub info_content: Color,
    /// success and confirmation
    pub success: Color,
    /// text and icons on `success`
    pub success_content: Color,
    /// warnings and caution
    pub warning: Color,
    /// text and icons on `warning`
    pub warning_content: Color,
    /// errors and destructive actions
    pub error: Color,
    /// text and icons on `error`
    pub error_content: Color,
}

impl Tokens {
    /// Slate + blue, dark.
    pub const fn dark() -> Tokens {
        Tokens {
            primary: rgb(0x3b82f6),
            primary_content: rgb(0xffffff),
            secondary: rgb(0x8b5cf6),
            secondary_content: rgb(0xffffff),
            accent: rgb(0x14b8a6),
            accent_content: rgb(0x042f2e),
            neutral: rgb(0x334155),
            neutral_content: rgb(0xe2e8f0),
            base_100: rgb(0x0f172a),
            base_200: rgb(0x1e293b),
            base_300: rgb(0x334155),
            base_content: rgb(0xe2e8f0),
            info: rgb(0x38bdf8),
            info_content: rgb(0x082f49),
            success: rgb(0x22c55e),
            success_content: rgb(0x052e16),
            warning: rgb(0xf59e0b),
            warning_content: rgb(0x451a03),
            error: rgb(0xef4444),
            error_content: rgb(0xffffff),
        }
    }

    /// Slate + blue, light.
    pub const fn light() -> Tokens {
        Tokens {
            primary: rgb(0x2563eb),
            primary_content: rgb(0xffffff),
            secondary: rgb(0x7c3aed),
            secondary_content: rgb(0xffffff),
            accent: rgb(0x0d9488),
            accent_content: rgb(0xffffff),
            neutral: rgb(0x1e293b),
            neutral_content: rgb(0xf1f5f9),
            base_100: rgb(0xf1f5f9),
            base_200: rgb(0xffffff),
            base_300: rgb(0xcbd5e1),
            base_content: rgb(0x0f172a),
            info: rgb(0x0284c7),
            info_content: rgb(0xffffff),
            success: rgb(0x16a34a),
            success_content: rgb(0xffffff),
            warning: rgb(0xd97706),
            warning_content: rgb(0xffffff),
            error: rgb(0xdc2626),
            error_content: rgb(0xffffff),
        }
    }
}

/// Sizes that give a theme its shape. Radii and `field_h` are in the 4px spacing scale like
/// `.rounded(1.5)` / `.h(9.0)`; `border_width` and `text_base` are px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// cards, panels, menus, popups
    pub radius_box: f32,
    /// buttons, inputs, selects, tabs
    pub radius_field: f32,
    /// checkboxes, toggles, small chips
    pub radius_selector: f32,
    /// outline width of focus rings and bordered controls
    pub border_width: f32,
    /// height of buttons and inputs
    pub field_h: f32,
    /// body text size
    pub text_base: f32,
    /// how much each `Size` step (`Xs` .. `Xl`) changes heights, paddings and control boxes:
    /// `Lg` is `1 + size_scale` times `Md`, `Xl` `1 + 2 * size_scale`, `Sm` `1 - size_scale`...
    /// Text grows 60% as fast. 0 turns sizes off.
    pub size_scale: f32,
}

impl Default for Metrics {
    fn default() -> Self {
        Metrics {
            radius_box: 2.0,
            radius_field: 1.5,
            radius_selector: 1.0,
            border_width: 2.0,
            field_h: 9.0,
            text_base: 14.0,
            size_scale: 0.2,
        }
    }
}

/// A complete theme: name, light/dark flag, colors, metrics, shadow and optional glass. Register with `define`, activate with `apply`.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeDef {
    /// the name `apply` takes
    pub name: String,
    /// dark themes get a dark title bar, and lighten (not darken) hover shades
    pub dark: bool,
    /// the semantic colors
    pub colors: Tokens,
    /// radii, control height, border width, text size
    pub metrics: Metrics,
    /// shadow color of elevated surfaces
    pub shadow: Color,
    /// `Some`: popups (menus, dropdowns, dialogs), toasts and selected tabs are frosted glass
    /// with these settings instead of solid surfaces (`glass()`, `glass_surface`). Pick
    /// readable tokens for what shows through; the theme's `dark` picks the glass tint.
    pub glass: Option<gui_core::GlassParams>,
    /// `Some(a)`: the surfaces (cards, panels, inputs, wells, borders, hover shades) are drawn
    /// translucent, `a` (0..=1) being how much of the base color shows, so a window that is
    /// glass over the desktop shows through its own widgets. Use with `Glass::..desktop()` /
    /// `fill_window()` on the root; see `ThemeDef::translucent`.
    pub surface_alpha: Option<f32>,
}

impl ThemeDef {
    /// This theme with translucent surfaces (`surface_alpha`) and glass popups, for a window
    /// that is itself glass. `alpha` about 0.35 .. 0.6 reads well; give it a new `name` before
    /// `define` if the original should stay registered.
    pub fn translucent(mut self, alpha: f32) -> ThemeDef {
        self.surface_alpha = Some(alpha.clamp(0.0, 1.0));
        self.glass
            .get_or_insert_with(gui_core::GlassParams::default);
        self
    }
    /// The built-in `dark` theme.
    pub fn dark() -> ThemeDef {
        ThemeDef {
            name: "dark".into(),
            glass: None,
            surface_alpha: None,
            dark: true,
            colors: Tokens::dark(),
            metrics: Metrics::default(),
            shadow: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.45,
            },
        }
    }
    /// The built-in `light` theme.
    pub fn light() -> ThemeDef {
        ThemeDef {
            name: "light".into(),
            glass: None,
            surface_alpha: None,
            dark: false,
            colors: Tokens::light(),
            metrics: Metrics::default(),
            shadow: Color {
                r: 0.06,
                g: 0.09,
                b: 0.16,
                a: 0.22,
            },
        }
    }
    /// Dark frosted glass popups over the dark palette.
    fn glass_dark() -> ThemeDef {
        ThemeDef {
            name: "glass".into(),
            glass: Some(gui_core::GlassParams::default()),
            surface_alpha: None,
            ..ThemeDef::dark()
        }
    }
    /// Light frosted glass popups over the light palette.
    fn glass_light() -> ThemeDef {
        ThemeDef {
            name: "glass-light".into(),
            glass: Some(gui_core::GlassParams::default()),
            surface_alpha: None,
            ..ThemeDef::light()
        }
    }
    fn ocean() -> ThemeDef {
        ThemeDef {
            name: "ocean".into(),
            glass: None,
            surface_alpha: None,
            dark: true,
            colors: Tokens {
                primary: rgb(0x22d3ee),
                primary_content: rgb(0x04222b),
                secondary: rgb(0x6366f1),
                accent: rgb(0xf472b6),
                accent_content: rgb(0x2a0a1b),
                neutral: rgb(0x16313f),
                neutral_content: rgb(0xd5eef7),
                base_100: rgb(0x07161f),
                base_200: rgb(0x0e2431),
                base_300: rgb(0x1b3a4b),
                base_content: rgb(0xd5eef7),
                ..Tokens::dark()
            },
            metrics: Metrics {
                radius_field: 2.5,
                radius_box: 3.0,
                ..Metrics::default()
            },
            shadow: Color {
                r: 0.0,
                g: 0.04,
                b: 0.07,
                a: 0.55,
            },
        }
    }
    fn sand() -> ThemeDef {
        ThemeDef {
            name: "sand".into(),
            glass: None,
            surface_alpha: None,
            dark: false,
            colors: Tokens {
                primary: rgb(0xc2410c),
                secondary: rgb(0x0f766e),
                accent: rgb(0xb45309),
                neutral: rgb(0x44403c),
                neutral_content: rgb(0xfafaf9),
                base_100: rgb(0xf5efe6),
                base_200: rgb(0xfffaf2),
                base_300: rgb(0xe0d4c2),
                base_content: rgb(0x292524),
                ..Tokens::light()
            },
            metrics: Metrics {
                radius_field: 1.0,
                radius_box: 1.5,
                radius_selector: 0.5,
                ..Metrics::default()
            },
            shadow: Color {
                r: 0.16,
                g: 0.1,
                b: 0.04,
                a: 0.2,
            },
        }
    }
}

/// The two original themes, kept for `set` / `toggle` / `current` callers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Theme {
    /// dark palette
    #[default]
    Dark,
    /// light palette
    Light,
}

// ------------------------------------------------------------------ registry

struct State {
    themes: Vec<ThemeDef>,
    current: ThemeDef,
    palette: Palette,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new({
        let cur = ThemeDef::dark();
        State {
            themes: vec![
                ThemeDef::dark(),
                ThemeDef::light(),
                ThemeDef::ocean(),
                ThemeDef::sand(),
                ThemeDef::glass_dark(),
                ThemeDef::glass_light(),
            ],
            palette: Palette::derive(&cur),
            current: cur,
        }
    });
    /// bumped on every switch/define, for cheap "did the theme change" checks
    static EPOCH: Cell<u32> = const { Cell::new(0) };
}

/// Register a theme (replacing one with the same name; re-applies it if it is the current one).
pub fn define(def: ThemeDef) {
    let reapply = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let name = def.name.clone();
        match s.themes.iter_mut().find(|t| t.name == name) {
            Some(t) => *t = def,
            None => s.themes.push(def),
        }
        s.current.name == name
    });
    if reapply {
        apply_current();
    }
}

/// Names of the registered themes, built-ins first.
pub fn names() -> Vec<String> {
    STATE.with(|s| s.borrow().themes.iter().map(|t| t.name.clone()).collect())
}

/// Switch to the registered theme `name` (also the window's clear color and title bar mode).
/// Returns false, changing nothing, if there is none. Takes effect on the next `view()`.
pub fn apply(name: &str) -> bool {
    let found = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let t = s.themes.iter().find(|t| t.name == name).cloned()?;
        s.palette = Palette::derive(&t);
        s.current = t;
        Some(())
    });
    if found.is_some() {
        apply_current();
    }
    found.is_some()
}

/// Re-derive the palette and tell the window (the theme or the HyperGlass switch changed).
pub(crate) fn refresh() {
    apply_current();
}

fn apply_current() {
    // follow the system's accessibility settings from here on (one listener per thread)
    gui_core::on_accessibility_change(refresh);
    let (bg, dark, toast) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        // re-derive: `define` may have replaced the current theme's definition
        let cur = s.themes.iter().find(|t| t.name == s.current.name).cloned();
        if let Some(c) = cur {
            s.current = c;
        }
        s.palette = Palette::derive(&s.current);
        let (c, m) = (s.current.colors, s.current.metrics);
        let toast = gui_ui::ToastTheme {
            bg: c.base_200,
            fg: c.base_content,
            border: c.base_300,
            info: c.info,
            success: c.success,
            warning: c.warning,
            error: c.error,
            radius: m.radius_box,
            shadow: gui_core::Color::hex(0x000000),
            glass: s
                .current
                .glass
                .filter(|_| !gui_core::accessibility().reduce_transparency)
                .map(|p| gui_style::Glass::pane().params(p).dark(s.current.dark)),
        };
        (s.palette.bg, s.current.dark, toast)
    });
    gui_ui::set_toast_theme(toast);
    EPOCH.with(|e| e.set(e.get().wrapping_add(1)));
    gui_core::set_clear_color(bg);
    // title bar and system backdrop follow
    gui_core::window().set_dark_mode(dark);
}

/// The glass the current theme asks for (`ThemeDef::glass`), `None` for solid themes.
pub fn glass() -> Option<gui_style::Glass> {
    if crate::hyper::active() {
        return Some(crate::hyper::pane());
    }
    if gui_core::accessibility().reduce_transparency {
        return None;
    }
    STATE.with(|s| {
        let s = s.borrow();
        s.current
            .glass
            .map(|p| gui_style::Glass::pane().params(p).dark(s.current.dark))
    })
}

/// A popup / panel surface: frosted glass when the theme is a glass theme (no solid fill),
/// otherwise `el` as it is (keep its `bg`). Each glass surface under another costs the
/// renderer a backdrop copy, so use it for the few things that float, not for every box.
pub fn glass_surface<M>(el: gui_ui::Element<M>) -> gui_ui::Element<M> {
    use gui_style::Styled;
    match glass() {
        Some(g) => el.glass_with(g).bg(Color::TRANSPARENT),
        None => el,
    }
}

/// The current theme's definition.
pub fn current_def() -> ThemeDef {
    STATE.with(|s| s.borrow().current.clone())
}

/// The name of the current theme.
pub fn current_name() -> String {
    STATE.with(|s| s.borrow().current.name.clone())
}

/// Changes whenever the theme is switched or redefined.
pub fn epoch() -> u32 {
    EPOCH.with(|e| e.get())
}

/// Switch between the two original themes.
pub fn set(t: Theme) {
    apply(match t {
        Theme::Dark => "dark",
        Theme::Light => "light",
    });
}

/// `Dark` when the current theme is dark (custom themes count by their `dark` flag).
pub fn current() -> Theme {
    if STATE.with(|s| s.borrow().current.dark) {
        Theme::Dark
    } else {
        Theme::Light
    }
}

/// Dark <-> light: a dark theme switches to `light`, a light one to `dark`.
pub fn toggle() {
    set(match current() {
        Theme::Dark => Theme::Light,
        Theme::Light => Theme::Dark,
    });
}

// ------------------------------------------------------------------ colors

/// The DaisyUI colors of the current theme as functions: `color::primary()`.
pub mod color {
    use super::*;
    macro_rules! tokens {
        ($($name:ident),* $(,)?) => { $(
            /// The current theme's color of this name.
            #[inline]
            pub fn $name() -> Color {
                STATE.with(|s| s.borrow().current.colors.$name)
            }
        )* };
    }
    tokens!(
        primary,
        primary_content,
        secondary,
        secondary_content,
        accent,
        accent_content,
        neutral,
        neutral_content,
        base_100,
        base_200,
        base_300,
        base_content,
        info,
        info_content,
        success,
        success_content,
        warning,
        warning_content,
        error,
        error_content,
    );
}

/// A DaisyUI color name, for choosing colors by value instead of by function.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorName {
    /// `Tokens::primary`
    Primary,
    /// `Tokens::primary_content`
    PrimaryContent,
    /// `Tokens::secondary`
    Secondary,
    /// `Tokens::secondary_content`
    SecondaryContent,
    /// `Tokens::accent`
    Accent,
    /// `Tokens::accent_content`
    AccentContent,
    /// `Tokens::neutral`
    Neutral,
    /// `Tokens::neutral_content`
    NeutralContent,
    /// `Tokens::base_100`
    Base100,
    /// `Tokens::base_200`
    Base200,
    /// `Tokens::base_300`
    Base300,
    /// `Tokens::base_content`
    BaseContent,
    /// `Tokens::info`
    Info,
    /// `Tokens::info_content`
    InfoContent,
    /// `Tokens::success`
    Success,
    /// `Tokens::success_content`
    SuccessContent,
    /// `Tokens::warning`
    Warning,
    /// `Tokens::warning_content`
    WarningContent,
    /// `Tokens::error`
    Error,
    /// `Tokens::error_content`
    ErrorContent,
}

impl ColorName {
    /// Every name, in `Tokens` field order.
    pub const ALL: [ColorName; 20] = [
        ColorName::Primary,
        ColorName::PrimaryContent,
        ColorName::Secondary,
        ColorName::SecondaryContent,
        ColorName::Accent,
        ColorName::AccentContent,
        ColorName::Neutral,
        ColorName::NeutralContent,
        ColorName::Base100,
        ColorName::Base200,
        ColorName::Base300,
        ColorName::BaseContent,
        ColorName::Info,
        ColorName::InfoContent,
        ColorName::Success,
        ColorName::SuccessContent,
        ColorName::Warning,
        ColorName::WarningContent,
        ColorName::Error,
        ColorName::ErrorContent,
    ];

    /// The DaisyUI spelling: `"primary-content"`, `"base-100"`.
    pub fn name(self) -> &'static str {
        match self {
            ColorName::Primary => "primary",
            ColorName::PrimaryContent => "primary-content",
            ColorName::Secondary => "secondary",
            ColorName::SecondaryContent => "secondary-content",
            ColorName::Accent => "accent",
            ColorName::AccentContent => "accent-content",
            ColorName::Neutral => "neutral",
            ColorName::NeutralContent => "neutral-content",
            ColorName::Base100 => "base-100",
            ColorName::Base200 => "base-200",
            ColorName::Base300 => "base-300",
            ColorName::BaseContent => "base-content",
            ColorName::Info => "info",
            ColorName::InfoContent => "info-content",
            ColorName::Success => "success",
            ColorName::SuccessContent => "success-content",
            ColorName::Warning => "warning",
            ColorName::WarningContent => "warning-content",
            ColorName::Error => "error",
            ColorName::ErrorContent => "error-content",
        }
    }

    /// The color for a name like `"primary"` or `"base-100"`, if it is one.
    pub fn parse(name: &str) -> Option<ColorName> {
        ColorName::ALL.into_iter().find(|c| c.name() == name)
    }

    /// The color in the current theme.
    pub fn color(self) -> Color {
        STATE.with(|s| self.in_theme(&s.borrow().current))
    }

    /// The color in the given theme rather than the current one.
    pub fn in_theme(self, t: &ThemeDef) -> Color {
        let c = &t.colors;
        match self {
            ColorName::Primary => c.primary,
            ColorName::PrimaryContent => c.primary_content,
            ColorName::Secondary => c.secondary,
            ColorName::SecondaryContent => c.secondary_content,
            ColorName::Accent => c.accent,
            ColorName::AccentContent => c.accent_content,
            ColorName::Neutral => c.neutral,
            ColorName::NeutralContent => c.neutral_content,
            ColorName::Base100 => c.base_100,
            ColorName::Base200 => c.base_200,
            ColorName::Base300 => c.base_300,
            ColorName::BaseContent => c.base_content,
            ColorName::Info => c.info,
            ColorName::InfoContent => c.info_content,
            ColorName::Success => c.success,
            ColorName::SuccessContent => c.success_content,
            ColorName::Warning => c.warning,
            ColorName::WarningContent => c.warning_content,
            ColorName::Error => c.error,
            ColorName::ErrorContent => c.error_content,
        }
    }

    /// The matching `-content` color for a base color name (itself for `-content` names).
    pub fn content(self) -> ColorName {
        match self {
            ColorName::Primary => ColorName::PrimaryContent,
            ColorName::Secondary => ColorName::SecondaryContent,
            ColorName::Accent => ColorName::AccentContent,
            ColorName::Neutral => ColorName::NeutralContent,
            ColorName::Info => ColorName::InfoContent,
            ColorName::Success => ColorName::SuccessContent,
            ColorName::Warning => ColorName::WarningContent,
            ColorName::Error => ColorName::ErrorContent,
            ColorName::Base100 | ColorName::Base200 | ColorName::Base300 => ColorName::BaseContent,
            other => other,
        }
    }
}

/// A color of the current theme by its DaisyUI name (`"primary"`, `"base-100"`).
pub fn color_named(name: &str) -> Option<Color> {
    ColorName::parse(name).map(ColorName::color)
}

/// `a` mixed `k` (0..1) of the way toward `b`.
pub fn mix(a: Color, b: Color, k: f32) -> Color {
    a.lerp(b, k.clamp(0.0, 1.0))
}

/// `c` mixed `k` (0..1) of the way toward white.
pub fn lighten(c: Color, k: f32) -> Color {
    mix(c, Color::WHITE, k)
}

/// `c` mixed `k` (0..1) of the way toward black.
pub fn darken(c: Color, k: f32) -> Color {
    mix(c, rgb(0x000000), k)
}

// ------------------------------------------------------------------ style classes

type ClassFn = std::rc::Rc<dyn Fn() -> StyleRefinement>;

thread_local! {
    static CLASSES: RefCell<std::collections::HashMap<String, ClassFn>> = Default::default();
}

/// Name a reusable style. `f` runs each time the class is used, so it can read the current
/// theme: `define_class("card", || StyleRefinement::default().bg(color::base_200()).rounded(radius_box()))`.
/// Use it with `element.apply(&theme::class("card"))`.
pub fn define_class(name: impl Into<String>, f: impl Fn() -> StyleRefinement + 'static) {
    CLASSES.with(|c| c.borrow_mut().insert(name.into(), std::rc::Rc::new(f)));
}

/// The style registered under `name` (empty if there is none), evaluated now.
pub fn class(name: &str) -> StyleRefinement {
    let f = CLASSES.with(|c| c.borrow().get(name).cloned());
    f.map(|f| f()).unwrap_or_default()
}

// ------------------------------------------------------------------ metrics

macro_rules! metrics {
    ($($name:ident),* $(,)?) => { $(
        /// The current theme's metric of this name (see `Metrics`).
        #[inline]
        pub fn $name() -> f32 {
            STATE.with(|s| s.borrow().current.metrics.$name)
        }
    )* };
}
metrics!(border_width, field_h, text_base);

/// Corner radius of cards, panels and dialogs (HyperGlass: rounder).
#[inline]
pub fn radius_box() -> f32 {
    if crate::hyper::active() {
        return crate::hyper::set().radius_box;
    }
    STATE.with(|s| s.borrow().current.metrics.radius_box)
}

/// Corner radius of fields and controls (HyperGlass: rounder).
#[inline]
pub fn radius_field() -> f32 {
    if crate::hyper::active() {
        return crate::hyper::set().radius_field;
    }
    STATE.with(|s| s.borrow().current.metrics.radius_field)
}

/// Corner radius of selectors: checkboxes, toggles, radios, badges (HyperGlass: capsule).
#[inline]
pub fn radius_selector() -> f32 {
    if crate::hyper::active() {
        return crate::hyper::set().radius_field;
    }
    STATE.with(|s| s.borrow().current.metrics.radius_selector)
}

// ------------------------------------------------------------------ sizes

/// Control size, like Tailwind / daisyUI's `xs sm md lg xl`. `Md` is the theme's own size.
/// Set it for a whole subtree with `.sized(Size::Lg)` (the density cascades down; a
/// descendant's own value wins).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Size {
    /// smallest: two steps below `Md`
    Xs,
    /// one step below `Md`
    Sm,
    /// the theme's own size (default)
    #[default]
    Md,
    /// one step above `Md`
    Lg,
    /// largest: two steps above `Md`
    Xl,
}

impl Size {
    /// -2 ..= 2
    pub fn step(self) -> i32 {
        match self {
            Size::Xs => -2,
            Size::Sm => -1,
            Size::Md => 0,
            Size::Lg => 1,
            Size::Xl => 2,
        }
    }

    /// The size for a density step (-2 ..= 2, clamped).
    pub fn from_step(step: i8) -> Size {
        match step {
            i8::MIN..=-2 => Size::Xs,
            -1 => Size::Sm,
            0 => Size::Md,
            1 => Size::Lg,
            _ => Size::Xl,
        }
    }

    /// The density step of this size (what `.density(..)` takes).
    pub fn density(self) -> i8 {
        self.step() as i8
    }

    /// Measurements of this size under the current theme.
    pub fn spec(self) -> SizeSpec {
        let m = STATE.with(|s| s.borrow().current.metrics);
        SizeSpec::new(&m, self)
    }
}

/// The measurements a widget in this place uses: the theme's metrics at the density that
/// cascaded down to it (`.density(..)` on an ancestor; the nearest one wins).
pub fn spec(cx: &gui_ui::WidgetCx) -> SizeSpec {
    Size::from_step(cx.density()).spec()
}

/// Body text size in this place: the text size an ancestor set, else the theme's for the
/// density.
pub fn body_size(cx: &gui_ui::WidgetCx) -> f32 {
    cx.text_size().unwrap_or_else(|| spec(cx).text)
}

/// Small text size (badges, pips) in this place: 85% of the body size.
pub fn small_size(cx: &gui_ui::WidgetCx) -> f32 {
    body_size(cx) * 0.85
}

/// Everything a widget measures, for one `Size`. Lengths named `*_u` are in scale units
/// (4 px) like `.h(..)`; the rest are px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeSpec {
    /// the size these measurements are for
    pub size: Size,
    /// buttons, selects, inputs
    pub field_h: f32,
    /// body text, px
    pub text: f32,
    /// small text (badges, pips), px
    pub text_sm: f32,
    /// horizontal padding of a button
    pub pad_x: f32,
    /// icons inside buttons
    pub icon: f32,
    /// checkbox / radio box
    pub box_u: f32,
    /// the check mark / radio dot
    pub mark: f32,
    /// row of a checkbox / radio / toggle, menu rows, tabs
    pub row_h: f32,
    /// toggle track
    pub track_w: f32,
    /// toggle track height, scale units
    pub track_h: f32,
    /// slider / toggle thumb
    pub thumb: f32,
    /// slider rail thickness
    pub rail: f32,
    /// text input padding, px
    pub input_pad: (f32, f32),
}

impl SizeSpec {
    /// The measurements of `size` under metrics `m`: lengths scale by `1 + step * size_scale`, text 60% as fast.
    pub fn new(m: &Metrics, size: Size) -> SizeSpec {
        let step = size.step() as f32;
        let k = (1.0 + step * m.size_scale).max(0.3);
        let kt = (1.0 + step * m.size_scale * 0.6).max(0.3);
        // half-unit steps (2 px) keep edges on whole pixels
        let u = |v: f32| ((v * k) * 2.0).round() / 2.0;
        SizeSpec {
            size,
            field_h: u(m.field_h),
            text: (m.text_base * kt).round(),
            text_sm: (m.text_base * 0.86 * kt).round(),
            pad_x: u(4.0),
            icon: u(4.5),
            box_u: u(5.0),
            mark: u(3.5),
            row_h: u(8.0),
            track_w: u(9.0),
            track_h: u(5.0),
            thumb: u(4.0),
            rail: u(1.5),
            input_pad: ((8.0 * k).round(), (6.0 * k).round()),
        }
    }
}

// ------------------------------------------------------------------ flat palette

/// The shades the widgets use, derived from the tokens of a theme.
#[derive(Clone, Copy)]
pub struct Palette {
    /// page background (`base_100`)
    pub bg: Color,
    /// raised surfaces (`base_200`)
    pub surface: Color,
    /// more raised surfaces, strong fills (`base_300`)
    pub surface_hi: Color,
    /// surface under the pointer
    pub surface_hover: Color,
    /// between page and surface
    pub surface_lo: Color,
    /// sunken areas such as inputs and wells
    pub surface_deep: Color,
    /// normal border (`base_300`)
    pub border: Color,
    /// stronger border
    pub border_hi: Color,
    /// main text
    pub text: Color,
    /// secondary text
    pub muted: Color,
    /// text of disabled controls
    pub disabled_text: Color,
    /// accent (`primary`)
    pub accent: Color,
    /// accent when hovered
    pub accent_hi: Color,
    /// accent when pressed
    pub accent_lo: Color,
    /// focus ring
    pub focus: Color,
    /// danger (`error`)
    pub danger: Color,
    /// danger when hovered
    pub danger_hi: Color,
    /// danger when pressed
    pub danger_lo: Color,
    /// success color
    pub success: Color,
    /// warning color
    pub warning: Color,
    /// shadow color
    pub shadow: Color,
}

impl Palette {
    /// The shades for theme `t`: surfaces from the base colors, accent and danger with hover and pressed variants.
    pub fn derive(t: &ThemeDef) -> Palette {
        if crate::hyper::active() {
            return crate::hyper::derive(t);
        }
        let c = &t.colors;
        let black = rgb(0x000000);
        // translucent surfaces: each shade keeps `k` of its alpha (k = 1 when opaque)
        let acc = gui_core::accessibility();
        // Reduce Transparency: opaque surfaces
        let a = if acc.reduce_transparency { None } else { t.surface_alpha };
        let fade = |c: Color, k: f32| match a {
            Some(a) => c.with_alpha((a * k).clamp(0.0, 1.0)),
            None => c,
        };
        Palette {
            bg: fade(c.base_100, 0.5),
            surface: fade(c.base_200, 1.0),
            surface_hi: fade(c.base_300, 1.3),
            surface_hover: fade(mix(c.base_300, c.base_content, 0.15), 1.5),
            surface_lo: fade(mix(c.base_100, c.base_200, 0.5), 0.7),
            surface_deep: fade(mix(c.base_100, black, if t.dark { 0.3 } else { 0.06 }), 1.0),
            // High Contrast: borders in the text color
            border: if acc.high_contrast {
                mix(c.base_100, c.base_content, 0.75)
            } else {
                fade(c.base_300, 1.5)
            },
            border_hi: if acc.high_contrast {
                c.base_content
            } else {
                fade(mix(c.base_300, c.base_content, 0.3), 1.8)
            },
            text: c.base_content,
            muted: mix(c.base_content, c.base_100, 0.35),
            disabled_text: mix(c.base_content, c.base_100, 0.55),
            accent: c.primary,
            accent_hi: lighten(c.primary, 0.2),
            accent_lo: darken(c.primary, 0.15),
            focus: lighten(c.primary, 0.45),
            danger: c.error,
            danger_hi: lighten(c.error, 0.2),
            danger_lo: darken(c.error, 0.15),
            success: c.success,
            warning: c.warning,
            shadow: t.shadow,
        }
    }
}

/// The current theme's palette.
pub fn palette() -> Palette {
    STATE.with(|s| s.borrow().palette)
}

macro_rules! accessors {
    ($($name:ident),* $(,)?) => { $(
        /// The current palette's shade of this name.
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
    fn translucent_themes_fade_the_surfaces_but_not_the_text() {
        let solid = Palette::derive(&ThemeDef::dark());
        let glassy = Palette::derive(&ThemeDef::dark().translucent(0.4));
        assert_eq!(solid.surface.a, 1.0);
        assert!((glassy.surface.a - 0.4).abs() < 1e-5);
        assert!(
            glassy.surface_hi.a > glassy.surface.a,
            "raised shades stay stronger"
        );
        assert!(glassy.bg.a < glassy.surface.a);
        assert_eq!(glassy.text, solid.text, "text keeps its color");
        assert_eq!(glassy.accent, solid.accent);
        assert!(
            ThemeDef::dark().translucent(0.4).glass.is_some(),
            "popups become glass too"
        );
    }

    #[test]
    fn glass_themes_turn_popups_and_tabs_into_glass() {
        use gui_ui::Element;
        let glass_cmds = |el: Element<()>| -> usize {
            let mut ui = gui_ui::Ui::new(One(std::cell::RefCell::new(Some(el))));
            let t0 = std::time::Instant::now();
            ui.paint(400.0, 300.0, &mut M, t0);
            // past the pop-in: a node at zero opacity is skipped
            let f = ui.paint(
                400.0,
                300.0,
                &mut M,
                t0 + std::time::Duration::from_millis(200),
            );
            f.cmds
                .iter()
                .filter(|c| matches!(c, gui_core::DrawCmd::Glass { .. }))
                .count()
        };
        assert!(apply("dark"));
        assert!(glass().is_none());
        assert_eq!(glass_cmds(crate::menu(Vec::<Element<()>>::new()).into()), 0);
        assert!(apply("glass"));
        assert!(glass().is_some());
        assert_eq!(
            glass_cmds(crate::menu(Vec::<Element<()>>::new()).into()),
            1,
            "menu is a pane"
        );
        // a tab bar: the pane, plus a lens under the selected tab
        assert_eq!(glass_cmds(crate::tabs(["a", "b"], 1, |_| ()).into()), 2);
        assert!(apply("dark"));
    }

    struct M;
    impl gui_core::TextMeasure for M {
        fn measure(&mut self, _: &str, _: f32) -> (f32, f32) {
            (10.0, 10.0)
        }
    }
    struct One(std::cell::RefCell<Option<gui_ui::Element<()>>>);
    impl gui_ui::App for One {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self, _: &gui_ui::ViewCx) -> gui_ui::Element<()> {
            self.0.borrow_mut().take().unwrap_or_else(gui_ui::div)
        }
    }

    #[test]
    fn switching_changes_every_accessor_and_the_clear_color() {
        set(Theme::Dark);
        assert_eq!(bg(), Tokens::dark().base_100);
        assert_eq!(gui_core::clear_color(), Tokens::dark().base_100);
        toggle();
        assert_eq!(current(), Theme::Light);
        assert_eq!(text(), Tokens::light().base_content);
        assert_eq!(color::primary(), Tokens::light().primary);
        assert_eq!(gui_core::clear_color(), Tokens::light().base_100);
        set(Theme::Dark);
    }

    #[test]
    fn custom_themes_register_apply_and_redefine() {
        let before = epoch();
        define(ThemeDef {
            name: "t-brand".into(),
            colors: Tokens {
                primary: rgb(0xff0000),
                ..Tokens::dark()
            },
            metrics: Metrics {
                radius_field: 3.0,
                ..Metrics::default()
            },
            ..ThemeDef::dark()
        });
        assert!(names().contains(&"t-brand".to_string()));
        assert!(!apply("nope"));
        assert!(apply("t-brand"));
        assert!(epoch() != before);
        assert_eq!(color::primary(), rgb(0xff0000));
        assert_eq!(accent(), rgb(0xff0000), "legacy accent is primary");
        assert_eq!(radius_field(), 3.0);
        // redefining the active theme takes effect immediately
        define(ThemeDef {
            name: "t-brand".into(),
            colors: Tokens {
                primary: rgb(0x00ff00),
                ..Tokens::dark()
            },
            ..ThemeDef::dark()
        });
        assert_eq!(color::primary(), rgb(0x00ff00));
        assert_eq!(radius_field(), 1.5, "metrics came from the new definition");
        set(Theme::Dark);
    }

    #[test]
    fn color_names_round_trip_and_follow_the_theme() {
        for n in ColorName::ALL {
            assert_eq!(ColorName::parse(n.name()), Some(n));
        }
        assert_eq!(ColorName::parse("base-100"), Some(ColorName::Base100));
        assert_eq!(ColorName::Primary.content(), ColorName::PrimaryContent);
        assert_eq!(ColorName::Base300.content(), ColorName::BaseContent);
        apply("sand");
        assert_eq!(color_named("base-100"), Some(rgb(0xf5efe6)));
        assert_eq!(color_named("nonsense"), None);
        assert_eq!(current(), Theme::Light);
        apply("dark");
        assert_eq!(color_named("base-100"), Some(Tokens::dark().base_100));
    }

    #[test]
    fn classes_are_evaluated_against_the_current_theme() {
        use gui_style::Styled;
        define_class("t-box", || StyleRefinement::default().bg(color::primary()));
        apply("dark");
        assert_eq!(class("t-box").bg, Some(Tokens::dark().primary));
        apply("light");
        assert_eq!(class("t-box").bg, Some(Tokens::light().primary));
        assert_eq!(class("missing").bg, None);
        set(Theme::Dark);
    }

    #[test]
    fn every_builtin_has_readable_text_on_its_base() {
        let lum = |c: Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        for n in ["dark", "light", "ocean", "sand"] {
            apply(n);
            let t = current_def();
            let pairs = [
                (t.colors.base_100, t.colors.base_content),
                (t.colors.primary, t.colors.primary_content),
                (t.colors.error, t.colors.error_content),
                (t.colors.neutral, t.colors.neutral_content),
            ];
            for (bg, fg) in pairs {
                assert!((lum(bg) - lum(fg)).abs() > 0.35, "{n}: {bg:?} vs {fg:?}");
            }
        }
        set(Theme::Dark);
    }
}
