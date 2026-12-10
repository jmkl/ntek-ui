//! Tone and variant: the two choices every colored widget shares (button, badge, progress,
//! avatar, toast...). A tone is a role of the theme; a variant is how loudly it is drawn.

use gui_core::Color;

use crate::theme::{self as t, ColorName};

/// A color role of the theme, drawn with its matching `-content` color on top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// the theme's `primary`
    #[default]
    Primary,
    /// `secondary`
    Secondary,
    /// `accent`
    Accent,
    /// `neutral`: no color, the quiet one
    Neutral,
    /// `info`
    Info,
    /// `success`
    Success,
    /// `warning`
    Warning,
    /// `error`
    Error,
}

impl Tone {
    fn name(self) -> ColorName {
        match self {
            Tone::Primary => ColorName::Primary,
            Tone::Secondary => ColorName::Secondary,
            Tone::Accent => ColorName::Accent,
            Tone::Neutral => ColorName::Neutral,
            Tone::Info => ColorName::Info,
            Tone::Success => ColorName::Success,
            Tone::Warning => ColorName::Warning,
            Tone::Error => ColorName::Error,
        }
    }

    /// The tone in the current theme.
    pub fn color(self) -> Color {
        self.name().color()
    }

    /// Text and icons on top of a solid fill of this tone.
    pub fn content(self) -> Color {
        self.name().content().color()
    }
}

/// How loudly a tone is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variant {
    /// a solid fill with the tone's content color on it
    #[default]
    Solid,
    /// a quiet tint; `Tone::Neutral` is the plain raised surface
    Soft,
    /// no fill until hovered
    Ghost,
}

/// Rest, hover and pressed fills, and the foreground, of a tone drawn as a variant.
#[derive(Clone, Copy)]
pub(crate) struct Paint {
    pub rest: Color,
    pub hover: Color,
    pub press: Color,
    pub fg: Color,
}

pub(crate) fn paint(tone: Tone, variant: Variant) -> Paint {
    if crate::hyper::active() {
        return crate::hyper::paint(tone, variant);
    }
    let c = tone.color();
    match variant {
        Variant::Solid => Paint {
            rest: c,
            hover: t::lighten(c, 0.2),
            press: t::darken(c, 0.15),
            fg: tone.content(),
        },
        Variant::Soft if tone == Tone::Neutral => Paint {
            rest: t::surface_hi(),
            hover: t::surface_hover(),
            press: t::surface(),
            fg: t::text(),
        },
        Variant::Soft => Paint {
            rest: c.with_alpha(0.16),
            hover: c.with_alpha(0.26),
            press: c.with_alpha(0.34),
            fg: c,
        },
        Variant::Ghost if tone == Tone::Neutral => Paint {
            rest: Color::TRANSPARENT,
            hover: t::surface(),
            press: t::surface_hi(),
            fg: t::text(),
        },
        Variant::Ghost => Paint {
            rest: Color::TRANSPARENT,
            hover: c.with_alpha(0.12),
            press: c.with_alpha(0.22),
            fg: c,
        },
    }
}
