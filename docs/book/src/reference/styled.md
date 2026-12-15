# Styling methods

Every method of the `Styled` trait, which `Element`, every widget (`Built`) and `StyleRefinement` implement. Lengths are in scale units (1 unit = 4 px) unless the name says `_px`. Generated from the source by `tools/gen_book_reference.py`.

## General

### `style`

```rust
fn style(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self
```

Style in one go, from a closure that may decide things as it builds: `.style(|s| match status { 1 => s.bg(t::accent()).text_color(t::text()), _ => s })`. The closure gets an empty style and returns it changed; it is laid over the element's own (later calls win), so every `Styled` method works inside, `hover(..)` included.

### `when`

```rust
fn when(self, cond: bool, f: impl FnOnce(Self) -> Self) -> Self
```

Change the element only when `cond` holds: `div().when(selected, |d| d.bg(t::accent()).text_color(t::text()))`. Unlike `style`, the closure gets the element itself, so it can add children or handlers too.

### `apply`

```rust
fn apply(self, style: &StyleRefinement) -> Self
```

Lay a prepared style over this element's: reusable "classes" built with `StyleRefinement::default().p(2.0).rounded(1.0).hover(..)`. Later calls win.

## Layout

### `flex_row`

```rust
fn flex_row(self) -> Self
```

Lay children out left to right.

### `flex_col`

```rust
fn flex_col(self) -> Self
```

Lay children out top to bottom.

### `overflow_hidden`

```rust
fn overflow_hidden(self) -> Self
```

Clip children to this element's box.

### `overflow_y_scroll`

```rust
fn overflow_y_scroll(self) -> Self
```

Clip and scroll vertically: mouse wheel, touch pad, PageUp/PageDown and a draggable scrollbar thumb at the right edge (thin; wider while hovered or dragged).

### `overflow_x_scroll`

```rust
fn overflow_x_scroll(self) -> Self
```

Clip and scroll horizontally.

### `overscroll_chain`

```rust
fn overscroll_chain(self) -> Self
```

Let the wheel pass through to ancestors when this container hits its end (default is to keep it, see `Overscroll`).

### `overscroll_contain`

```rust
fn overscroll_contain(self) -> Self
```

Keep the wheel in this container when it hits its end (the default, see `Overscroll`).

### `overflow_scroll`

```rust
fn overflow_scroll(self) -> Self
```

Clip and scroll on both axes.

### `flex_1`

```rust
fn flex_1(self) -> Self
```

CSS `flex: 1`: share the free space, and may shrink below content size. Unlike CSS it also sets `min_w` / `min_h` to 0 (unless you set them), so a `flex_1()` column holding a long list fits its parent and a scroll box inside it scrolls, with no `min_h(0.0)` to remember.

### `grow`

```rust
fn grow(self) -> Self
```

Take free space in proportion 1 (`flex_grow(1.0)`), without changing shrink or basis.

### `flex_grow`

```rust
fn flex_grow(self, f: f32) -> Self
```

Proportional grow, e.g. `.flex_grow(2.0)`.

### `shrink`

```rust
fn shrink(self) -> Self
```

Allow shrinking below the natural size when the line is too short.

### `no_shrink`

```rust
fn no_shrink(self) -> Self
```

Never shrink below the natural size, even when the line is too short (the default for most elements; use it to protect something from a sibling's `flex_1()`).

### `w_auto`

```rust
fn w_auto(self) -> Self
```

Width follows the content / layout (undo a fixed width, e.g. the intrinsic size of an `image`).

### `h_auto`

```rust
fn h_auto(self) -> Self
```

Height follows the content / layout (undo a fixed height, e.g. the intrinsic size of an `image`).

### `aspect_ratio`

```rust
fn aspect_ratio(self, ratio: f32) -> Self
```

Keep `width / height = ratio` (`16.0 / 9.0`). Give one side a size (`w_frac(0.8)`, `w(40.0)`) and leave the other `auto`: the height follows the width, whatever the window size.

### `basis`

```rust
fn basis(self, n: f32) -> Self
```

Initial main size (scale units). With `grow` + `flex_wrap` on the parent this gives an auto-fitting grid: items wrap when `basis` no longer fits, then stretch to fill.

### `flex_wrap`

```rust
fn flex_wrap(self) -> Self
```

Let children wrap onto further lines when they don't fit.

### `min_w`

```rust
fn min_w(self, n: f32) -> Self
```

Minimum width, scale units.

### `min_h`

```rust
fn min_h(self, n: f32) -> Self
```

Minimum height, scale units.

### `max_w`

```rust
fn max_w(self, n: f32) -> Self
```

Maximum width, scale units.

### `max_h`

```rust
fn max_h(self, n: f32) -> Self
```

Maximum height, scale units.

### `w_frac`

```rust
fn w_frac(self, f: f32) -> Self
```

Fraction of the parent's width, `0.5` = half.

### `h_frac`

```rust
fn h_frac(self, f: f32) -> Self
```

Fraction of the parent's height, `0.5` = half.

## Positioning

### `absolute`

```rust
fn absolute(self) -> Self
```

Take the element out of flow; place it with `top/right/bottom/left`.

### `top`

```rust
fn top(self, n: f32) -> Self
```

Distance from the parent's top edge (scale units); needs `absolute`.

### `right`

```rust
fn right(self, n: f32) -> Self
```

Distance from the parent's right edge (scale units); needs `absolute`.

### `bottom`

```rust
fn bottom(self, n: f32) -> Self
```

Distance from the parent's bottom edge (scale units); needs `absolute`.

### `left`

```rust
fn left(self, n: f32) -> Self
```

Distance from the parent's left edge (scale units); needs `absolute`.

### `inset`

```rust
fn inset(self, n: f32) -> Self
```

Same distance (scale units) from all four edges of the parent; needs `absolute`.

## Margin / single-side padding

### `m`

```rust
fn m(self, e: impl Into<Edges>) -> Self
```

Margin; takes the same forms as `p`.

### `mx`

```rust
fn mx(self, n: f32) -> Self
```

Left and right margin, scale units.

### `my`

```rust
fn my(self, n: f32) -> Self
```

Top and bottom margin, scale units.

### `mt`

```rust
fn mt(self, n: f32) -> Self
```

Top margin, scale units.

### `mr`

```rust
fn mr(self, n: f32) -> Self
```

Right margin, scale units.

### `mb`

```rust
fn mb(self, n: f32) -> Self
```

Bottom margin, scale units.

### `ml`

```rust
fn ml(self, n: f32) -> Self
```

Left margin, scale units.

### `pt`

```rust
fn pt(self, n: f32) -> Self
```

Top padding, scale units.

### `pr`

```rust
fn pr(self, n: f32) -> Self
```

Right padding, scale units.

### `pb`

```rust
fn pb(self, n: f32) -> Self
```

Bottom padding, scale units.

### `pl`

```rust
fn pl(self, n: f32) -> Self
```

Left padding, scale units.

### `items_start`

```rust
fn items_start(self) -> Self
```

Align children to the start of the cross axis.

### `items_center`

```rust
fn items_center(self) -> Self
```

Center children on the cross axis.

### `items_end`

```rust
fn items_end(self) -> Self
```

Align children to the end of the cross axis.

### `justify_center`

```rust
fn justify_center(self) -> Self
```

Center children on the main axis.

### `justify_between`

```rust
fn justify_between(self) -> Self
```

Spread children along the main axis with the free space between them.

### `justify_end`

```rust
fn justify_end(self) -> Self
```

Pack children at the end of the main axis.

### `gap`

```rust
fn gap(self, n: f32) -> Self
```

Space between children, scale units.

## Sizing

### `w`

```rust
fn w(self, n: f32) -> Self
```

Width, scale units (`.w(4.0)` = 16px).

### `h`

```rust
fn h(self, n: f32) -> Self
```

Height, scale units (`.h(4.0)` = 16px).

### `size`

```rust
fn size(self, n: f32) -> Self
```

Width and height, both `n` scale units.

### `w_px`

```rust
fn w_px(self, px: f32) -> Self
```

Width in raw px.

### `h_px`

```rust
fn h_px(self, px: f32) -> Self
```

Height in raw px.

### `w_full`

```rust
fn w_full(self) -> Self
```

Width 100% of the parent.

### `h_full`

```rust
fn h_full(self) -> Self
```

Height 100% of the parent.

### `size_full`

```rust
fn size_full(self) -> Self
```

Width and height 100% of the parent.

## Padding

### `p`

```rust
fn p(self, e: impl Into<Edges>) -> Self
```

Padding in the 4px scale: `.p(2.0)` or `.p(equal(2.0))` all sides, `.p((x, y))` horizontal and vertical, `.p((l, t, r, b))` / `.p([l, t, r, b])` per side.

### `px`

```rust
fn px(self, n: f32) -> Self
```

Left and right padding, scale units.

### `py`

```rust
fn py(self, n: f32) -> Self
```

Top and bottom padding, scale units.

## Visual

### `bg`

```rust
fn bg(self, c: Color) -> Self
```

Background color.

### `border`

```rust
fn border(self, px: f32) -> Self
```

Border thickness in raw px.

### `border_color`

```rust
fn border_color(self, c: Color) -> Self
```

Border color.

### `rounded_full`

```rust
fn rounded_full(self) -> Self
```

Pill / circle: the renderer clamps the radius to half the shorter side.

### `rounded`

```rust
fn rounded(self, r: impl Into<Corners>) -> Self
```

Corner radius in the 4px scale: `.rounded(2.0)` all corners, or `.rounded((tl, tr, br, bl))` / `.rounded([tl, tr, br, bl])` per corner (CSS order): `.rounded((2.0, 2.0, 0.0, 0.0))` rounds the top.

### `shadow`

```rust
fn shadow(self, dx: f32, dy: f32, blur: f32, color: Color) -> Self
```

Drop shadow: offset `(dx, dy)` px, soft edge `blur` px.

### `shadow_spread`

```rust
fn shadow_spread(self, spread: f32) -> Self
```

Grow (or shrink, if negative) the shadow box by `spread` px on every side; needs a `shadow` first.

### `shadow_sm`

```rust
fn shadow_sm(self) -> Self
```

Preset: subtle elevation (cards).

### `shadow_md`

```rust
fn shadow_md(self) -> Self
```

Preset: medium elevation.

### `shadow_lg`

```rust
fn shadow_lg(self) -> Self
```

Preset: floating panels (menus, dialogs).

### `shadow_none`

```rust
fn shadow_none(self) -> Self
```

Remove the shadow.

### `gradient`

```rust
fn gradient(self, from: Color, to: Color, angle_deg: f32) -> Self
```

Linear gradient fill; `angle_deg` is CSS-style (180 = top to bottom).

### `gradient_y`

```rust
fn gradient_y(self, top: Color, bottom: Color) -> Self
```

Vertical gradient from `top` to `bottom`.

### `gradient_x`

```rust
fn gradient_x(self, left: Color, right: Color) -> Self
```

Horizontal gradient from `left` to `right`.

### `opacity`

```rust
fn opacity(self, o: f32) -> Self
```

0.0 = invisible, 1.0 = normal; applies to the whole subtree.

### `visibility`

```rust
fn visibility(self, v: Visibility) -> Self
```

`Visibility::Visible` (default), `Invisible` (keeps its space) or `Hidden` (no space). Hidden and invisible elements are not drawn and get no pointer or keyboard events.

### `z_index`

```rust
fn z_index(self, z: i32) -> Self
```

Paint order among siblings; higher is on top.

### `text_color`

```rust
fn text_color(self, c: Color) -> Self
```

Text color for this element and below (inherited).

### `text_color_themed`

```rust
fn text_color_themed(self, c: Color, strength: f32) -> Self
```

The theme's own text color, for widgets: like `text_color(c)`, but inside a `text_on_glass` ancestor the color chosen for the glass is used instead (multiplied by `strength`: 1.0 for body text, about 0.65 for muted, 0.4 for disabled). Anything you set with plain `text_color` is never replaced.

### `text_size`

```rust
fn text_size(self, px: f32) -> Self
```

Font size in raw px.

### `density`

```rust
fn density(self, step: i8) -> Self
```

Density for this element and everything below it (inherited; a descendant's own value wins): -2 extra small .. 0 normal .. 2 extra large. Widgets scale with it.

### `font_family`

```rust
fn font_family(self, name: &str) -> Self
```

Font family for the text in this element and below: a loaded font (`gui::font::load`) or an installed one ("Consolas"). Inherited like `text_color`.

### `font_weight`

```rust
fn font_weight(self, w: u16) -> Self
```

100..=900 (400 normal, 700 bold). Picks the matching weight of the family, or the nearest one it has.

### `font_light`

```rust
fn font_light(self) -> Self
```

Font weight 300.

### `font_normal`

```rust
fn font_normal(self) -> Self
```

Font weight 400.

### `font_medium`

```rust
fn font_medium(self) -> Self
```

Font weight 500.

### `font_semibold`

```rust
fn font_semibold(self) -> Self
```

Font weight 600.

### `font_bold`

```rust
fn font_bold(self) -> Self
```

Font weight 700.

### `italic`

```rust
fn italic(self) -> Self
```

Italic text.

### `not_italic`

```rust
fn not_italic(self) -> Self
```

Upright text.

## State variants

### `hover`

```rust
fn hover(self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self
```

`.hover(|s| s.bg(rgb(0x475569)))`

### `group_active`

```rust
fn group_active(self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self
```

While this element, or an ancestor, is the one being pressed (or dragged): a slider's knob turns to glass while the slider is held: `.group_active(|s| s.scale(1.1))`.

### `group_hover`

```rust
fn group_hover(self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self
```

While the pointer is over this element or any ancestor (a hovered card shows its buttons): `.group_hover(|s| s.opacity(1.0))`. Pointer only, keyboard focus never triggers it. Pair with a base `.opacity(0.0)` and `.transition(..)`.

### `active`

```rust
fn active(self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self
```

While pressed: `.active(|s| s.bg(rgb(0x1e293b)))`

### `focus`

```rust
fn focus(self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self
```

While keyboard-focused: `.focus(|s| s.border(2.0).border_color(..))`

### `focus_inside`

```rust
fn focus_inside(self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self
```

While the element is the keyboard-focused one or inside it (a text field's caret).

### `when_disabled`

```rust
fn when_disabled(self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self
```

While the element (or an ancestor) is disabled.

### `nowrap`

```rust
fn nowrap(self) -> Self
```

Keep text on a single line.

### `line_clamp`

```rust
fn line_clamp(self, lines: u32) -> Self
```

Show at most `lines` lines of text; when more was cut, the last line ends in "…". Needs a width to cut at (a definite width, or a parent that limits it). The text keeps wrapping at words; combine with `nowrap()` to break only at `\n`.

### `truncate`

```rust
fn truncate(self) -> Self
```

One line, ending in "…" when it does not fit (no wrapping). The text shrinks to the room its parent gives it, so put it in a row or column with a bounded width.

### `cursor`

```rust
fn cursor(self, c: gui_core::CursorIcon) -> Self
```

Mouse cursor shape while the pointer is over this element.

### `transition`

```rust
fn transition(self, ms: f32) -> Self
```

Tween paint properties over `ms` milliseconds whenever the resolved style changes.

### `layout_transition`

```rust
fn layout_transition(self, ms: f32) -> Self
```

Glide to a new position / size after layout changes (see `layout_transition_ms`).

### `glass`

```rust
fn glass(self) -> Self
```

The curve of `.transition(..)` and `.layout_transition(..)`: `Easing::spring(0.3)` for a springy settle, `Easing::Linear`, ... Make this box a glass panel (frosts and bends what is drawn behind it).

### `glass_with`

```rust
fn glass_with(self, g: Glass) -> Self
```

A glass panel with your own settings.

### `text_on_glass`

```rust
fn text_on_glass(self, on_dark: Color, on_light: Color) -> Self
```

Text color for everything inside this glass element that picks one up from its ancestors (text and icons without a color of their own), chosen by how bright the picture behind the glass is: `on_dark` over a dark backdrop, `on_light` over a light one. The glass must be named (`.name("dock")`) so the renderer measures it; unnamed glass counts as dark. The choice has a small hysteresis so text doesn't flicker around the middle. Built-in widgets (labels, buttons without a solid fill, icons, nav text) follow it too.  ```ignore div().glass().name("dock").text_on_glass(rgb(0xffffff), rgb(0x0f172a)).child(text("Dock")) ```

### `lens`

```rust
fn lens(self) -> Self
```

A clear, sharp piece of glass (a selection pill); put it inside a `.glass()` panel.

### `ease`

```rust
fn ease(self, e: Easing) -> Self
```

Set the curve of `.transition(..)` and `.layout_transition(..)` (default: ease-out).

### `scale`

```rust
fn scale(self, k: f32) -> Self
```

Scale the element about its center: `.active(|s| s.scale(0.96))` is a press effect (give it `.transition(..)` to ease it).

### `rotate`

```rust
fn rotate(self, deg: f32) -> Self
```

Rotate an icon (degrees, clockwise); animates with `.transition(ms)`.
