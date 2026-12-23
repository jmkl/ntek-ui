# Styling

Every element and every widget takes the `Styled` methods, so there is one way to style
anything:

```rust
div().p(4.0).rounded(2.0).bg(t::surface()).border(1.0).border_color(t::border())
```

## Decide as you build: `style` and `when`

```rust
// one closure, any number of properties, free to branch
div().style(|s| match self.status {
    1 => s.bg(t::accent()).text_color(t::text()).rounded(2.0),
    2 => s.bg(t::error()),
    _ => s,                                   // nothing for the other cases
})

// only when a condition holds; the closure gets the element, so children work too
div().when(self.selected, |d| d.bg(t::accent()).child(icon(CHECK)))
```

Methods are by value, so the closure returns the style it was given, changed. The result is laid
over the element's own style; later calls win, and `hover(..)` and friends work inside. `apply(&class)`
does the same with a prepared `StyleRefinement` you keep and reuse.

## States

```rust
div()
    .bg(t::surface())
    .hover(|s| s.bg(t::surface_hi()))
    .active(|s| s.bg(t::surface_deep()))
    .focus(|s| s.border(2.0).border_color(t::focus()))
    .transition(120.0)                      // ms: state changes ease instead of jumping
```

## Styling from the other side

* **State layers are paint-only.** The closure gets a `StateStyle`: `bg`, `gradient*`, `border`,
  `border_color`, `rounded*`, `shadow*`, `opacity`, `text_color`, `cursor`, `transition`, `ease`,
  `scale`, `rotate`, `density`. There is no `w`, `p`, `gap`, `text_size`, `truncate`,
  `line_clamp`... on it, so `.hover(|s| s.w(10.0))` does not compile. Layout is computed once
  from the base style and does not rerun when the pointer moves, so such a field could never take
  effect. For a size or clamp that depends on hover, keep the state in your model
  (`on_mouse_enter` / `on_mouse_leave`) and build a different element with `.when(cond, |e| ..)`.
  This applies to `hover`, `active`, `focus`, `focus_inside`, `group_hover`, `group_active`,
  `when_disabled` and the `*_of` forms.
* `.group_hover(|s| ..)` applies while the pointer is over **this element or any ancestor**:
  a hovered card shows its buttons. Pair it with a base `.opacity(0.0)` and `.transition(..)`.
* `.hover_of("card", |s| ..)`, `.active_of(..)` and `.focus_of(..)` are set on a *child* and
  style the element named `"card"` (a parent, a sibling, a distant panel) while the child is
  hovered, pressed or focused. `.style_of(target, Trigger::.., f)` is the general form.
  Visual properties only (colors, border, opacity, shadow); layout does not change.

```rust
div().name("card").transition(140.0)
    .child(icon_button(icon, Msg::Edit)
        .hover_of("card", |s| s.bg(t::accent().with_alpha(0.2))))
```

### Showing something on hover, hiding it when the pointer leaves the parent

Three tools, from simplest:

1. `.group_hover(..)` on the revealed child: visible while the pointer is anywhere in the
   parent (the parent is the group). Base `.opacity(0.0)`, group style `.opacity(1.0)`.
2. `.hover_of("target", ..)` on a **sibling**: the sibling's hover styles another named
   element. Put it on the parent too and the target stays visible while the pointer is
   anywhere inside the parent:

   ```rust
   div().name("row").child(
       div().child(text("Hover me").hover_of("tools", |s| s.opacity(1.0)))   // sibling
            .child(div().name("tools").opacity(0.0).transition(120.0))      // revealed
   )
   .hover_of("tools", |s| s.opacity(1.0))   // stays while inside the parent
   ```
3. Events, when the app needs to know: `on_mouse_enter(msg)` on the sibling sets a flag and
   `on_mouse_leave(msg)` on the **parent** clears it (see below), so the revealed element can
   even be built conditionally.

## Mouse events on every element

Any `div()` or widget takes: `on_mouse_enter(msg)` / `on_mouse_enter_with(f)`,
`on_mouse_leave(msg)` / `on_mouse_leave_with(f)` and `on_mouse_move(|e| Some(msg))`
(`e.local` relative to the element). Enter and leave behave like DOM `mouseenter` /
`mouseleave`: they fire once for an element and its whole subtree, not when moving between its
children, leave comes innermost first, enter outermost first, and leaving the window sends
leave. `on_mouse_move` goes to the deepest hovered element that answers `Some`. The existing
`on_click`, `on_pointer_down/drag/up/cancel` and `on_wheel` complete the set. Disabled
elements get none.

## Scale, press effects, group_active

`.scale(k)` scales an element about its center (layout and hit-testing keep the unscaled box); `.scale_origin(x, y)` moves the point that stays put, as fractions of the box (`(1.0, 1.0)` = bottom-right corner, so a panel pinned to a corner shrinks into it and stays pinned: `.scale(0.6).scale_origin(1.0, 1.0)`); with `.transition(ms)` it eases, so `.active(|s| s.scale(0.96)).transition(120.0)` is a press effect. `.group_active(f)` applies while the element **or an ancestor** is the one being pressed (a slider is held, its knob styles itself): the press counterpart of `group_hover`.

## Scroll edge

`.scroll_edge(color, size)` on a scroll container fades the edges that content is scrolled under into `color` over `size` px (the top edge once you scrolled down, the bottom edge while more is below, the same for horizontal), instead of a hard cut. Use the color of the bar or background the content slides under.

## Tooltips

`.tooltip("Save the file")` works on every `div` and every widget:
`button("Save", Msg::Save).tooltip("Ctrl+S")`. A small bubble (in the toast theme's colors, so it follows the theme) appears next to the pointer after it has rested on the element for 0.5 s, moves on to the next element's tooltip without a second delay, and disappears when the pointer leaves, a button is pressed or the window loses the pointer. The innermost hovered element with a tooltip wins. (`widgets::tooltip(..)` is the separate, always-visible bubble of the reference set, see [Stepper, tab bar, toolbar...](../widgets/liquid.md).)

## Visibility

`.visibility(Visibility::Visible | Invisible | Hidden)` on any `div` or widget (`button`, `text_field`, ...), `Visible` by default.

* `Invisible`: not drawn, no pointer or keyboard events, no focus, **but it keeps its space** in the layout.
* `Hidden`: the same, and it takes **no space** at all (like CSS `display: none`); the siblings close up.

Both apply to the whole subtree, and work in `.hover(..)` / state refinements too. Unlike `opacity(0.0)` the element is also unreachable by the pointer and Tab.

```rust
button("Delete").visibility(if self.can_delete { Visibility::Visible } else { Visibility::Hidden })
```

## Classes

`theme::define_class("chip", || StyleRefinement::default()..)` registers a reusable style that
is re-evaluated against the active theme every time it is used:
`element.apply(&theme::class("chip"))`.

## Colors

Use theme accessors (`t::accent()`, `t::text()`, `t::muted()`, ...) rather than literals so
that switching themes recolors everything.

## Debugging layout

Run with `GUI_DEBUG_BOXES=1` (or call `gui::window().set_debug_boxes(true)` / `.toggle_debug_boxes()` at run time, e.g. from a hotkey) and hover an element: it is outlined and tagged with its size (`W x H`, logical px). Only the deepest element under the pointer is drawn, including plain text and divs with no handlers.
