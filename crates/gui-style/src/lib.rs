//! Tailwind-like styling. Independent of taffy: gui-ui converts to taffy styles.
//!
//! Spacing methods use a 4px scale like Tailwind: `.p(4.0)` = 16px, `.gap(2.0)` = 8px.
//! Use the `*_px` variants for raw pixels.

#![warn(missing_docs)]

use gui_core::{Color, Corners};

mod anim;
pub use anim::{Animation, Easing, ExitSpace, Keyframe, Repeat, Sample};

/// Four per-side values in the 4px scale, as `(left, top, right, bottom)`.
/// `f32` converts to all sides, `(x, y)` to horizontal and vertical.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    /// Left, in 4px scale units.
    pub l: f32,
    /// Top, in 4px scale units.
    pub t: f32,
    /// Right, in 4px scale units.
    pub r: f32,
    /// Bottom, in 4px scale units.
    pub b: f32,
}

/// The same value on every side: `.p(equal(2.0))` is `.p(2.0)`.
/// `equal(n)` for corners too: the same radius everywhere (a non-uniform `Edges` maps
/// left/top/right/bottom onto tl/tr/br/bl).
impl From<Edges> for Corners {
    fn from(e: Edges) -> Corners {
        Corners {
            tl: e.l,
            tr: e.t,
            br: e.r,
            bl: e.b,
        }
    }
}

/// Shorthand for the same value on every side: `equal(2.0)` is `Edges::from(2.0)`.
pub fn equal(n: f32) -> Edges {
    Edges::from(n)
}

impl Edges {
    /// px values in style order: top, right, bottom, left
    fn sides(self) -> [Option<f32>; 4] {
        [
            Some(self.t * SCALE),
            Some(self.r * SCALE),
            Some(self.b * SCALE),
            Some(self.l * SCALE),
        ]
    }
}

impl From<f32> for Edges {
    fn from(n: f32) -> Edges {
        Edges {
            l: n,
            t: n,
            r: n,
            b: n,
        }
    }
}
/// `(horizontal, vertical)`
impl From<(f32, f32)> for Edges {
    fn from((x, y): (f32, f32)) -> Edges {
        Edges {
            l: x,
            t: y,
            r: x,
            b: y,
        }
    }
}
/// `(left, top, right, bottom)`
impl From<(f32, f32, f32, f32)> for Edges {
    fn from((l, t, r, b): (f32, f32, f32, f32)) -> Edges {
        Edges { l, t, r, b }
    }
}
impl From<[f32; 4]> for Edges {
    fn from([l, t, r, b]: [f32; 4]) -> Edges {
        Edges { l, t, r, b }
    }
}

/// A size along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    /// Raw logical px.
    Px(f32),
    /// Fraction of parent, 1.0 = 100%.
    Percent(f32),
    /// Sized by content / layout.
    Auto,
}

/// A size given to `w`, `h`, `min_w`, `max_w`, `basis`, ...: the unit is part of the value.
///
/// A bare number is in the 4 px scale (`.w(4.0)` = 16 px, as always); the other units are explicit:
/// `px(120.0)`, `frac(0.5)` (of the parent), `full()` (100% of the parent), `auto()` (by content).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dim {
    /// Units of the 4 px scale.
    Scale(f32),
    /// Raw logical px.
    Px(f32),
    /// Fraction of the parent, 1.0 = 100%.
    Frac(f32),
    /// Sized by content / layout.
    Auto,
}

impl From<f32> for Dim {
    fn from(n: f32) -> Dim {
        Dim::Scale(n)
    }
}

impl Dim {
    /// The layout length this means.
    pub fn length(self) -> Length {
        match self {
            Dim::Scale(n) => Length::Px(n * SCALE),
            Dim::Px(n) => Length::Px(n),
            Dim::Frac(f) => Length::Percent(f),
            Dim::Auto => Length::Auto,
        }
    }
}

/// `n` raw logical px: `.w(px(120.0))`.
pub fn px(n: f32) -> Dim {
    Dim::Px(n)
}

/// A fraction of the parent: `.w(frac(0.5))` is half of it.
pub fn frac(f: f32) -> Dim {
    Dim::Frac(f)
}

/// 100% of the parent: `.w(full())`.
pub fn full() -> Dim {
    Dim::Frac(1.0)
}

/// Sized by the content or the layout (undoes a fixed size): `.w(auto())`.
pub fn auto() -> Dim {
    Dim::Auto
}

/// Main axis of a flex container.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    /// Children side by side, left to right.
    Row,
    /// Children stacked, top to bottom.
    Column,
}

/// Cross-axis alignment of children (`align-items`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    /// At the start of the cross axis.
    Start,
    /// Centered on the cross axis.
    Center,
    /// At the end of the cross axis.
    End,
    /// Stretched to fill the cross axis.
    Stretch,
}

/// Main-axis distribution of children (`justify-content`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Justify {
    /// Packed at the start (default).
    Start,
    /// Packed in the center.
    Center,
    /// Packed at the end.
    End,
    /// First child at the start, last at the end, the free space split between the others.
    SpaceBetween,
}

/// Whether an element (and its subtree) takes part. `Visible` is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Visibility {
    /// drawn, laid out and interactive
    #[default]
    Visible,
    /// not drawn and no events or focus, but it keeps its space in the layout
    Invisible,
    /// not drawn, no events, and takes no space (like CSS `display: none`)
    Hidden,
}

/// What happens to children that extend past the element's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    /// Content is not clipped and may draw outside the box.
    Visible,
    /// Clipped to the box.
    Hidden,
    /// Clipped, and scrollable on that axis (wheel, scrollbar indicator).
    Scroll,
}

/// What the mouse wheel does when a scroll container can't move any further.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overscroll {
    /// Pass the wheel on to the next scroll container / `on_wheel` handler up the tree.
    Chain,
    /// Keep it: the wheel stays with this container while the pointer is over it. (Default.)
    Contain,
}

/// Pixels per spacing unit (4): `.p(2.0)` = 8px.
pub const SCALE: f32 = 4.0;

/// Drop shadow behind the box (CSS `box-shadow` without `inset`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// Horizontal offset, px (positive = right).
    pub dx: f32,
    /// Vertical offset, px (positive = down).
    pub dy: f32,
    /// soft edge width in px
    pub blur: f32,
    /// grows (or shrinks, if negative) the shadow box on every side
    pub spread: f32,
    /// Shadow color, including its opacity.
    pub color: Color,
}

/// Two-stop linear gradient replacing the flat `bg`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    /// Color at the start of the gradient.
    pub from: Color,
    /// Color at the end of the gradient.
    pub to: Color,
    /// CSS angle: 0 = to top, 90 = to right, 180 = to bottom (default for `gradient_y`)
    pub angle_deg: f32,
}

impl Gradient {
    /// Unit direction vector in screen space (y down).
    pub fn dir(&self) -> [f32; 2] {
        let a = self.angle_deg.to_radians();
        [a.sin(), -a.cos()]
    }
}

/// A glass panel or lens in place of a plain background (see `gui_core::GlassLook`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    /// Panel or lens.
    pub kind: gui_core::GlassKind,
    /// The four user-adjustable settings (each 0..=100).
    pub params: gui_core::GlassParams,
    /// dark or light glass (the tint and dimming follow the theme)
    pub dark: bool,
    /// cap the rim band at this many px (thin edge for small panels)
    pub rim_cap: Option<f32>,
    /// Optional soft shadow outside the panel.
    pub shadow: Option<gui_core::GlassShadow>,
    /// names the glass for `backdrop_luma` (hash of `.name`), 0 = unnamed
    pub tag: u64,
    /// the picture behind it is the desktop (needs a window with `desktop_glass`), not the UI drawn before it
    pub desktop: bool,
    /// the glass fills the whole window: its corners are left to the system's own rounding instead of cut here
    pub fill_window: bool,
    /// Regular (legible, default) or clear (see-through, for small controls over media).
    pub variant: gui_core::GlassVariant,
    /// The tint color (r, g, b, 0..1) in place of the shipped dark gray / white; the theme's
    /// base color or an accent. `None`: the shipped tint.
    pub tint_rgb: Option<[f32; 3]>,
    /// A black dimming layer under the glass, 0..1 (Apple suggests 0.35 under clear glass over
    /// bright content).
    pub dim: f32,
    /// Opacity of the tint layer, 0..1, replacing what the tint setting gives (which is much
    /// weaker for dark glass than for light). `None`: the setting decides.
    pub tint_alpha: Option<f32>,
}

impl Glass {
    /// A frosted panel with the shipped look, dark.
    pub fn pane() -> Glass {
        Glass {
            kind: gui_core::GlassKind::Pane,
            params: gui_core::GlassParams::DEFAULT,
            dark: true,
            rim_cap: None,
            shadow: None,
            tag: 0,
            desktop: false,
            fill_window: false,
            variant: gui_core::GlassVariant::Regular,
            tint_rgb: None,
            dim: 0.0,
            tint_alpha: None,
        }
    }
    /// The clear variant: see-through, little blur, no darkening. For small controls over
    /// photos and video; add `.dim(0.35)` over bright content.
    pub fn clear() -> Glass {
        Glass {
            variant: gui_core::GlassVariant::Clear,
            ..Glass::pane()
        }
    }
    /// The optical look this glass asks the renderer for.
    pub fn look(&self) -> gui_core::GlassLook {
        let mut l = match self.variant {
            gui_core::GlassVariant::Regular => {
                gui_core::GlassLook::regular(self.dark, &self.params)
            }
            gui_core::GlassVariant::Clear => gui_core::GlassLook::clear(self.dark, &self.params),
        };
        if self.kind == gui_core::GlassKind::Lens {
            // a lens has a tint of its own (the clear piece on a panel)
            if let Some(c) = self.tint_rgb {
                l.lens.tint[..3].copy_from_slice(&c);
            }
            if let Some(a) = self.tint_alpha {
                l.lens.tint[3] = a.clamp(0.0, 1.0);
            }
        } else {
            if let Some(c) = self.tint_rgb {
                l = l.tinted(c);
            }
            if let Some(a) = self.tint_alpha {
                l.tint[3] = a.clamp(0.0, 1.0);
            }
        }
        if self.dim > 0.0 {
            l = l.dimmed(self.dim);
        }
        l
    }
    /// Regular or clear.
    pub fn variant(mut self, v: gui_core::GlassVariant) -> Self {
        self.variant = v;
        self
    }
    /// Tint color of the glass (alpha comes from the tint setting).
    pub fn tint_color(mut self, c: Color) -> Self {
        self.tint_rgb = Some([c.r, c.g, c.b]);
        self
    }
    /// Opacity of the tint layer (0..1) instead of the one the tint setting gives.
    pub fn tint_alpha(mut self, a: f32) -> Self {
        self.tint_alpha = Some(a);
        self
    }
    /// A black dimming layer of this opacity under the glass.
    pub fn dim(mut self, a: f32) -> Self {
        self.dim = a.clamp(0.0, 1.0);
        self
    }
    /// A clear lens (selection pill) for use inside a pane.
    pub fn lens() -> Glass {
        Glass {
            kind: gui_core::GlassKind::Lens,
            ..Glass::pane()
        }
    }
    /// Blur amount, 0..=100 (default 52).
    pub fn frost(mut self, v: f32) -> Self {
        self.params.frost = v;
        self
    }
    /// How much of the theme tone lies over the picture, 0..=100 (default 50).
    pub fn tint(mut self, v: f32) -> Self {
        self.params.tint = v;
        self
    }
    /// Thickness of the bending rim, 0..=100 (default 67).
    pub fn refraction(mut self, v: f32) -> Self {
        self.params.refraction = v;
        self
    }
    /// Color saturation of what shows through, 0..=100 (default 62).
    pub fn saturation(mut self, v: f32) -> Self {
        self.params.saturation = v;
        self
    }
    /// Set all four settings (frost, tint, refraction, saturation) at once.
    pub fn params(mut self, p: gui_core::GlassParams) -> Self {
        self.params = p;
        self
    }
    /// Dark (`true`, default) or light glass.
    pub fn dark(mut self, dark: bool) -> Self {
        self.dark = dark;
        self
    }
    /// Glass over the desktop behind the window instead of over the UI (window must have `desktop_glass`).
    pub fn desktop(mut self) -> Self {
        self.desktop = true;
        self
    }
    /// For a pane that covers the whole window: do not cut rounded corners (Windows 11 rounds the window itself,
    /// and two different curves leave a gap). Use with `rounded(0)`.
    pub fn fill_window(mut self) -> Self {
        self.fill_window = true;
        self
    }
    /// Cap the rim band at `px` logical px, for a thin edge on small panels.
    pub fn thin_rim(mut self, px: f32) -> Self {
        self.rim_cap = Some(px);
        self
    }
    /// A soft shadow outside the panel (opacity 0..1, offset down, reach), drawn in the same pass.
    pub fn shadow(mut self, opacity: f32, dy: f32, blur: f32) -> Self {
        self.shadow = Some(gui_core::GlassShadow { opacity, dy, blur });
        self
    }
}

/// A partial style: only the `Some` fields override.
#[derive(Clone, Debug, Default)]
pub struct StyleRefinement {
    // layout
    /// Width: px, fraction of the parent or auto.
    pub width: Option<Length>,
    /// Height: px, fraction of the parent or auto.
    pub height: Option<Length>,
    /// Main axis of the children (row or column).
    pub direction: Option<Direction>,
    /// Space between children, px.
    pub gap: Option<f32>,
    /// top, right, bottom, left
    pub padding: [Option<f32>; 4],
    /// Cross-axis alignment of children.
    pub align_items: Option<Align>,
    /// Main-axis distribution of children.
    pub justify: Option<Justify>,
    /// Share of the free main-axis space this element takes (0 = none).
    pub flex_grow: Option<f32>,
    /// Share of the overflow this element gives up when the line is too short.
    pub flex_shrink: Option<f32>,
    /// width / height; with one side fixed (or a fraction of the parent) the other follows
    pub aspect_ratio: Option<f32>,
    /// initial main size before grow/shrink (`0` + grow 1 = "share the free space")
    pub basis: Option<Length>,
    /// Children wrap onto further lines when they do not fit.
    pub flex_wrap: Option<bool>,
    /// top, right, bottom, left
    pub margin: [Option<f32>; 4],
    /// Minimum width.
    pub min_width: Option<Length>,
    /// Minimum height.
    pub min_height: Option<Length>,
    /// Maximum width.
    pub max_width: Option<Length>,
    /// Maximum height.
    pub max_height: Option<Length>,
    /// Out of flow: positioned by `inset` relative to the parent, ignored by siblings' layout.
    pub absolute: Option<bool>,
    /// top, right, bottom, left (only meaningful with `absolute`)
    pub inset: [Option<f32>; 4],
    /// Horizontal overflow handling.
    pub overflow_x: Option<Overflow>,
    /// Vertical overflow handling.
    pub overflow_y: Option<Overflow>,
    /// What the wheel does when this scroll container hits its end.
    pub overscroll: Option<Overscroll>,
    // visual
    /// Background fill.
    pub bg: Option<Color>,
    /// Border thickness, px.
    pub border_width: Option<f32>,
    /// Border color.
    pub border_color: Option<Color>,
    /// Corner radii, px.
    pub radius: Option<Corners>,
    /// Drop shadow behind the box.
    pub shadow: Option<Shadow>,
    /// Gradient fill replacing the flat `bg`.
    pub gradient: Option<Gradient>,
    /// 0..=1, multiplies the alpha of this element and everything inside it. Not inherited.
    pub opacity: Option<f32>,
    /// `Invisible` keeps the space, `Hidden` takes none; both stop painting, events and focus.
    pub visibility: Option<Visibility>,
    /// Paint (and hit-test) order among siblings; higher is on top, ties keep tree order.
    pub z_index: Option<i32>,
    /// Text color for this element and below (inherited).
    pub text_color: Option<Color>,
    /// On a named glass element: the text color for its subtree on a dark backdrop and on a
    /// light one, chosen from the measured brightness behind it (see `text_on_glass`).
    pub text_auto: Option<(Color, Color)>,
    /// Marks `text_color` as the theme's own choice with this strength (1 = full, less = a
    /// fainter role like muted or disabled): under a `text_on_glass` ancestor the glass's
    /// color replaces it, scaled by the strength. See `text_color_themed`.
    pub text_themed: Option<f32>,
    /// Font size in px for text in this element.
    pub text_size: Option<f32>,
    /// Density step -2..=2 for this element and below (inherited); widgets scale their
    /// heights, paddings and text with it. 0 is the theme's normal size.
    pub density: Option<i8>,
    /// Face of the text in this element and below (inherited): family, weight, italic.
    pub font_family: Option<gui_core::FamilyId>,
    /// Font weight, 100..=900 (400 normal, 700 bold); inherited.
    pub font_weight: Option<u16>,
    /// Italic text; inherited.
    pub font_italic: Option<bool>,
    /// Text stays on one line (buttons, badges, tabs) instead of wrapping at the box width.
    pub nowrap: Option<bool>,
    /// text: at most this many lines, the last one ends in "…" when text was cut
    pub line_clamp: Option<u32>,
    /// Mouse cursor over this element (inherited by descendants without their own).
    pub cursor: Option<gui_core::CursorIcon>,
    /// Paint-only properties (colors, radius, border) tween over this many ms when the
    /// resolved style changes (e.g. on hover). Layout properties never animate.
    pub transition_ms: Option<f32>,
    /// Icon rotation in degrees (clockwise); tweens with `transition_ms`.
    pub rotate: Option<f32>,
    /// Size factor about the element's center (1.0 = as laid out); tweens with `transition_ms`.
    /// Layout and hit-testing keep the unscaled box.
    pub scale: Option<f32>,
    /// The point `scale` holds still, as fractions of the element's box: `(0.5, 0.5)` (the
    /// default) is the center, `(1.0, 1.0)` the bottom-right corner.
    pub scale_origin: Option<(f32, f32)>,
    /// When this element's box moves or resizes inside its parent after a layout change, it
    /// glides there over this many ms instead of jumping (visual only; hit-testing and
    /// siblings use the final layout). Give moving siblings one too to make a list flow.
    pub layout_transition_ms: Option<f32>,
    /// The curve of `transition` and `layout_transition` (default: ease-out). A spring gives
    /// them a little overshoot.
    pub ease: Option<Easing>,
    /// Glass instead of a plain background: frosts and bends what is drawn behind it.
    pub glass: Option<Glass>,
    // state variants (layered over the base style, see `resolve`)
    /// Layer applied while the pointer is over this node.
    pub hover: Option<Box<StyleRefinement>>,
    /// Applies while the pointer is over this node or any ancestor of it (`.group_hover(..)`).
    pub group_hover: Option<Box<StyleRefinement>>,
    /// Applies while this node is, or sits inside, the pressed element (`.group_active(..)`).
    pub group_active: Option<Box<StyleRefinement>>,
    /// Layer applied while this node is pressed.
    pub active: Option<Box<StyleRefinement>>,
    /// Layer applied while this node is keyboard-focused.
    pub focus: Option<Box<StyleRefinement>>,
    /// Layer applied while this node is, or contains, the keyboard-focused element.
    pub focus_inside: Option<Box<StyleRefinement>>,
    /// Layer applied while this node or an ancestor is disabled.
    pub disabled: Option<Box<StyleRefinement>>,
}

/// Which state layers apply to a node right now.
#[derive(Clone, Copy, Debug, Default)]
pub struct StyleState {
    /// the pointer is over this node
    pub hover: bool,
    /// the pointer is over this node or one of its ancestors
    pub group_hover: bool,
    /// the node is, or sits inside, the pressed element (the one holding the press)
    pub group_active: bool,
    /// the node is pressed
    pub active: bool,
    /// the node is keyboard-focused
    pub focus: bool,
    /// the node is, or sits inside, the keyboard-focused element
    pub focus_inside: bool,
    /// the node or an ancestor is disabled
    pub disabled: bool,
}

macro_rules! merge {
    ($s:ident, $o:ident; $($f:ident),* $(,)?) => {
        $( if $o.$f.is_some() { $s.$f = $o.$f.clone(); } )*
    };
}

/// What a state layer (`hover`, `active`, `focus`, `focus_inside`, `group_hover`, `group_active`,
/// `when_disabled`) may change: **paint only**.
///
/// Layout is computed once from the base style and does not rerun when the pointer moves, so a
/// size, padding, gap, font size, wrap or clamp set in a state layer could never take effect.
/// Instead of ignoring it silently, this type has no such methods: `.hover(|s| s.w(10.0))` does
/// not compile. For something that changes layout, keep the state in your model and build a
/// different element (`.when(cond, |e| ..)`).
///
/// ```compile_fail
/// use gui_style::{StateStyle, Styled as _, StyleRefinement};
/// let _ = StyleRefinement::default().hover(|s: StateStyle| s.w(10.0));
/// ```
///
/// Available: `bg`, `gradient*`, `border`, `border_color`, `rounded*`, `shadow*`, `opacity`,
/// `text_color`, `cursor`, `transition`, `ease`, `scale`, `rotate`, `glass*`, `density`.
#[derive(Clone, Debug, Default)]
pub struct StateStyle(StyleRefinement);

impl StateStyle {
    /// The layer as a plain style (for code that stores it).
    pub fn into_inner(self) -> StyleRefinement {
        self.0
    }
    /// Background fill.
    pub fn bg(mut self, c: Color) -> Self {
        self.0 = self.0.bg(c);
        self
    }
    /// Border thickness in raw px (drawn inside the box, it does not move anything).
    pub fn border(mut self, px: f32) -> Self {
        self.0 = self.0.border(px);
        self
    }
    /// Border color.
    pub fn border_color(mut self, c: Color) -> Self {
        self.0 = self.0.border_color(c);
        self
    }
    /// Fully round corners.
    pub fn rounded_full(mut self) -> Self {
        self.0 = self.0.rounded_full();
        self
    }
    /// Corner radius.
    pub fn rounded(mut self, r: impl Into<Corners>) -> Self {
        self.0 = self.0.rounded(r);
        self
    }
    /// Drop shadow.
    pub fn shadow(mut self, dx: f32, dy: f32, blur: f32, color: Color) -> Self {
        self.0 = self.0.shadow(dx, dy, blur, color);
        self
    }
    /// Shadow spread.
    pub fn shadow_spread(mut self, spread: f32) -> Self {
        self.0 = self.0.shadow_spread(spread);
        self
    }
    /// Small shadow.
    pub fn shadow_sm(mut self) -> Self {
        self.0 = self.0.shadow_sm();
        self
    }
    /// Medium shadow.
    pub fn shadow_md(mut self) -> Self {
        self.0 = self.0.shadow_md();
        self
    }
    /// Large shadow.
    pub fn shadow_lg(mut self) -> Self {
        self.0 = self.0.shadow_lg();
        self
    }
    /// No shadow.
    pub fn shadow_none(mut self) -> Self {
        self.0 = self.0.shadow_none();
        self
    }
    /// Linear gradient at an angle.
    pub fn gradient(mut self, from: Color, to: Color, angle_deg: f32) -> Self {
        self.0 = self.0.gradient(from, to, angle_deg);
        self
    }
    /// Top-to-bottom gradient.
    pub fn gradient_y(mut self, top: Color, bottom: Color) -> Self {
        self.0 = self.0.gradient_y(top, bottom);
        self
    }
    /// Left-to-right gradient.
    pub fn gradient_x(mut self, left: Color, right: Color) -> Self {
        self.0 = self.0.gradient_x(left, right);
        self
    }
    /// Opacity, 0..1.
    pub fn opacity(mut self, o: f32) -> Self {
        self.0 = self.0.opacity(o);
        self
    }
    /// Text color.
    pub fn text_color(mut self, c: Color) -> Self {
        self.0 = self.0.text_color(c);
        self
    }
    /// Text color, mixed with the theme text by `strength` (0..1).
    pub fn text_color_themed(mut self, c: Color, strength: f32) -> Self {
        self.0 = self.0.text_color_themed(c, strength);
        self
    }
    /// Mouse cursor shape.
    pub fn cursor(mut self, c: gui_core::CursorIcon) -> Self {
        self.0 = self.0.cursor(c);
        self
    }
    /// Animate the change over `ms`.
    pub fn transition(mut self, ms: f32) -> Self {
        self.0 = self.0.transition(ms);
        self
    }
    /// Easing curve of the change.
    pub fn ease(mut self, e: Easing) -> Self {
        self.0 = self.0.ease(e);
        self
    }
    /// Scale about the center.
    pub fn scale(mut self, k: f32) -> Self {
        self.0 = self.0.scale(k);
        self
    }
    /// Rotate about the center, degrees.
    pub fn rotate(mut self, deg: f32) -> Self {
        self.0 = self.0.rotate(deg);
        self
    }
    /// Draw the glass look.
    pub fn glass(mut self) -> Self {
        self.0 = self.0.glass();
        self
    }
    /// Glass with explicit settings.
    pub fn glass_with(mut self, g: Glass) -> Self {
        self.0 = self.0.glass_with(g);
        self
    }
    /// Density step.
    pub fn density(mut self, step: i8) -> Self {
        self.0 = self.0.density(step);
        self
    }
}

impl StyleRefinement {
    /// Overlay `o` on top of `self`.
    pub fn refine(&mut self, o: &StyleRefinement) {
        merge!(self, o; width, height, direction, gap, align_items, justify, flex_grow,
               flex_shrink, aspect_ratio, basis, flex_wrap, min_width, min_height, max_width, max_height, absolute,
               overflow_x, overflow_y, overscroll,
               bg, border_width, border_color, radius, shadow, gradient, opacity, visibility, z_index, text_color, text_auto, text_themed, text_size, font_family, font_weight, font_italic, nowrap, line_clamp, cursor, transition_ms, rotate, scale, scale_origin, layout_transition_ms, ease, glass, density);
        for i in 0..4 {
            if o.padding[i].is_some() {
                self.padding[i] = o.padding[i];
            }
            if o.margin[i].is_some() {
                self.margin[i] = o.margin[i];
            }
            if o.inset[i].is_some() {
                self.inset[i] = o.inset[i];
            }
        }
    }
}

impl StyleRefinement {
    /// Like `refine`, and the hover / active / focus / disabled layers merge too (a layer in
    /// `o` is laid over the same layer here).
    pub fn overlay(&mut self, o: &StyleRefinement) {
        self.refine(o);
        fn layer(mine: &mut Option<Box<StyleRefinement>>, theirs: &Option<Box<StyleRefinement>>) {
            if let Some(t) = theirs {
                match mine {
                    Some(m) => m.overlay(t),
                    None => *mine = Some(t.clone()),
                }
            }
        }
        layer(&mut self.hover, &o.hover);
        layer(&mut self.group_hover, &o.group_hover);
        layer(&mut self.group_active, &o.group_active);
        layer(&mut self.active, &o.active);
        layer(&mut self.focus, &o.focus);
        layer(&mut self.focus_inside, &o.focus_inside);
        layer(&mut self.disabled, &o.disabled);
    }
}

impl StyleRefinement {
    /// Base style with the state layers that apply folded in. Order: hover, focus, active;
    /// a disabled node ignores those and takes only the `disabled` layer. The result has no
    /// variants of its own, and building it does not allocate.
    pub fn resolve(&self, st: &StyleState) -> StyleRefinement {
        // every field except the variant boxes is `Copy`, so this stays correct as fields are added
        let mut out = StyleRefinement {
            hover: None,
            group_hover: None,
            group_active: None,
            active: None,
            focus: None,
            focus_inside: None,
            disabled: None,
            ..*self
        };
        if st.disabled {
            if let Some(d) = &self.disabled {
                out.refine(d);
            }
        } else {
            if st.group_hover {
                if let Some(g) = &self.group_hover {
                    out.refine(g);
                }
            }
            if st.group_active {
                if let Some(g) = &self.group_active {
                    out.refine(g);
                }
            }
            if st.hover {
                if let Some(h) = &self.hover {
                    out.refine(h);
                }
            }
            if st.focus_inside {
                if let Some(f) = &self.focus_inside {
                    out.refine(f);
                }
            }
            if st.focus {
                if let Some(f) = &self.focus {
                    out.refine(f);
                }
            }
            if st.active {
                if let Some(a) = &self.active {
                    out.refine(a);
                }
            }
        }
        out
    }
}

/// Implement `style_mut` and you get the whole Tailwind-like API.
pub trait Styled: Sized {
    /// Access to the style being built; the one method an element implements.
    fn style_mut(&mut self) -> &mut StyleRefinement;

    /// Style in one go, from a closure that may decide things as it builds:
    /// `.style(|s| match status { 1 => s.bg(t::accent()).text_color(t::text()), _ => s })`.
    /// The closure gets an empty style and returns it changed; it is laid over the element's own
    /// (later calls win), so every `Styled` method works inside, `hover(..)` included.
    fn style(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        let r = f(StyleRefinement::default());
        self.style_mut().overlay(&r);
        self
    }

    /// Change the element only when `cond` holds:
    /// `div().when(selected, |d| d.bg(t::accent()).text_color(t::text()))`. Unlike `style`, the
    /// closure gets the element itself, so it can add children or handlers too.
    fn when(self, cond: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if cond { f(self) } else { self }
    }

    /// Lay a prepared style over this element's: reusable "classes" built with
    /// `StyleRefinement::default().p(2.0).rounded(1.0).hover(..)`. Later calls win.
    fn apply(mut self, style: &StyleRefinement) -> Self {
        self.style_mut().overlay(style);
        self
    }

    // ---- layout ----
    /// Lay children out left to right.
    fn flex_row(mut self) -> Self {
        self.style_mut().direction = Some(Direction::Row);
        self
    }
    /// Lay children out top to bottom.
    fn flex_col(mut self) -> Self {
        self.style_mut().direction = Some(Direction::Column);
        self
    }
    /// Clip children to this element's box.
    fn overflow_hidden(mut self) -> Self {
        let s = self.style_mut();
        s.overflow_x = Some(Overflow::Hidden);
        s.overflow_y = Some(Overflow::Hidden);
        self
    }
    /// Clip and scroll vertically: mouse wheel, touch pad, PageUp/PageDown and a draggable
    /// scrollbar thumb at the right edge (thin; wider while hovered or dragged).
    fn overflow_y_scroll(mut self) -> Self {
        self.style_mut().overflow_y = Some(Overflow::Scroll);
        self
    }
    /// Clip and scroll horizontally.
    fn overflow_x_scroll(mut self) -> Self {
        self.style_mut().overflow_x = Some(Overflow::Scroll);
        self
    }
    /// Let the wheel pass through to ancestors when this container hits its end
    /// (default is to keep it, see `Overscroll`).
    fn overscroll_chain(mut self) -> Self {
        self.style_mut().overscroll = Some(Overscroll::Chain);
        self
    }
    /// Keep the wheel in this container when it hits its end (the default, see `Overscroll`).
    fn overscroll_contain(mut self) -> Self {
        self.style_mut().overscroll = Some(Overscroll::Contain);
        self
    }
    /// Clip and scroll on both axes.
    fn overflow_scroll(self) -> Self {
        self.overflow_x_scroll().overflow_y_scroll()
    }
    /// CSS `flex: 1`: share the free space, and may shrink below content size. Unlike CSS it also
    /// sets `min_w` / `min_h` to 0 (unless you set them), so a `flex_1()` column holding a long
    /// list fits its parent and a scroll box inside it scrolls, with no `min_h(0.0)` to remember.
    fn flex_1(mut self) -> Self {
        let s = self.style_mut();
        s.flex_grow = Some(1.0);
        s.flex_shrink = Some(1.0);
        s.basis = Some(Length::Px(0.0));
        s.min_width.get_or_insert(Length::Px(0.0));
        s.min_height.get_or_insert(Length::Px(0.0));
        self
    }
    /// Keep `width / height = ratio` (`16.0 / 9.0`). Give one side a size (`w_frac(0.8)`, `w(40.0)`)
    /// and leave the other `auto`: the height follows the width, whatever the window size.
    fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.style_mut().aspect_ratio = Some(ratio);
        self
    }
    /// Initial main size, same units as `w`. With `grow` + `flex_wrap` on the parent this gives
    /// an auto-fitting grid: items wrap when `basis` no longer fits, then stretch to fill.
    fn basis(mut self, n: impl Into<Dim>) -> Self {
        self.style_mut().basis = Some(n.into().length());
        self
    }
    /// Share of the free space this element takes: `.grow(1.0)`, `.grow(2.0)` for twice as much.
    /// Unlike `flex_1()` it leaves shrink and basis alone.
    fn grow(mut self, f: f32) -> Self {
        self.style_mut().flex_grow = Some(f);
        self
    }
    /// `shrink(true)`: may shrink below the natural size when the line is too short.
    /// `shrink(false)`: never does (the default for most elements; use it to protect something from
    /// a sibling's `flex_1()`).
    fn shrink(mut self, on: bool) -> Self {
        self.style_mut().flex_shrink = Some(if on { 1.0 } else { 0.0 });
        self
    }
    /// Let children wrap onto further lines when they don't fit.
    fn flex_wrap(mut self) -> Self {
        self.style_mut().flex_wrap = Some(true);
        self
    }
    /// Minimum width, same units as `w`.
    fn min_w(mut self, n: impl Into<Dim>) -> Self {
        self.style_mut().min_width = Some(n.into().length());
        self
    }
    /// Minimum height, same units as `w`.
    fn min_h(mut self, n: impl Into<Dim>) -> Self {
        self.style_mut().min_height = Some(n.into().length());
        self
    }
    /// Maximum width, same units as `w`.
    fn max_w(mut self, n: impl Into<Dim>) -> Self {
        self.style_mut().max_width = Some(n.into().length());
        self
    }
    /// Maximum height, same units as `w`.
    fn max_h(mut self, n: impl Into<Dim>) -> Self {
        self.style_mut().max_height = Some(n.into().length());
        self
    }

    // ---- positioning ----
    /// Take the element out of flow; place it with `top/right/bottom/left`.
    fn absolute(mut self) -> Self {
        self.style_mut().absolute = Some(true);
        self
    }
    /// Distance from the parent's top edge (scale units); needs `absolute`.
    fn top(mut self, n: f32) -> Self {
        self.style_mut().inset[0] = Some(n * SCALE);
        self
    }
    /// Distance from the parent's right edge (scale units); needs `absolute`.
    fn right(mut self, n: f32) -> Self {
        self.style_mut().inset[1] = Some(n * SCALE);
        self
    }
    /// Distance from the parent's bottom edge (scale units); needs `absolute`.
    fn bottom(mut self, n: f32) -> Self {
        self.style_mut().inset[2] = Some(n * SCALE);
        self
    }
    /// Distance from the parent's left edge (scale units); needs `absolute`.
    fn left(mut self, n: f32) -> Self {
        self.style_mut().inset[3] = Some(n * SCALE);
        self
    }
    /// Same distance (scale units) from all four edges of the parent; needs `absolute`.
    fn inset(mut self, n: f32) -> Self {
        self.style_mut().inset = [Some(n * SCALE); 4];
        self
    }

    // ---- margin / single-side padding ----
    /// Margin; takes the same forms as `p`.
    fn m(mut self, e: impl Into<Edges>) -> Self {
        self.style_mut().margin = e.into().sides();
        self
    }
    /// Left and right margin, scale units.
    fn mx(mut self, n: f32) -> Self {
        let s = self.style_mut();
        s.margin[1] = Some(n * SCALE);
        s.margin[3] = Some(n * SCALE);
        self
    }
    /// Top and bottom margin, scale units.
    fn my(mut self, n: f32) -> Self {
        let s = self.style_mut();
        s.margin[0] = Some(n * SCALE);
        s.margin[2] = Some(n * SCALE);
        self
    }
    /// Top margin, scale units.
    fn mt(mut self, n: f32) -> Self {
        self.style_mut().margin[0] = Some(n * SCALE);
        self
    }
    /// Right margin, scale units.
    fn mr(mut self, n: f32) -> Self {
        self.style_mut().margin[1] = Some(n * SCALE);
        self
    }
    /// Bottom margin, scale units.
    fn mb(mut self, n: f32) -> Self {
        self.style_mut().margin[2] = Some(n * SCALE);
        self
    }
    /// Left margin, scale units.
    fn ml(mut self, n: f32) -> Self {
        self.style_mut().margin[3] = Some(n * SCALE);
        self
    }
    /// Top padding, scale units.
    fn pt(mut self, n: f32) -> Self {
        self.style_mut().padding[0] = Some(n * SCALE);
        self
    }
    /// Right padding, scale units.
    fn pr(mut self, n: f32) -> Self {
        self.style_mut().padding[1] = Some(n * SCALE);
        self
    }
    /// Bottom padding, scale units.
    fn pb(mut self, n: f32) -> Self {
        self.style_mut().padding[2] = Some(n * SCALE);
        self
    }
    /// Left padding, scale units.
    fn pl(mut self, n: f32) -> Self {
        self.style_mut().padding[3] = Some(n * SCALE);
        self
    }
    /// Align children to the start of the cross axis.
    fn items_start(mut self) -> Self {
        self.style_mut().align_items = Some(Align::Start);
        self
    }
    /// Center children on the cross axis.
    fn items_center(mut self) -> Self {
        self.style_mut().align_items = Some(Align::Center);
        self
    }
    /// Align children to the end of the cross axis.
    fn items_end(mut self) -> Self {
        self.style_mut().align_items = Some(Align::End);
        self
    }
    /// Center children on the main axis.
    fn justify_center(mut self) -> Self {
        self.style_mut().justify = Some(Justify::Center);
        self
    }
    /// Spread children along the main axis with the free space between them.
    fn justify_between(mut self) -> Self {
        self.style_mut().justify = Some(Justify::SpaceBetween);
        self
    }
    /// Pack children at the end of the main axis.
    fn justify_end(mut self) -> Self {
        self.style_mut().justify = Some(Justify::End);
        self
    }
    /// Space between children, scale units.
    fn gap(mut self, n: f32) -> Self {
        self.style_mut().gap = Some(n * SCALE);
        self
    }

    // ---- sizing ----
    /// Width: a bare number is in scale units (`.w(4.0)` = 16 px); `px(..)`, `frac(..)`, `full()`, `auto()` say otherwise.
    ///
    /// ```
    /// use gui_style::{px, full, Styled, StyleRefinement};
    /// let _ = StyleRefinement::default().w(4.0).h(px(30.0));
    /// let _ = StyleRefinement::default().w(full());
    /// ```
    fn w(mut self, n: impl Into<Dim>) -> Self {
        self.style_mut().width = Some(n.into().length());
        self
    }
    /// Height, same units as `w`.
    fn h(mut self, n: impl Into<Dim>) -> Self {
        self.style_mut().height = Some(n.into().length());
        self
    }
    /// Width and height, both `n` (same units as `w`): `.size(4.0)`, `.size(full())`.
    fn size(self, n: impl Into<Dim>) -> Self {
        let n = n.into();
        self.w(n).h(n)
    }

    // ---- padding ----
    /// Padding in the 4px scale: `.p(2.0)` or `.p(equal(2.0))` all sides, `.p((x, y))`
    /// horizontal and vertical, `.p((l, t, r, b))` / `.p([l, t, r, b])` per side.
    fn p(mut self, e: impl Into<Edges>) -> Self {
        self.style_mut().padding = e.into().sides();
        self
    }
    /// Left and right padding, scale units.
    fn px(mut self, n: f32) -> Self {
        let s = self.style_mut();
        s.padding[1] = Some(n * SCALE);
        s.padding[3] = Some(n * SCALE);
        self
    }
    /// Top and bottom padding, scale units.
    fn py(mut self, n: f32) -> Self {
        let s = self.style_mut();
        s.padding[0] = Some(n * SCALE);
        s.padding[2] = Some(n * SCALE);
        self
    }

    // ---- visual ----
    /// Background color.
    fn bg(mut self, c: Color) -> Self {
        self.style_mut().bg = Some(c);
        self
    }
    /// Border thickness in raw px.
    fn border(mut self, px: f32) -> Self {
        self.style_mut().border_width = Some(px);
        self
    }
    /// Border color.
    fn border_color(mut self, c: Color) -> Self {
        self.style_mut().border_color = Some(c);
        self
    }
    /// Pill / circle: the renderer clamps the radius to half the shorter side.
    fn rounded_full(mut self) -> Self {
        self.style_mut().radius = Some(Corners::all(9999.0));
        self
    }
    /// Corner radius in the 4px scale: `.rounded(2.0)` all corners, or
    /// `.rounded((tl, tr, br, bl))` / `.rounded([tl, tr, br, bl])` per corner (CSS order):
    /// `.rounded((2.0, 2.0, 0.0, 0.0))` rounds the top.
    fn rounded(mut self, r: impl Into<Corners>) -> Self {
        self.style_mut().radius = Some(r.into().scale(SCALE));
        self
    }
    /// Drop shadow: offset `(dx, dy)` px, soft edge `blur` px.
    fn shadow(mut self, dx: f32, dy: f32, blur: f32, color: Color) -> Self {
        self.style_mut().shadow = Some(Shadow {
            dx,
            dy,
            blur,
            spread: 0.0,
            color,
        });
        self
    }
    /// Grow (or shrink, if negative) the shadow box by `spread` px on every side; needs a `shadow` first.
    fn shadow_spread(mut self, spread: f32) -> Self {
        if let Some(sh) = &mut self.style_mut().shadow {
            sh.spread = spread;
        }
        self
    }
    /// Preset: subtle elevation (cards).
    fn shadow_sm(self) -> Self {
        self.shadow(0.0, 1.0, 4.0, Color::BLACK.with_alpha(0.30))
    }
    /// Preset: medium elevation.
    fn shadow_md(self) -> Self {
        self.shadow(0.0, 4.0, 12.0, Color::BLACK.with_alpha(0.35))
    }
    /// Preset: floating panels (menus, dialogs).
    fn shadow_lg(self) -> Self {
        self.shadow(0.0, 10.0, 28.0, Color::BLACK.with_alpha(0.45))
    }
    /// Remove the shadow.
    fn shadow_none(mut self) -> Self {
        self.style_mut().shadow = None;
        self
    }
    /// Linear gradient fill; `angle_deg` is CSS-style (180 = top to bottom).
    fn gradient(mut self, from: Color, to: Color, angle_deg: f32) -> Self {
        self.style_mut().gradient = Some(Gradient {
            from,
            to,
            angle_deg,
        });
        self
    }
    /// Vertical gradient from `top` to `bottom`.
    fn gradient_y(self, top: Color, bottom: Color) -> Self {
        self.gradient(top, bottom, 180.0)
    }
    /// Horizontal gradient from `left` to `right`.
    fn gradient_x(self, left: Color, right: Color) -> Self {
        self.gradient(left, right, 90.0)
    }
    /// 0.0 = invisible, 1.0 = normal; applies to the whole subtree.
    fn opacity(mut self, o: f32) -> Self {
        self.style_mut().opacity = Some(o.clamp(0.0, 1.0));
        self
    }
    /// `Visibility::Visible` (default), `Invisible` (keeps its space) or `Hidden` (no space).
    /// Hidden and invisible elements are not drawn and get no pointer or keyboard events.
    fn visibility(mut self, v: Visibility) -> Self {
        self.style_mut().visibility = Some(v);
        self
    }
    /// Paint order among siblings; higher is on top.
    fn z_index(mut self, z: i32) -> Self {
        self.style_mut().z_index = Some(z);
        self
    }
    /// Text color for this element and below (inherited).
    fn text_color(mut self, c: Color) -> Self {
        self.style_mut().text_color = Some(c);
        self
    }
    /// The theme's own text color, for widgets: like `text_color(c)`, but inside a
    /// `text_on_glass` ancestor the color chosen for the glass is used instead (multiplied by
    /// `strength`: 1.0 for body text, about 0.65 for muted, 0.4 for disabled). Anything you set
    /// with plain `text_color` is never replaced.
    fn text_color_themed(mut self, c: Color, strength: f32) -> Self {
        let s = self.style_mut();
        s.text_color = Some(c);
        s.text_themed = Some(strength);
        self
    }
    /// Font size in raw px.
    fn text_size(mut self, px: f32) -> Self {
        self.style_mut().text_size = Some(px);
        self
    }
    /// Density for this element and everything below it (inherited; a descendant's own
    /// value wins): -2 extra small .. 0 normal .. 2 extra large. Widgets scale with it.
    fn density(mut self, step: i8) -> Self {
        self.style_mut().density = Some(step.clamp(-2, 2));
        self
    }
    /// Font family for the text in this element and below: a loaded font (`gui::font::load`)
    /// or an installed one ("Consolas"). Inherited like `text_color`.
    fn font_family(mut self, name: &str) -> Self {
        self.style_mut().font_family = Some(gui_core::font::family(name));
        self
    }
    /// 100..=900 (400 normal, 700 bold). Picks the matching weight of the family, or the
    /// nearest one it has.
    fn font_weight(mut self, w: u16) -> Self {
        self.style_mut().font_weight = Some(w.clamp(1, 1000));
        self
    }
    /// Font weight 300.
    fn font_light(self) -> Self {
        self.font_weight(300)
    }
    /// Font weight 400.
    fn font_normal(self) -> Self {
        self.font_weight(400)
    }
    /// Font weight 500.
    fn font_medium(self) -> Self {
        self.font_weight(500)
    }
    /// Font weight 600.
    fn font_semibold(self) -> Self {
        self.font_weight(600)
    }
    /// Font weight 700.
    fn font_bold(self) -> Self {
        self.font_weight(700)
    }
    /// Italic text.
    fn italic(mut self) -> Self {
        self.style_mut().font_italic = Some(true);
        self
    }
    /// Upright text.
    fn not_italic(mut self) -> Self {
        self.style_mut().font_italic = Some(false);
        self
    }

    // ---- state variants ----
    /// `.hover(|s| s.bg(rgb(0x475569)))`
    fn hover(mut self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self {
        let r = f(StateStyle::default()).0;
        self.style_mut().hover = Some(Box::new(r));
        self
    }

    /// While this element, or an ancestor, is the one being pressed (or dragged): a slider's
    /// knob turns to glass while the slider is held: `.group_active(|s| s.scale(1.1))`.
    fn group_active(mut self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self {
        let r = f(StateStyle::default()).0;
        self.style_mut().group_active = Some(Box::new(r));
        self
    }

    /// While the pointer is over this element or any ancestor (a hovered card shows its
    /// buttons): `.group_hover(|s| s.opacity(1.0))`. Pointer only, keyboard focus never
    /// triggers it. Pair with a base `.opacity(0.0)` and `.transition(..)`.
    fn group_hover(mut self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self {
        let r = f(StateStyle::default()).0;
        self.style_mut().group_hover = Some(Box::new(r));
        self
    }

    /// While pressed: `.active(|s| s.bg(rgb(0x1e293b)))`
    fn active(mut self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self {
        let r = f(StateStyle::default()).0;
        self.style_mut().active = Some(Box::new(r));
        self
    }

    /// While keyboard-focused: `.focus(|s| s.border(2.0).border_color(..))`
    fn focus(mut self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self {
        let r = f(StateStyle::default()).0;
        self.style_mut().focus = Some(Box::new(r));
        self
    }

    /// While the element is the keyboard-focused one or inside it (a text field's caret).
    fn focus_inside(mut self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self {
        let r = f(StateStyle::default()).0;
        self.style_mut().focus_inside = Some(Box::new(r));
        self
    }

    /// While the element (or an ancestor) is disabled.
    fn when_disabled(mut self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self {
        let r = f(StateStyle::default()).0;
        self.style_mut().disabled = Some(Box::new(r));
        self
    }

    /// Keep text on a single line.
    fn nowrap(mut self) -> Self {
        self.style_mut().nowrap = Some(true);
        self
    }

    /// Show at most `lines` lines of text; when more was cut, the last line ends in "…".
    /// Needs a width to cut at (a definite width, or a parent that limits it). The text keeps
    /// wrapping at words; combine with `nowrap()` to break only at `\n`.
    fn line_clamp(mut self, lines: u32) -> Self {
        self.style_mut().line_clamp = Some(lines.max(1));
        self
    }

    /// One line, ending in "…" when it does not fit (no wrapping). The text shrinks to the room
    /// its parent gives it, so put it in a row or column with a bounded width.
    fn truncate(mut self) -> Self {
        let s = self.style_mut();
        s.nowrap = Some(true);
        s.line_clamp = Some(1);
        self
    }

    /// Mouse cursor shape while the pointer is over this element.
    fn cursor(mut self, c: gui_core::CursorIcon) -> Self {
        self.style_mut().cursor = Some(c);
        self
    }

    /// Tween paint properties over `ms` milliseconds whenever the resolved style changes.
    fn transition(mut self, ms: f32) -> Self {
        self.style_mut().transition_ms = Some(ms);
        self
    }

    /// Glide to a new position / size after layout changes (see `layout_transition_ms`).
    fn layout_transition(mut self, ms: f32) -> Self {
        self.style_mut().layout_transition_ms = Some(ms);
        self
    }

    /// The curve of `.transition(..)` and `.layout_transition(..)`: `Easing::spring(0.3)` for a
    /// springy settle, `Easing::Linear`, ...
    /// Make this box a glass panel (frosts and bends what is drawn behind it).
    fn glass(mut self) -> Self {
        self.style_mut().glass = Some(Glass::pane());
        self
    }
    /// A glass panel with your own settings.
    fn glass_with(mut self, g: Glass) -> Self {
        self.style_mut().glass = Some(g);
        self
    }
    /// Text color for everything inside this glass element that picks one up from its
    /// ancestors (text and icons without a color of their own), chosen by how bright the
    /// picture behind the glass is: `on_dark` over a dark backdrop, `on_light` over a light one.
    /// The glass must be named (`.name("dock")`) so the renderer measures it; unnamed glass
    /// counts as dark. The choice has a small hysteresis so text doesn't flicker around the
    /// middle. Built-in widgets (labels, buttons without a solid fill, icons, nav text) follow it too.
    ///
    /// ```ignore
    /// div().glass().name("dock").text_on_glass(rgb(0xffffff), rgb(0x0f172a)).child(text("Dock"))
    /// ```
    fn text_on_glass(mut self, on_dark: Color, on_light: Color) -> Self {
        self.style_mut().text_auto = Some((on_dark, on_light));
        self
    }
    /// A clear, sharp piece of glass (a selection pill); put it inside a `.glass()` panel.
    fn lens(mut self) -> Self {
        self.style_mut().glass = Some(Glass::lens());
        self
    }
    /// Set the curve of `.transition(..)` and `.layout_transition(..)` (default: ease-out).
    fn ease(mut self, e: Easing) -> Self {
        self.style_mut().ease = Some(e);
        self
    }

    /// Scale the element about its center: `.active(|s| s.scale(0.96))` is a press effect
    /// (give it `.transition(..)` to ease it).
    fn scale(mut self, k: f32) -> Self {
        self.style_mut().scale = Some(k.max(0.0));
        self
    }
    /// Which point `scale` holds still, as fractions of the element's box (default the center,
    /// `(0.5, 0.5)`). A panel pinned to the bottom-right shrinks toward its corner, and stays
    /// pinned, with `.scale(0.6).scale_origin(1.0, 1.0)`. Not animated: set it once.
    fn scale_origin(mut self, x: f32, y: f32) -> Self {
        self.style_mut().scale_origin = Some((x, y));
        self
    }
    /// Rotate an icon (degrees, clockwise); animates with `.transition(ms)`.
    fn rotate(mut self, deg: f32) -> Self {
        self.style_mut().rotate = Some(deg);
        self
    }
}

impl Styled for StyleRefinement {
    fn style_mut(&mut self) -> &mut StyleRefinement {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gui_core::rgb;

    fn styled() -> StyleRefinement {
        StyleRefinement::default()
            .bg(rgb(0x000001))
            .hover(|s| s.bg(rgb(0x000002)))
            .focus(|s| s.bg(rgb(0x000003)))
            .active(|s| s.bg(rgb(0x000004)))
            .when_disabled(|s| s.bg(rgb(0x000009)))
    }

    fn bg(s: &StyleRefinement, st: StyleState) -> Color {
        s.resolve(&st).bg.unwrap()
    }

    #[test]
    fn padding_and_radius_take_one_value_or_per_side() {
        let s = StyleRefinement::default().p(2.0);
        assert_eq!(s.padding, [Some(2.0 * SCALE); 4]);
        assert_eq!(StyleRefinement::default().p(equal(2.0)).padding, s.padding);
        let s = StyleRefinement::default().p((1.0, 2.0, 3.0, 4.0)); // l, t, r, b
        assert_eq!(
            s.padding,
            [
                Some(2.0 * SCALE),
                Some(3.0 * SCALE),
                Some(4.0 * SCALE),
                Some(1.0 * SCALE)
            ]
        ); // stored top, right, bottom, left
        let s = StyleRefinement::default().p((3.0, 1.0));
        assert_eq!(s.padding[1], Some(3.0 * SCALE));
        assert_eq!(s.padding[0], Some(1.0 * SCALE));
        assert_eq!(
            StyleRefinement::default().m([1.0, 0.0, 0.0, 0.0]).margin[3],
            Some(SCALE)
        );
        let r = StyleRefinement::default()
            .rounded((2.0, 0.0, 0.0, 1.0))
            .radius
            .unwrap();
        assert_eq!((r.tl, r.tr, r.br, r.bl), (2.0 * SCALE, 0.0, 0.0, SCALE));
        assert_eq!(
            StyleRefinement::default().rounded(1.0).radius,
            Some(Corners::all(SCALE))
        );
    }

    #[test]
    fn apply_overlays_a_prepared_style_including_state_layers() {
        let base = StyleRefinement::default()
            .px(2.0)
            .bg(Color::WHITE)
            .hover(|s| s.bg(Color::BLACK));
        let tweak = StyleRefinement::default().px(4.0).hover(|s| s.opacity(0.5));
        let merged = StyleRefinement::default().apply(&base).apply(&tweak);
        let hov = merged.resolve(&StyleState {
            hover: true,
            ..Default::default()
        });
        assert_eq!(merged.padding[1], Some(4.0 * SCALE), "later wins");
        assert_eq!(
            hov.bg,
            Some(Color::BLACK),
            "hover layers merged, not replaced"
        );
        assert_eq!(hov.opacity, Some(0.5));
    }

    #[test]
    fn layers_apply_in_order() {
        let s = styled();
        let none = StyleState::default();
        assert_eq!(bg(&s, none), rgb(0x000001));
        assert_eq!(
            bg(
                &s,
                StyleState {
                    hover: true,
                    ..none
                }
            ),
            rgb(0x000002)
        );
        assert_eq!(
            bg(
                &s,
                StyleState {
                    hover: true,
                    focus: true,
                    ..none
                }
            ),
            rgb(0x000003)
        );
        assert_eq!(
            bg(
                &s,
                StyleState {
                    hover: true,
                    focus: true,
                    active: true,
                    ..none
                }
            ),
            rgb(0x000004)
        );
    }

    #[test]
    fn disabled_ignores_other_layers() {
        let s = styled();
        let st = StyleState {
            hover: true,
            group_hover: true,
            group_active: true,
            active: true,
            focus: true,
            focus_inside: true,
            disabled: true,
        };
        assert_eq!(bg(&s, st), rgb(0x000009));
    }

    #[test]
    fn resolved_style_has_no_variants() {
        let r = styled().resolve(&StyleState {
            hover: true,
            ..Default::default()
        });
        assert!(
            r.hover.is_none() && r.active.is_none() && r.focus.is_none() && r.disabled.is_none()
        );
    }
}
