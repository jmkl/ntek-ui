//! HyperGlass: a Liquid Glass style set of its own.
//!
//! Switch it on and every widget stops reading surface colors from the theme: cards, panels,
//! inputs, borders and text levels come from this set instead. The theme still decides two
//! things only: the **tint** (its `base_100` color, and `primary` for prominent controls) and
//! the **text color** (`base_content`).
//!
//! What the set follows is what Apple documents for Liquid Glass (Human Interface Guidelines,
//! "Materials", and "Adopting Liquid Glass"; Apple publishes no numeric spec and its shader is
//! private, so the optics are this library's own model, tuned to match the description):
//!
//! * two variants, **regular** (blurs and adjusts luminosity so text stays legible) and
//!   **clear** (highly translucent; over bright content add a dimming layer of 35 %),
//! * glass is the *functional* layer (window, bars, menus, sheets, controls); the content
//!   layer (cards, panels) uses the four **standard materials** ultra-thin / thin / regular /
//!   thick, which are plain translucent fills and cost nothing extra to draw,
//! * foreground **vibrancy** levels: label, secondary, tertiary and quaternary (60 %, 30 %
//!   and 18 % of the text color, as iOS defines them), fills at 20 / 16 / 12 / 8 % and a
//!   separator at 29 %,
//! * prominent (tinted) glass for the main action, capsule controls, concentric corners
//!   (an inner radius is the outer radius minus the gap, see [`concentric`]).
//!
//! ```ignore
//! use gui::widgets::hyper;
//! hyper::enable();                       // widgets take their glass look (re-applies the theme)
//! // the window itself; text keeps the theme's color (see the book: no `text_on_glass` here)
//! div().size(full()).glass_with(hyper::window()).name("main")
//! hyper::disable();
//! ```

use std::cell::RefCell;

use gui_core::{Color, GlassParams, GlassVariant};
use gui_style::Glass;

use crate::theme::{self as t, Palette, ThemeDef};
use crate::tone::{Paint, Tone, Variant};

/// A standard material of the content layer, thinnest to thickest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    /// the most see-through
    UltraThin,
    /// overlays that partly cover content
    Thin,
    /// the default
    Regular,
    /// the most opaque: text-heavy or sunken areas
    Thick,
}

impl Material {
    fn index(self) -> usize {
        self as usize
    }
}

/// Everything HyperGlass draws with. Change it with [`enable_with`].
#[derive(Clone, Debug, PartialEq)]
pub struct HyperSet {
    /// optics of the regular variant (window, bars, menus, sheets)
    pub regular: GlassParams,
    /// optics of the clear variant (small controls over media)
    pub clear: GlassParams,
    /// dimming layer under clear glass over bright content (Apple: 0.35)
    pub clear_dim: f32,
    /// opacity of the standard materials: ultra-thin, thin, regular, thick
    pub material: [f32; 4],
    /// vibrancy of labels: primary, secondary, tertiary, quaternary
    pub label: [f32; 4],
    /// vibrancy of fills: primary, secondary, tertiary, quaternary
    pub fill: [f32; 4],
    /// opacity of separators and borders
    pub separator: f32,
    /// opacity of the specular edge line on controls
    pub specular: f32,
    /// opacity of a prominent (tinted) control's fill
    pub prominent: f32,
    /// opacity of the regular glass's tint layer: dark theme, light theme
    pub tint_regular: [f32; 2],
    /// opacity of the clear glass's tint layer: dark theme, light theme
    pub tint_clear: [f32; 2],
    /// cards and panels are real glass (frosted, blurred) like the section panels of the
    /// reference design; `false` draws them as plain translucent fills (no backdrop copy each)
    pub glass_cards: bool,
    /// opacity of the tint layer of a glass card: dark theme, light theme
    pub tint_card: [f32; 2],
    /// opacity of the white fill of a neutral glass control (button, unchecked box): dark, light
    pub control: [f32; 2],
    /// corner radius of cards and panels, in the 4 px scale (Apple's rounder shapes)
    pub radius_box: f32,
    /// corner radius of fields and controls, in the 4 px scale
    pub radius_field: f32,
}

impl Default for HyperSet {
    fn default() -> Self {
        HyperSet {
            regular: GlassParams::DEFAULT,
            clear: GlassParams {
                frost: 30.0,
                tint: 20.0,
                refraction: 80.0,
                saturation: 40.0,
            },
            clear_dim: 0.35,
            material: [0.22, 0.38, 0.52, 0.72],
            label: [1.0, 0.60, 0.30, 0.18],
            fill: [0.20, 0.16, 0.12, 0.08],
            separator: 0.29,
            specular: 0.30,
            prominent: 0.88,
            tint_regular: [0.46, 0.62],
            tint_clear: [0.06, 0.12],
            glass_cards: true,
            tint_card: [0.30, 0.42],
            control: [0.12, 0.55],
            radius_box: 6.0,
            radius_field: 6.0,
        }
    }
}

thread_local! {
    static SET: RefCell<Option<HyperSet>> = const { RefCell::new(None) };
}

/// Switch HyperGlass on with the default set. Re-applies the theme, so the next `view()` has
/// the new surfaces.
pub fn enable() {
    enable_with(HyperSet::default());
}

/// Switch HyperGlass on with your own set.
pub fn enable_with(set: HyperSet) {
    SET.with(|s| *s.borrow_mut() = Some(set));
    t::refresh();
}

/// Switch HyperGlass off: widgets read the theme again.
pub fn disable() {
    SET.with(|s| *s.borrow_mut() = None);
    t::refresh();
}

/// Whether HyperGlass is on.
pub fn active() -> bool {
    SET.with(|s| s.borrow().is_some()) && !gui_core::accessibility().reduce_transparency
}

/// The set in use (the default one when HyperGlass is off).
pub fn set() -> HyperSet {
    SET.with(|s| s.borrow().clone()).unwrap_or_default()
}

#[cfg(test)]
fn rgb(c: Color) -> [f32; 3] {
    [c.r, c.g, c.b]
}

/// The window or a bar: regular glass in the theme's tint. Use `.desktop()` /
/// `.fill_window()` on it for a window over the desktop.
pub fn pane() -> Glass {
    let (d, s) = (t::current_def(), set());
    Glass::pane()
        .params(s.regular)
        .dark(d.dark)
        .tint_color(d.colors.base_100)
        .tint_alpha(s.tint_regular[usize::from(!d.dark)])
}

/// Clear glass in the theme's tint, for small controls over media. Add `.dim(..)` (or use
/// [`clear_dimmed`]) over bright content.
pub fn clear() -> Glass {
    let (d, s) = (t::current_def(), set());
    Glass::pane()
        .variant(GlassVariant::Clear)
        .params(s.clear)
        .dark(d.dark)
        .tint_color(d.colors.base_100)
        .tint_alpha(s.tint_clear[usize::from(!d.dark)])
}

/// Clear glass with Apple's dimming layer (35 % by default) under it.
pub fn clear_dimmed() -> Glass {
    clear().dim(set().clear_dim)
}

/// Prominent glass: regular glass tinted with a tone's color (`glassProminent`).
pub fn prominent(tone: Tone) -> Glass {
    pane().tint_color(tone.color()).tint_alpha(0.55)
}

/// A glass shadow opacity for the active theme: light themes get a much fainter shadow, a
/// strong one on a bright background looks dirty.
pub(crate) fn soft(opacity: f32) -> f32 {
    if t::current_def().dark { opacity } else { opacity * 0.4 }
}

/// A card or panel: glass with a thin rim and a soft shadow (`HyperSet::glass_cards`).
pub fn card() -> Glass {
    let (d, s) = (t::current_def(), set());
    pane()
        .tint_alpha(s.tint_card[usize::from(!d.dark)])
        .thin_rim(14.0)
        .shadow(soft(0.14), 6.0, 22.0)
}

/// The fill of a neutral glass control: white, more of it on light themes.
pub fn control_fill() -> Color {
    let (d, s) = (t::current_def(), set());
    Color::WHITE.with_alpha(s.control[usize::from(!d.dark)])
}

/// The off state of a toggle or slider rail.
pub fn track_off() -> Color {
    let d = t::current_def();
    d.colors
        .base_content
        .with_alpha(if d.dark { 0.22 } else { 0.16 })
}

/// The whole window as glass over the desktop (`WindowOptions::desktop_glass`).
pub fn window() -> Glass {
    pane().desktop().fill_window()
}

/// The fill of a standard material in the theme's tint.
pub fn material(m: Material) -> Color {
    let (d, s) = (t::current_def(), set());
    d.colors.base_100.with_alpha(s.material[m.index()])
}

/// A label color at vibrancy `level` (0 primary .. 3 quaternary) in the theme's text color.
pub fn label(level: usize) -> Color {
    let (d, s) = (t::current_def(), set());
    d.colors.base_content.with_alpha(s.label[level.min(3)])
}

/// A fill color at vibrancy `level` (0 primary .. 3 quaternary) in the theme's text color.
pub fn fill(level: usize) -> Color {
    let (d, s) = (t::current_def(), set());
    d.colors.base_content.with_alpha(s.fill[level.min(3)])
}

/// The separator color.
pub fn separator() -> Color {
    let (d, s) = (t::current_def(), set());
    d.colors.base_content.with_alpha(s.separator)
}

/// The thin specular line along the edge of a control.
pub fn specular() -> Color {
    Color::WHITE.with_alpha(set().specular)
}

/// A clear lens in the theme's light or dark: the look of the selected segment of a segmented
/// control, and of every HyperGlass button.
pub fn lens() -> Glass {
    let (d, s) = (t::current_def(), set());
    Glass::lens().params(s.regular).dark(d.dark)
}

/// The lens a button is drawn with in HyperGlass (`state` 0 rest, 1 hover, 2 pressed); `None`
/// where there is none (a ghost button at rest).
pub(crate) fn control_glass(tone: Tone, variant: Variant, state: usize) -> Option<Glass> {
    let base = lens().look().lens.tint[3];
    let k = state.min(2);
    match (variant, tone) {
        (Variant::Ghost, _) => {
            (k > 0).then(|| lens().tint_alpha(base * if k == 1 { 0.5 } else { 0.8 }))
        }
        // neutral buttons are glass tinted with the text color: the same recipe as every tone,
        // just the theme's ink (dark on light themes, light on dark ones)
        (_, Tone::Neutral) => Some(
            lens()
                .tint_color(t::text())
                .tint_alpha([0.12, 0.20, 0.07][k]),
        ),
        (Variant::Solid, t) => Some(
            lens()
                .tint_color(t.color())
                .tint_alpha([0.72, 0.82, 0.56][k]),
        ),
        (Variant::Soft, t) => Some(
            lens()
                .tint_color(t.color())
                .tint_alpha([0.50, 0.62, 0.36][k]),
        ),
    }
}

/// The corner radius of something inside a rounded container: `outer` minus the gap between
/// them, never below 0 (Apple's concentric shapes, `ConcentricRectangle`).
pub fn concentric(outer: f32, gap: f32) -> f32 {
    (outer - gap).max(0.0)
}

/// The shades of a theme while HyperGlass is on: the tint and the text color come from the
/// theme, everything else from the set.
pub(crate) fn derive(d: &ThemeDef) -> Palette {
    let s = set();
    let c = &d.colors;
    let ink = c.base_content;
    let tint = c.base_100;
    let black = Color::hex(0x000000);
    let sunk = if d.dark { 0.28 } else { 0.07 };
    Palette {
        bg: tint.with_alpha(0.0),
        surface: tint.with_alpha(s.material[Material::Regular.index()]),
        surface_hi: tint.with_alpha(s.material[Material::Thick.index()]),
        surface_hover: ink.with_alpha(s.fill[1]),
        surface_lo: tint.with_alpha(s.material[Material::Thin.index()]),
        surface_deep: black.with_alpha(sunk),
        // the content layer uses plain materials: a hairline separator, nothing lit
        border: ink.with_alpha(s.separator * 0.5),
        border_hi: ink.with_alpha(s.separator),
        text: ink,
        muted: ink.with_alpha(s.label[1]),
        disabled_text: ink.with_alpha(s.label[2]),
        accent: c.primary,
        accent_hi: t::lighten(c.primary, 0.2),
        accent_lo: t::darken(c.primary, 0.15),
        focus: t::lighten(c.primary, 0.45),
        danger: c.error,
        danger_hi: t::lighten(c.error, 0.2),
        danger_lo: t::darken(c.error, 0.15),
        success: c.success,
        warning: c.warning,
        shadow: d.shadow,
    }
}

/// Button colors in HyperGlass: solid becomes prominent tinted glass, soft and ghost become
/// clear fills of the text color.
pub(crate) fn paint(tone: Tone, variant: Variant) -> Paint {
    let s = set();
    let c = tone.color();
    match variant {
        Variant::Solid => Paint {
            rest: c.with_alpha(s.prominent),
            hover: t::lighten(c, 0.15).with_alpha(s.prominent),
            press: t::darken(c, 0.12).with_alpha(s.prominent),
            fg: tone.content(),
        },
        Variant::Soft if tone == Tone::Neutral => {
            let base = control_fill();
            Paint {
                rest: base,
                hover: base.with_alpha((base.a + 0.12).min(1.0)),
                press: base.with_alpha((base.a * 0.7).max(0.06)),
                fg: t::text(),
            }
        }
        Variant::Soft => Paint {
            rest: c.with_alpha(0.22),
            hover: c.with_alpha(0.32),
            press: c.with_alpha(0.42),
            fg: c,
        },
        Variant::Ghost if tone == Tone::Neutral => Paint {
            rest: Color::TRANSPARENT,
            hover: fill(1),
            press: fill(0),
            fg: t::text(),
        },
        Variant::Ghost => Paint {
            rest: Color::TRANSPARENT,
            hover: c.with_alpha(0.16),
            press: c.with_alpha(0.28),
            fg: c,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_replaces_surfaces_but_the_theme_keeps_tint_and_text() {
        let d = ThemeDef::dark();
        disable();
        let off = t::palette();
        enable();
        let on = t::palette();
        assert_eq!(on.text, d.colors.base_content);
        assert_eq!(on.accent, d.colors.primary);
        assert!(
            on.surface.a < 1.0 && on.surface_hi.a > on.surface.a && on.surface_lo.a < on.surface.a
        );
        assert!((on.muted.a - 0.60).abs() < 1e-5, "secondary label is 60 %");
        assert!((on.disabled_text.a - 0.30).abs() < 1e-5, "tertiary is 30 %");
        assert_eq!(
            rgb(on.surface),
            rgb(d.colors.base_100),
            "tint from the theme"
        );
        disable();
        assert_eq!(t::palette().surface, off.surface, "off again");
    }

    #[test]
    fn hyper_glass_owns_tint_strength_and_shapes() {
        enable();
        t::apply("dark");
        assert!(
            (pane().look().tint[3] - 0.46).abs() < 1e-5,
            "dark glass is tinted as set"
        );
        t::apply("light");
        assert!(
            (pane().look().tint[3] - 0.62).abs() < 1e-5,
            "light glass likewise"
        );
        t::apply("dark");
        assert!(
            t::radius_box() > ThemeDef::dark().metrics.radius_box,
            "rounder boxes"
        );
        assert!(t::radius_field() >= 6.0);
        disable();
        assert_eq!(
            t::radius_box(),
            t::current_def().metrics.radius_box,
            "theme again when off"
        );
    }

    #[test]
    fn concentric_radius_shrinks_with_the_gap() {
        assert_eq!(concentric(20.0, 6.0), 14.0);
        assert_eq!(concentric(4.0, 10.0), 0.0);
    }

    #[test]
    fn clear_glass_is_dimmed_only_when_asked() {
        enable();
        let plain = clear().look();
        let dim = clear_dimmed().look();
        assert!(dim.tint[3] > plain.tint[3] + 0.3);
        assert!(plain.blur < pane().look().blur, "clear blurs less");
        assert!(plain.lum >= pane().look().lum, "and does not darken");
        disable();
    }

    #[test]
    fn reduce_transparency_turns_hyperglass_off() {
        enable();
        assert!(active());
        gui_core::set_accessibility(gui_core::Accessibility {
            reduce_transparency: true,
            ..Default::default()
        });
        assert!(!active() && t::glass().is_none());
        gui_core::set_accessibility(Default::default());
        assert!(active());
        disable();
    }
}
