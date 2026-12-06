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
//! Built in: `dark`, `light`, `ocean` (dark), `sand` (light). The flat accessors
//! (`theme::surface()`, `theme::muted()`, `theme::accent()` = primary, `theme::danger()` =
//! error, ...) are derived from the tokens for the widgets' own use and still work.

use std::cell::{Cell, RefCell};

use gui_core::{Color, rgb};
use gui_style::StyleRefinement;

/// The 20 DaisyUI semantic colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub primary: Color,
    pub primary_content: Color,
    pub secondary: Color,
    pub secondary_content: Color,
    pub accent: Color,
    pub accent_content: Color,
    pub neutral: Color,
    pub neutral_content: Color,
    /// the page
    pub base_100: Color,
    /// raised surfaces (cards, panels)
    pub base_200: Color,
    /// borders, the most raised
    pub base_300: Color,
    /// text on the base colors
    pub base_content: Color,
    pub info: Color,
    pub info_content: Color,
    pub success: Color,
    pub success_content: Color,
    pub warning: Color,
    pub warning_content: Color,
    pub error: Color,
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

#[derive(Clone, Debug, PartialEq)]
pub struct ThemeDef {
    pub name: String,
    /// dark themes get a dark title bar, and lighten (not darken) hover shades
    pub dark: bool,
    pub colors: Tokens,
    pub metrics: Metrics,
    /// shadow color of elevated surfaces
    pub shadow: Color,
}

impl ThemeDef {
    pub fn dark() -> ThemeDef {
        ThemeDef {
            name: "dark".into(),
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
    pub fn light() -> ThemeDef {
        ThemeDef {
            name: "light".into(),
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
    fn ocean() -> ThemeDef {
        ThemeDef {
            name: "ocean".into(),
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
    #[default]
    Dark,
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
            themes: vec![ThemeDef::dark(), ThemeDef::light(), ThemeDef::ocean(), ThemeDef::sand()],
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

fn apply_current() {
    let (bg, dark) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        // re-derive: `define` may have replaced the current theme's definition
        let cur = s.themes.iter().find(|t| t.name == s.current.name).cloned();
        if let Some(c) = cur {
            s.current = c;
        }
        s.palette = Palette::derive(&s.current);
        (s.palette.bg, s.current.dark)
    });
    EPOCH.with(|e| e.set(e.get().wrapping_add(1)));
    gui_core::set_clear_color(bg);
    // title bar and system backdrop follow
    gui_core::window().set_dark_mode(dark);
}

/// The current theme's definition.
pub fn current_def() -> ThemeDef {
    STATE.with(|s| s.borrow().current.clone())
}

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
    Primary,
    PrimaryContent,
    Secondary,
    SecondaryContent,
    Accent,
    AccentContent,
    Neutral,
    NeutralContent,
    Base100,
    Base200,
    Base300,
    BaseContent,
    Info,
    InfoContent,
    Success,
    SuccessContent,
    Warning,
    WarningContent,
    Error,
    ErrorContent,
}

impl ColorName {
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

    pub fn parse(name: &str) -> Option<ColorName> {
        ColorName::ALL.into_iter().find(|c| c.name() == name)
    }

    /// The color in the current theme.
    pub fn color(self) -> Color {
        STATE.with(|s| self.in_theme(&s.borrow().current))
    }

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

pub fn lighten(c: Color, k: f32) -> Color {
    mix(c, Color::WHITE, k)
}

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
        #[inline]
        pub fn $name() -> f32 {
            STATE.with(|s| s.borrow().current.metrics.$name)
        }
    )* };
}
metrics!(
    radius_box,
    radius_field,
    radius_selector,
    border_width,
    field_h,
    text_base
);

// ------------------------------------------------------------------ sizes

/// Control size, like Tailwind / daisyUI's `xs sm md lg xl`. `Md` is the theme's own size.
/// Widgets read the ambient size: wrap their construction in `Size::Sm.of(|| ..)` (or
/// `sm(|| ..)`); text inputs and range sliders also take `.size(..)` directly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Size {
    Xs,
    Sm,
    #[default]
    Md,
    Lg,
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

    /// Run `f` (which builds widgets) with this as the ambient size.
    pub fn of<R>(self, f: impl FnOnce() -> R) -> R {
        let prev = SIZE.with(|s| s.replace(self));
        let r = f();
        SIZE.with(|s| s.set(prev));
        r
    }

    /// Measurements of this size under the current theme.
    pub fn spec(self) -> SizeSpec {
        let m = STATE.with(|s| s.borrow().current.metrics);
        SizeSpec::new(&m, self)
    }
}

/// `xs(|| ..)` .. `xl(|| ..)`: shorthands for `Size::Xs.of(..)`.
pub fn xs<R>(f: impl FnOnce() -> R) -> R {
    Size::Xs.of(f)
}
pub fn sm<R>(f: impl FnOnce() -> R) -> R {
    Size::Sm.of(f)
}
pub fn md<R>(f: impl FnOnce() -> R) -> R {
    Size::Md.of(f)
}
pub fn lg<R>(f: impl FnOnce() -> R) -> R {
    Size::Lg.of(f)
}
pub fn xl<R>(f: impl FnOnce() -> R) -> R {
    Size::Xl.of(f)
}

thread_local! {
    static SIZE: Cell<Size> = const { Cell::new(Size::Md) };
}

/// The ambient size (see `Size::of`).
pub fn size() -> Size {
    SIZE.with(|s| s.get())
}

/// The measurements of the ambient size.
pub fn sz() -> SizeSpec {
    size().spec()
}

/// Everything a widget measures, for one `Size`. Lengths named `*_u` are in scale units
/// (4 px) like `.h(..)`; the rest are px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeSpec {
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
    pub track_h: f32,
    /// slider / toggle thumb
    pub thumb: f32,
    /// slider rail thickness
    pub rail: f32,
    /// text input padding, px
    pub input_pad: (f32, f32),
}

impl SizeSpec {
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
    pub shadow: Color,
}

impl Palette {
    pub fn derive(t: &ThemeDef) -> Palette {
        let c = &t.colors;
        let black = rgb(0x000000);
        Palette {
            bg: c.base_100,
            surface: c.base_200,
            surface_hi: c.base_300,
            surface_hover: mix(c.base_300, c.base_content, 0.15),
            surface_lo: mix(c.base_100, c.base_200, 0.5),
            surface_deep: mix(c.base_100, black, if t.dark { 0.3 } else { 0.06 }),
            border: c.base_300,
            border_hi: mix(c.base_300, c.base_content, 0.3),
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

pub fn palette() -> Palette {
    STATE.with(|s| s.borrow().palette)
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
