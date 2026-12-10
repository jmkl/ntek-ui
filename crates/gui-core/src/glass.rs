//! Glass: panels that bend and frost whatever is drawn behind them (the "hyperglass" look).
//!
//! Optical model and presets after tomacco/amazing-glass (MIT, (c) 2026 Ivan Tomac), as worked
//! out for the rustyfiles `glass` engine: a rim whose height profile is a squircle, Snell's law
//! for the sideways shift of a ray, a frosted (blurred) backdrop, a grade (saturation, dimming,
//! contrast), a tint, rim light and an inner dark line. Lengths are logical px.
//!
//! A panel is a [`GlassLook`]; the four numbers a user would set are [`GlassParams`].

/// The four settings a user adjusts, each 0..=100; the default is the shipped look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassParams {
    /// The blur: 0 clear glass, 100 a deviation of 20 px (default 10.35 px).
    pub frost: f32,
    /// How much of the theme's tone lies over the picture (and, dark, how much it is dimmed).
    pub tint: f32,
    /// The thickness of the rim: 0 no bending at the edges, 100 one and a half times the default.
    pub refraction: f32,
    /// 0 keeps the picture's colours, 100 makes them three times as strong.
    pub saturation: f32,
}

impl GlassParams {
    /// The shipped look: frost 52, tint 50, refraction 67, saturation 62.
    pub const DEFAULT: GlassParams = GlassParams {
        frost: 52.0,
        tint: 50.0,
        refraction: 67.0,
        saturation: 62.0,
    };

    /// Every value in 0..=100 (not-a-number becomes the default).
    pub fn clamped(self) -> GlassParams {
        let c = |v: f32, d: f32| if v.is_nan() { d } else { v.clamp(0.0, 100.0) };
        let d = Self::DEFAULT;
        GlassParams {
            frost: c(self.frost, d.frost),
            tint: c(self.tint, d.tint),
            refraction: c(self.refraction, d.refraction),
            saturation: c(self.saturation, d.saturation),
        }
    }
}

impl Default for GlassParams {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// `def` at `at` on the 0..=100 scale, `lo` at 0 and `hi` at 100, straight lines between.
fn piece(v: f32, at: f32, lo: f32, def: f32, hi: f32) -> f32 {
    if v <= at {
        def + (def - lo) * (v / at - 1.0)
    } else {
        def + (hi - def) * ((v - at) / (100.0 - at))
    }
}

/// The clear, sharp piece of glass inside a panel (a selection pill, the active tab).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensLook {
    /// Blur of the lens itself (the panel around it has about 10 px): nearly none.
    pub frost: f32,
    /// The rim is `min(rim_max, rim_frac * short side)` wide.
    pub rim_max: f32,
    /// The rim is `min(rim_max, rim_frac * short side)` wide; this is the fraction of the short side.
    pub rim_frac: f32,
    /// Thickness as a share of the rim width.
    pub depth: f32,
    /// Magnification of what is seen through the lens (1.0 = none).
    pub zoom: f32,
    /// Brightness factor on top of the panel's grade.
    pub bright: f32,
    /// Tint color and alpha, RGBA 0..1.
    pub tint: [f32; 4],
    /// Strength of the highlight line along the edge and of the dark line inside the far side.
    pub highlight: f32,
    /// Strength of the dark line inside the far side of the rim.
    pub dark_line: f32,
    /// The soft shadow a lens throws on the glass around it: opacity, offset down, blur.
    pub shadow: f32,
    /// Shadow offset down, px.
    pub shadow_dy: f32,
    /// Shadow blur reach, px.
    pub shadow_blur: f32,
}

impl LensLook {
    /// `pane_tint` is the alpha of the panel's tint (a light lens veils to 40 % of what the
    /// panel leaves clear, so a selection stays the lighter piece at every tint setting).
    pub fn regular(dark: bool, pane_tint: f32) -> LensLook {
        LensLook {
            frost: 4.0,
            rim_max: 10.0,
            rim_frac: 0.45,
            depth: 0.9,
            zoom: 1.04,
            bright: 1.08,
            tint: [
                1.0,
                1.0,
                1.0,
                if dark {
                    0.10
                } else {
                    pane_tint + (1.0 - pane_tint) * 0.4
                },
            ],
            highlight: 0.6,
            dark_line: 0.2,
            shadow: 0.22,
            shadow_dy: 1.5,
            shadow_blur: 8.0,
        }
    }
}

/// Every number of the optical model for one panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassLook {
    /// Thickness factor of the rim (T = rim width x depth).
    pub depth: f32,
    /// Rim width as a share of the short side, at most `max_bezel` px.
    pub bezel: f32,
    /// Upper limit of the rim width, px.
    pub max_bezel: f32,
    /// Magnification of the backdrop seen through the glass (1.0 = none).
    pub zoom: f32,
    /// Colour fringe: red and blue are read this far (as a share) either side of green.
    pub dispersion: f32,
    /// Gaussian deviation of the frost, px.
    pub blur: f32,
    /// Color saturation factor of the backdrop (1.0 = unchanged).
    pub saturate: f32,
    /// Brightness factor applied to the backdrop (1.0 = unchanged).
    pub lum: f32,
    /// Contrast factor applied to the backdrop (1.0 = unchanged).
    pub contrast: f32,
    /// Tint color and alpha laid over the backdrop, RGBA 0..1.
    pub tint: [f32; 4],
    /// Rim light strength and line width (px).
    pub rim: f32,
    /// Width of the rim light line, px.
    pub rim_width: f32,
    /// The faint dark line inside the rim.
    pub shade: f32,
    /// Direction of the rim light in degrees; y points down, so -135 is the top left.
    pub light: f32,
    /// Share of the frost left at the very edge (it grows to the whole frost across the rim).
    pub rim_frost: f32,
    /// Look of the lenses drawn on this panel.
    pub lens: LensLook,
}

/// Panels at or above this short side keep the full rim; smaller ones cap it (below).
const RIM_BOUND_BELOW: f32 = 160.0;
/// The share of a small shape's short side the rim band may take at most.
const RIM_SHARE_MAX: f32 = 1.0 / 3.0;

impl GlassLook {
    /// The shipped look for the dark or light theme with the user's four settings.
    pub fn regular(dark: bool, p: &GlassParams) -> GlassLook {
        let p = p.clamped();
        let d = GlassParams::DEFAULT;
        let (tint_alpha, lum) = if dark {
            (
                piece(p.tint, d.tint, 0.0, 0.10, 0.20),
                piece(p.tint, d.tint, 1.0, 0.80, 0.60),
            )
        } else {
            (piece(p.tint, d.tint, 0.0, 0.70, 0.92), 1.0)
        };
        GlassLook {
            depth: piece(p.refraction, d.refraction, 0.0, 1.6, 2.4),
            bezel: 0.421,
            max_bezel: 44.0,
            zoom: 1.0,
            dispersion: 0.0,
            blur: piece(p.frost, d.frost, 0.0, 10.351, 20.0),
            saturate: piece(p.saturation, d.saturation, 1.0, 2.252, 3.0),
            lum,
            contrast: if dark { 1.0 } else { 0.9 },
            tint: if dark {
                [20.0 / 255.0, 20.0 / 255.0, 24.0 / 255.0, tint_alpha]
            } else {
                [1.0, 1.0, 1.0, tint_alpha]
            },
            rim: 0.25,
            rim_width: 0.3,
            shade: 0.03,
            light: -135.0,
            rim_frost: 0.12,
            lens: LensLook::regular(dark, tint_alpha),
        }
    }

    /// The same optics for a small piece (a dock island, a tile): the rim band is at most a
    /// third of its short side, so a clear centre is left. Panels of 160 px or more keep the
    /// look as it is.
    pub fn sized(self, short_side: f32) -> GlassLook {
        if short_side.is_nan() || short_side >= RIM_BOUND_BELOW {
            return self;
        }
        GlassLook {
            bezel: self.bezel.min(RIM_SHARE_MAX),
            ..self
        }
    }
}

/// Which Liquid Glass variant a panel is (after Apple's `Glass.regular` / `Glass.clear`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassVariant {
    /// Blurs and adjusts the luminosity of what is behind it so text stays legible. For
    /// anything with a lot of text: sidebars, alerts, popovers, menus.
    #[default]
    Regular,
    /// Highly translucent: little blur, no darkening. For small controls floating over rich
    /// media (photos, video); over bright content add a dimming layer (`Glass::dim(0.35)`).
    Clear,
}

impl GlassLook {
    /// The clear variant: the picture stays sharp and bright, only the rim bends and shines.
    pub fn clear(dark: bool, p: &GlassParams) -> GlassLook {
        let r = GlassLook::regular(dark, p);
        GlassLook {
            blur: r.blur * 0.3,
            saturate: 1.0 + (r.saturate - 1.0) * 0.35,
            lum: 1.0,
            contrast: 1.0,
            tint: [r.tint[0], r.tint[1], r.tint[2], r.tint[3] * 0.15],
            rim: r.rim * 1.3,
            shade: r.shade * 0.5,
            rim_frost: 0.3,
            lens: LensLook {
                tint: [1.0, 1.0, 1.0, r.lens.tint[3] * 0.4],
                ..r.lens
            },
            ..r
        }
    }

    /// This look with the tint color replaced (alpha kept), so the glass takes the hue of an
    /// accent or of the theme.
    pub fn tinted(mut self, rgb: [f32; 3]) -> GlassLook {
        self.tint[..3].copy_from_slice(&rgb);
        self
    }

    /// This look with a dimming layer of `alpha` under the glass (black tint), for clear glass
    /// over bright content. Apple suggests 0.35.
    pub fn dimmed(mut self, alpha: f32) -> GlassLook {
        let a = alpha.clamp(0.0, 1.0);
        let t = self.tint;
        // black at `a` under the existing tint, composited into one tint
        let out_a = t[3] + a * (1.0 - t[3]);
        if out_a > 0.0 {
            for i in 0..3 {
                self.tint[i] = (t[i] * t[3]) / out_a;
            }
        }
        self.tint[3] = out_a;
        self
    }
}

impl Default for GlassLook {
    fn default() -> Self {
        GlassLook::regular(true, &GlassParams::DEFAULT)
    }
}

/// A soft shadow drawn OUTSIDE a glass panel (never under it). Lengths in px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassShadow {
    /// Darkness at the outline, 0..1 (black).
    pub opacity: f32,
    /// How far the shadow is moved down.
    pub dy: f32,
    /// How far it reaches outside the (moved) outline before it is gone.
    pub blur: f32,
}

/// What a glass `DrawCmd` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassKind {
    /// A frosted, bending panel.
    Pane,
    /// A clear, sharp piece on a panel. Clipped by the current clip rectangle.
    Lens,
}

/// Where the brightness behind glass is published (see `backdrop_luma`): the renderer writes it
/// from the frame it drew, the app reads it to choose light or dark text.
mod luma {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    pub static LUMA: LazyLock<Mutex<HashMap<u64, f32>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
}

/// The renderer reports the mean brightness (0..1, perceptual luma) behind glass `tag`.
pub fn publish_backdrop_luma(tag: u64, luma: f32) {
    if let Ok(mut m) = luma::LUMA.lock() {
        m.insert(tag, luma);
    }
}

/// The last brightness the renderer measured behind glass `tag` (`None` before the first frame
/// that drew it).
pub fn backdrop_luma_of(tag: u64) -> Option<f32> {
    luma::LUMA.lock().ok().and_then(|m| m.get(&tag).copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_settings_give_the_shipped_numbers() {
        let l = GlassLook::regular(true, &GlassParams::DEFAULT);
        assert!((l.blur - 10.351).abs() < 1e-3);
        assert!((l.depth - 1.6).abs() < 1e-4);
        assert!((l.saturate - 2.252).abs() < 1e-4);
        assert!((l.tint[3] - 0.10).abs() < 1e-4);
        assert!((l.lum - 0.80).abs() < 1e-4);
        let light = GlassLook::regular(false, &GlassParams::DEFAULT);
        assert!((light.tint[3] - 0.70).abs() < 1e-4);
    }

    #[test]
    fn the_settings_reach_their_ends() {
        let p = |f, t, r, s| GlassParams {
            frost: f,
            tint: t,
            refraction: r,
            saturation: s,
        };
        let lo = GlassLook::regular(true, &p(0.0, 0.0, 0.0, 0.0));
        let hi = GlassLook::regular(true, &p(100.0, 100.0, 100.0, 100.0));
        assert_eq!(
            (lo.blur, lo.depth, lo.saturate, lo.tint[3]),
            (0.0, 0.0, 1.0, 0.0)
        );
        assert!((hi.blur - 20.0).abs() < 1e-4 && (hi.depth - 2.4).abs() < 1e-4);
        assert!((hi.saturate - 3.0).abs() < 1e-4 && (hi.lum - 0.6).abs() < 1e-4);
        // out of range and not-a-number are tamed
        let odd = GlassLook::regular(true, &p(f32::NAN, 500.0, -3.0, 50.0));
        assert!(odd.blur.is_finite() && odd.tint[3] <= 0.2 + 1e-4 && odd.depth >= 0.0);
    }

    #[test]
    fn small_panels_cap_their_rim_and_big_ones_do_not() {
        let l = GlassLook::default();
        assert_eq!(l.sized(400.0), l);
        assert!(l.sized(48.0).bezel <= 1.0 / 3.0 + 1e-6);
    }

    #[test]
    fn brightness_is_kept_by_tag() {
        assert_eq!(backdrop_luma_of(7_000_001), None);
        publish_backdrop_luma(7_000_001, 0.25);
        assert_eq!(backdrop_luma_of(7_000_001), Some(0.25));
    }
}
