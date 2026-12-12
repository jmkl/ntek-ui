//! Buttons.

use gui_core::Icon;
use gui_style::Styled;
use gui_ui::{Element, Widget, WidgetCx, div, icon, text};

use crate::built::{Built, WidgetExt};
use crate::theme as t;
use crate::tone::{Tone, Variant, paint};

/// A button: a label, an icon, or both. Tone and variant choose the colors (the default is
/// the solid primary button); `.disabled(true)` greys it and stops clicks.
pub struct Button<M> {
    pub(crate) label: Option<String>,
    pub(crate) glyph: Option<Icon>,
    pub(crate) msg: M,
    pub(crate) tone: Tone,
    pub(crate) variant: Variant,
}

impl<M: Clone + 'static> Widget<M> for Button<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let size = t::body_size(cx);
        let p = paint(self.tone, self.variant);
        let own = cx.text_color();
        // a soft tinted button on glass: its own tone color would sit on the same tint
        let soft_glass = crate::hyper::active()
            && self.variant == Variant::Soft
            && self.tone != Tone::Neutral;
        let fg = own.unwrap_or(if soft_glass { t::text() } else { p.fg });
        let dim = t::disabled_text();
        // a ghost button has no fill of its own, so on `text_on_glass` it follows the glass
        let themed = own.is_none() && (self.variant == Variant::Ghost || soft_glass);
        let color = move |e: Element<M>| {
            if themed {
                e.text_color_themed(fg, 1.0)
                    .when_disabled(move |s| s.text_color_themed(dim, 0.4))
            } else {
                e.text_color(fg).when_disabled(move |s| s.text_color(dim))
            }
        };
        let hyper = crate::hyper::active();
        let mut b = div()
            .h(sp.field_h)
            .items_center()
            .justify_center()
            .rounded(t::radius_field())
            .transition(120.0);
        let glyph = self.glyph.map(|g| color(icon(g).size(sp.icon)));
        let label = self.label.map(|l| color(text(l).text_size(size).nowrap()));
        if hyper {
            // Liquid Glass: a button is a lens, like the selected segment of a segmented
            // control: clear glass with a lit edge, tinted for solid and tinted buttons. No
            // outline, no gradient. Ghost buttons stay flat until hovered.
            let on = !cx.disabled();
            let (rest, hover, press) = (
                on.then(|| crate::hyper::control_glass(self.tone, self.variant, 0))
                    .flatten(),
                on.then(|| crate::hyper::control_glass(self.tone, self.variant, 1))
                    .flatten(),
                on.then(|| crate::hyper::control_glass(self.tone, self.variant, 2))
                    .flatten(),
            );
            b = b.rounded_full();
            if let Some(g) = rest {
                b = b.glass_with(g);
            }
            // the reference look, the same for every button: a tinted one glows in its own color,
            // all of them catch light along the top and carry nothing inside
            // (neutral glass glows in the theme's ink, half as much)
            let tinted = on && self.variant != Variant::Ghost;
            let (glow, gk) = if self.tone == Tone::Neutral {
                (t::text(), 0.5)
            } else {
                (self.tone.color(), 1.0)
            };
            if tinted {
                b = b.shadow(0.0, 0.0, 14.0, glow.with_alpha(0.28 * gk));
            }
            if on && self.variant != Variant::Ghost {
                // inset by the capsule's end radius so the bands stay inside the curve
                let inset = sp.field_h * 0.32;
                b = b.child(
                    div()
                        .absolute()
                        .left(inset)
                        .right(inset)
                        .top(0.4)
                        .h_frac(0.36)
                        .rounded_full()
                        .gradient_y(
                            gui_core::Color::WHITE.with_alpha(0.30),
                            gui_core::Color::WHITE.with_alpha(0.0),
                        ),
                );
            }
            b = b
                .hover(move |s| {
                    let s = if tinted {
                        s.shadow(0.0, 0.0, 18.0, glow.with_alpha(0.45 * gk))
                    } else {
                        s
                    };
                    if let Some(g) = hover {
                        s.glass_with(g)
                    } else {
                        s
                    }
                })
                // pressed: the lens takes its pressed tint and the button shrinks a little
                .active(move |s| {
                    let s = s.scale(0.96);
                    let s = if tinted {
                        s.shadow(0.0, 0.0, 8.0, glow.with_alpha(0.25 * gk))
                    } else {
                        s
                    };
                    if let Some(g) = press {
                        s.glass_with(g)
                    } else {
                        s
                    }
                })
                .when_disabled(|s| s.bg(crate::hyper::fill(2)));
        } else {
            b = b
                .bg(p.rest)
                .hover(move |s| s.bg(p.hover))
                .active(move |s| s.bg(p.press))
                .focus(|s| s.border(2.0).border_color(t::focus()))
                .when_disabled(|s| s.bg(t::surface()));
        }
        b = match (glyph, label) {
            (Some(g), Some(l)) => b.flex_row().gap(2.0).px(sp.pad_x * 0.75).child(g).child(l),
            (Some(g), None) => b.w(sp.field_h).child(g),
            (None, Some(l)) => b.px(sp.pad_x).child(l),
            (None, None) => b.w(sp.field_h),
        };
        b.on_click(self.msg)
    }
}

/// A solid primary button. `button("Save", Msg::Save).tone(Tone::Success).variant(Variant::Soft)`.
#[track_caller]
pub fn button<M: Clone + 'static>(label: impl Into<String>, msg: M) -> Built<Button<M>, M> {
    Button {
        label: Some(label.into()),
        glyph: None,
        msg,
        tone: Tone::Primary,
        variant: Variant::Solid,
    }
    .build()
}

/// A square button with only an icon. The default is the quiet neutral look.
#[track_caller]
pub fn icon_button<M: Clone + 'static>(glyph: Icon, msg: M) -> Built<Button<M>, M> {
    Button {
        label: None,
        glyph: Some(glyph),
        msg,
        tone: Tone::Neutral,
        variant: Variant::Soft,
    }
    .build()
}

impl<M: Clone + 'static> Built<Button<M>, M> {
    /// The color role (default `Primary`).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.widget.tone = tone;
        self
    }

    /// Solid, soft or ghost.
    pub fn variant(mut self, variant: Variant) -> Self {
        self.widget.variant = variant;
        self
    }

    /// Shorthand for `.variant(Variant::Soft)`.
    pub fn soft(self) -> Self {
        self.variant(Variant::Soft)
    }

    /// Shorthand for `.variant(Variant::Ghost)`.
    pub fn ghost(self) -> Self {
        self.variant(Variant::Ghost)
    }

    /// An icon before the label.
    pub fn icon(mut self, glyph: Icon) -> Self {
        self.widget.glyph = Some(glyph);
        self
    }
}
