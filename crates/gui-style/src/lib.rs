//! Tailwind-like styling. Independent of taffy: gui-ui converts to taffy styles.
//!
//! Spacing methods use a 4px scale like Tailwind: `.p(4.0)` = 16px, `.gap(2.0)` = 8px.
//! Use the `*_px` variants for raw pixels.

use gui_core::{Color, Corners};

mod anim;
pub use anim::{Animation, Easing, ExitSpace, Keyframe, Repeat, Sample};

/// Four per-side values in the 4px scale, as `(left, top, right, bottom)`.
/// `f32` converts to all sides, `(x, y)` to horizontal and vertical.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub l: f32,
    pub t: f32,
    pub r: f32,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Px(f32),
    /// Fraction of parent, 1.0 = 100%.
    Percent(f32),
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Justify {
    Start,
    Center,
    End,
    SpaceBetween,
}

/// What happens to children that extend past the element's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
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

pub const SCALE: f32 = 4.0;

/// Drop shadow behind the box (CSS `box-shadow` without `inset`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub dx: f32,
    pub dy: f32,
    /// soft edge width in px
    pub blur: f32,
    /// grows (or shrinks, if negative) the shadow box on every side
    pub spread: f32,
    pub color: Color,
}

/// Two-stop linear gradient replacing the flat `bg`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    pub from: Color,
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

/// A partial style: only the `Some` fields override.
#[derive(Clone, Debug, Default)]
pub struct StyleRefinement {
    // layout
    pub width: Option<Length>,
    pub height: Option<Length>,
    pub direction: Option<Direction>,
    pub gap: Option<f32>,
    /// top, right, bottom, left
    pub padding: [Option<f32>; 4],
    pub align_items: Option<Align>,
    pub justify: Option<Justify>,
    pub flex_grow: Option<f32>,
    pub flex_shrink: Option<f32>,
    /// initial main size before grow/shrink (`0` + grow 1 = "share the free space")
    pub basis: Option<Length>,
    pub flex_wrap: Option<bool>,
    /// top, right, bottom, left
    pub margin: [Option<f32>; 4],
    pub min_width: Option<Length>,
    pub min_height: Option<Length>,
    pub max_width: Option<Length>,
    pub max_height: Option<Length>,
    /// Out of flow: positioned by `inset` relative to the parent, ignored by siblings' layout.
    pub absolute: Option<bool>,
    /// top, right, bottom, left (only meaningful with `absolute`)
    pub inset: [Option<f32>; 4],
    pub overflow_x: Option<Overflow>,
    pub overflow_y: Option<Overflow>,
    pub overscroll: Option<Overscroll>,
    // visual
    pub bg: Option<Color>,
    pub border_width: Option<f32>,
    pub border_color: Option<Color>,
    pub radius: Option<Corners>,
    pub shadow: Option<Shadow>,
    pub gradient: Option<Gradient>,
    /// 0..=1, multiplies the alpha of this element and everything inside it. Not inherited.
    pub opacity: Option<f32>,
    /// Paint (and hit-test) order among siblings; higher is on top, ties keep tree order.
    pub z_index: Option<i32>,
    pub text_color: Option<Color>,
    pub text_size: Option<f32>,
    /// Face of the text in this element and below (inherited): family, weight, italic.
    pub font_family: Option<gui_core::FamilyId>,
    pub font_weight: Option<u16>,
    pub font_italic: Option<bool>,
    /// Text stays on one line (buttons, badges, tabs) instead of wrapping at the box width.
    pub nowrap: Option<bool>,
    /// Mouse cursor over this element (inherited by descendants without their own).
    pub cursor: Option<gui_core::CursorIcon>,
    /// Paint-only properties (colors, radius, border) tween over this many ms when the
    /// resolved style changes (e.g. on hover). Layout properties never animate.
    pub transition_ms: Option<f32>,
    /// Icon rotation in degrees (clockwise); tweens with `transition_ms`.
    pub rotate: Option<f32>,
    /// When this element's box moves or resizes inside its parent after a layout change, it
    /// glides there over this many ms instead of jumping (visual only; hit-testing and
    /// siblings use the final layout). Give moving siblings one too to make a list flow.
    pub layout_transition_ms: Option<f32>,
    /// The curve of `transition` and `layout_transition` (default: ease-out). A spring gives
    /// them a little overshoot.
    pub ease: Option<Easing>,
    // state variants (layered over the base style, see `resolve`)
    pub hover: Option<Box<StyleRefinement>>,
    pub active: Option<Box<StyleRefinement>>,
    pub focus: Option<Box<StyleRefinement>>,
    pub focus_inside: Option<Box<StyleRefinement>>,
    pub disabled: Option<Box<StyleRefinement>>,
}

/// Which state layers apply to a node right now.
#[derive(Clone, Copy, Debug, Default)]
pub struct StyleState {
    pub hover: bool,
    pub active: bool,
    pub focus: bool,
    /// the node is, or sits inside, the keyboard-focused element
    pub focus_inside: bool,
    pub disabled: bool,
}

macro_rules! merge {
    ($s:ident, $o:ident; $($f:ident),* $(,)?) => {
        $( if $o.$f.is_some() { $s.$f = $o.$f.clone(); } )*
    };
}

impl StyleRefinement {
    /// Overlay `o` on top of `self`.
    pub fn refine(&mut self, o: &StyleRefinement) {
        merge!(self, o; width, height, direction, gap, align_items, justify, flex_grow,
               flex_shrink, basis, flex_wrap, min_width, min_height, max_width, max_height, absolute,
               overflow_x, overflow_y, overscroll,
               bg, border_width, border_color, radius, shadow, gradient, opacity, z_index, text_color, text_size, font_family, font_weight, font_italic, nowrap, cursor, transition_ms, rotate, layout_transition_ms, ease);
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
    fn style_mut(&mut self) -> &mut StyleRefinement;

    /// Lay a prepared style over this element's: reusable "classes" built with
    /// `StyleRefinement::default().p(2.0).rounded(1.0).hover(..)`. Later calls win.
    fn apply(mut self, style: &StyleRefinement) -> Self {
        self.style_mut().overlay(style);
        self
    }

    // ---- layout ----
    fn flex_row(mut self) -> Self {
        self.style_mut().direction = Some(Direction::Row);
        self
    }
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
    /// Clip and scroll vertically.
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
    fn overscroll_contain(mut self) -> Self {
        self.style_mut().overscroll = Some(Overscroll::Contain);
        self
    }
    fn overflow_scroll(self) -> Self {
        self.overflow_x_scroll().overflow_y_scroll()
    }
    /// CSS `flex: 1`: share the free space, may shrink below content size.
    fn flex_1(mut self) -> Self {
        let s = self.style_mut();
        s.flex_grow = Some(1.0);
        s.flex_shrink = Some(1.0);
        s.basis = Some(Length::Px(0.0));
        self
    }
    fn grow(mut self) -> Self {
        self.style_mut().flex_grow = Some(1.0);
        self
    }
    /// Proportional grow, e.g. `.flex_grow(2.0)`.
    fn flex_grow(mut self, f: f32) -> Self {
        self.style_mut().flex_grow = Some(f);
        self
    }
    /// Allow shrinking below the natural size when the line is too short.
    fn shrink(mut self) -> Self {
        self.style_mut().flex_shrink = Some(1.0);
        self
    }
    /// Initial main size (scale units). With `grow` + `flex_wrap` on the parent this gives
    /// an auto-fitting grid: items wrap when `basis` no longer fits, then stretch to fill.
    fn basis(mut self, n: f32) -> Self {
        self.style_mut().basis = Some(Length::Px(n * SCALE));
        self
    }
    fn flex_wrap(mut self) -> Self {
        self.style_mut().flex_wrap = Some(true);
        self
    }
    fn min_w(mut self, n: f32) -> Self {
        self.style_mut().min_width = Some(Length::Px(n * SCALE));
        self
    }
    fn min_h(mut self, n: f32) -> Self {
        self.style_mut().min_height = Some(Length::Px(n * SCALE));
        self
    }
    fn max_w(mut self, n: f32) -> Self {
        self.style_mut().max_width = Some(Length::Px(n * SCALE));
        self
    }
    fn max_h(mut self, n: f32) -> Self {
        self.style_mut().max_height = Some(Length::Px(n * SCALE));
        self
    }
    /// Fraction of the parent's width, `0.5` = half.
    fn w_frac(mut self, f: f32) -> Self {
        self.style_mut().width = Some(Length::Percent(f));
        self
    }
    fn h_frac(mut self, f: f32) -> Self {
        self.style_mut().height = Some(Length::Percent(f));
        self
    }

    // ---- positioning ----
    /// Take the element out of flow; place it with `top/right/bottom/left`.
    fn absolute(mut self) -> Self {
        self.style_mut().absolute = Some(true);
        self
    }
    fn top(mut self, n: f32) -> Self {
        self.style_mut().inset[0] = Some(n * SCALE);
        self
    }
    fn right(mut self, n: f32) -> Self {
        self.style_mut().inset[1] = Some(n * SCALE);
        self
    }
    fn bottom(mut self, n: f32) -> Self {
        self.style_mut().inset[2] = Some(n * SCALE);
        self
    }
    fn left(mut self, n: f32) -> Self {
        self.style_mut().inset[3] = Some(n * SCALE);
        self
    }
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
    fn mx(mut self, n: f32) -> Self {
        let s = self.style_mut();
        s.margin[1] = Some(n * SCALE);
        s.margin[3] = Some(n * SCALE);
        self
    }
    fn my(mut self, n: f32) -> Self {
        let s = self.style_mut();
        s.margin[0] = Some(n * SCALE);
        s.margin[2] = Some(n * SCALE);
        self
    }
    fn mt(mut self, n: f32) -> Self {
        self.style_mut().margin[0] = Some(n * SCALE);
        self
    }
    fn mr(mut self, n: f32) -> Self {
        self.style_mut().margin[1] = Some(n * SCALE);
        self
    }
    fn mb(mut self, n: f32) -> Self {
        self.style_mut().margin[2] = Some(n * SCALE);
        self
    }
    fn ml(mut self, n: f32) -> Self {
        self.style_mut().margin[3] = Some(n * SCALE);
        self
    }
    fn pt(mut self, n: f32) -> Self {
        self.style_mut().padding[0] = Some(n * SCALE);
        self
    }
    fn pr(mut self, n: f32) -> Self {
        self.style_mut().padding[1] = Some(n * SCALE);
        self
    }
    fn pb(mut self, n: f32) -> Self {
        self.style_mut().padding[2] = Some(n * SCALE);
        self
    }
    fn pl(mut self, n: f32) -> Self {
        self.style_mut().padding[3] = Some(n * SCALE);
        self
    }
    fn items_start(mut self) -> Self {
        self.style_mut().align_items = Some(Align::Start);
        self
    }
    fn items_center(mut self) -> Self {
        self.style_mut().align_items = Some(Align::Center);
        self
    }
    fn items_end(mut self) -> Self {
        self.style_mut().align_items = Some(Align::End);
        self
    }
    fn justify_center(mut self) -> Self {
        self.style_mut().justify = Some(Justify::Center);
        self
    }
    fn justify_between(mut self) -> Self {
        self.style_mut().justify = Some(Justify::SpaceBetween);
        self
    }
    fn justify_end(mut self) -> Self {
        self.style_mut().justify = Some(Justify::End);
        self
    }
    fn gap(mut self, n: f32) -> Self {
        self.style_mut().gap = Some(n * SCALE);
        self
    }

    // ---- sizing ----
    fn w(mut self, n: f32) -> Self {
        self.style_mut().width = Some(Length::Px(n * SCALE));
        self
    }
    fn h(mut self, n: f32) -> Self {
        self.style_mut().height = Some(Length::Px(n * SCALE));
        self
    }
    fn size(self, n: f32) -> Self {
        self.w(n).h(n)
    }
    fn w_px(mut self, px: f32) -> Self {
        self.style_mut().width = Some(Length::Px(px));
        self
    }
    fn h_px(mut self, px: f32) -> Self {
        self.style_mut().height = Some(Length::Px(px));
        self
    }
    fn w_full(mut self) -> Self {
        self.style_mut().width = Some(Length::Percent(1.0));
        self
    }
    fn h_full(mut self) -> Self {
        self.style_mut().height = Some(Length::Percent(1.0));
        self
    }
    fn size_full(self) -> Self {
        self.w_full().h_full()
    }

    // ---- padding ----
    /// Padding in the 4px scale: `.p(2.0)` or `.p(equal(2.0))` all sides, `.p((x, y))`
    /// horizontal and vertical, `.p((l, t, r, b))` / `.p([l, t, r, b])` per side.
    fn p(mut self, e: impl Into<Edges>) -> Self {
        self.style_mut().padding = e.into().sides();
        self
    }
    fn px(mut self, n: f32) -> Self {
        let s = self.style_mut();
        s.padding[1] = Some(n * SCALE);
        s.padding[3] = Some(n * SCALE);
        self
    }
    fn py(mut self, n: f32) -> Self {
        let s = self.style_mut();
        s.padding[0] = Some(n * SCALE);
        s.padding[2] = Some(n * SCALE);
        self
    }

    // ---- visual ----
    fn bg(mut self, c: Color) -> Self {
        self.style_mut().bg = Some(c);
        self
    }
    fn border(mut self, px: f32) -> Self {
        self.style_mut().border_width = Some(px);
        self
    }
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
    fn shadow_md(self) -> Self {
        self.shadow(0.0, 4.0, 12.0, Color::BLACK.with_alpha(0.35))
    }
    /// Preset: floating panels (menus, dialogs).
    fn shadow_lg(self) -> Self {
        self.shadow(0.0, 10.0, 28.0, Color::BLACK.with_alpha(0.45))
    }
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
    fn gradient_y(self, top: Color, bottom: Color) -> Self {
        self.gradient(top, bottom, 180.0)
    }
    fn gradient_x(self, left: Color, right: Color) -> Self {
        self.gradient(left, right, 90.0)
    }
    /// 0.0 = invisible, 1.0 = normal; applies to the whole subtree.
    fn opacity(mut self, o: f32) -> Self {
        self.style_mut().opacity = Some(o.clamp(0.0, 1.0));
        self
    }
    fn z_index(mut self, z: i32) -> Self {
        self.style_mut().z_index = Some(z);
        self
    }
    fn text_color(mut self, c: Color) -> Self {
        self.style_mut().text_color = Some(c);
        self
    }
    fn text_size(mut self, px: f32) -> Self {
        self.style_mut().text_size = Some(px);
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
    fn font_light(self) -> Self {
        self.font_weight(300)
    }
    fn font_normal(self) -> Self {
        self.font_weight(400)
    }
    fn font_medium(self) -> Self {
        self.font_weight(500)
    }
    fn font_semibold(self) -> Self {
        self.font_weight(600)
    }
    fn font_bold(self) -> Self {
        self.font_weight(700)
    }
    fn italic(mut self) -> Self {
        self.style_mut().font_italic = Some(true);
        self
    }
    fn not_italic(mut self) -> Self {
        self.style_mut().font_italic = Some(false);
        self
    }

    // ---- state variants ----
    /// `.hover(|s| s.bg(rgb(0x475569)))`
    fn hover(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        let r = f(StyleRefinement::default());
        self.style_mut().hover = Some(Box::new(r));
        self
    }

    /// While pressed: `.active(|s| s.bg(rgb(0x1e293b)))`
    fn active(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        let r = f(StyleRefinement::default());
        self.style_mut().active = Some(Box::new(r));
        self
    }

    /// While keyboard-focused: `.focus(|s| s.border(2.0).border_color(..))`
    fn focus(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        let r = f(StyleRefinement::default());
        self.style_mut().focus = Some(Box::new(r));
        self
    }

    /// While the element is the keyboard-focused one or inside it (a text field's caret).
    fn focus_inside(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        let r = f(StyleRefinement::default());
        self.style_mut().focus_inside = Some(Box::new(r));
        self
    }

    /// While the element (or an ancestor) is disabled.
    fn when_disabled(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        let r = f(StyleRefinement::default());
        self.style_mut().disabled = Some(Box::new(r));
        self
    }

    /// Keep text on a single line.
    fn nowrap(mut self) -> Self {
        self.style_mut().nowrap = Some(true);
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
    fn ease(mut self, e: Easing) -> Self {
        self.style_mut().ease = Some(e);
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
