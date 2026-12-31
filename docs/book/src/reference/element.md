# Element methods

Everything you can call on an element (`div()`, `text(..)`, a widget being built) besides styling: events, focus, overlays, animation, identity. Generated from the source by `tools/gen_book_reference.py`.

## General

### `image_fit`

```rust
fn image_fit(self, fit: ImageFit) -> Self
```

How an `image` fills its box (default: stretch).

### `keep_aspect`

```rust
fn keep_aspect(self) -> Self
```

Size the image by its own proportions: the height follows the width (a fixed `w(..)`, `w_frac(..)` or a stretch) so it never needs a hand-computed height: `image(img).w(frac(0.8)).keep_aspect()`.

### `tint`

```rust
fn tint(self, c: Color) -> Self
```

Tint of an `icon` or an `image`. An icon defaults to the text color it inherits; an image is multiplied by `c` (use alpha to fade it, a color to recolor a white icon image).

### `icon_rotate`

```rust
fn icon_rotate(self, deg: f32) -> Self
```

Rotate an `icon` by `deg` degrees clockwise around its center (a static angle; use `animate(Animation::spin(..))` to keep it turning, or the style `.rotate(deg)` with `.transition(ms)` to turn it smoothly between two angles).

### `animate`

```rust
fn animate(self, a: Animation) -> Self
```

Play a keyframe animation on this element (see `Animation`). It starts when the element first appears and restarts when the animation value changes.

### `animate_manual`

```rust
fn animate_manual(self, name: impl Into<String>, a: Animation) -> Self
```

Like `animate`, but it does not start by itself: it waits for `gui_ui::animation(name).start()` (or `.restart()`), and `stop()` / `pause()` / `resume()` control it from then on. Needs a `name`.

### `anim_name`

```rust
fn anim_name(self, name: impl Into<String>) -> Self
```

Name an `animate`d element so `gui_ui::animation(name)` can stop, pause and restart it.

### `children_transition`

```rust
fn children_transition(self, ms: f32) -> Self
```

Every direct child glides to its new place when the layout changes (a sibling was added, removed or resized, the window changed): `layout_transition(ms)` for all of them at once. Children keep their own `layout_transition` if they set one; the curve is this element's `.ease(..)`. Give children `.id(..)` in dynamic lists so they keep their identity.

### `enter`

```rust
fn enter(self, a: Animation) -> Self
```

Play `a` when this element first appears (a view change that adds it): an alias of `animate`, named for what it is for. `Animation::fade_in(150.0)`, `slide_in(0.0, 12.0, 200.0)`.

### `enter_once`

```rust
fn enter_once(self, a: Animation) -> Self
```

Like `enter`, but plays only the first time this element (by its `.id(..)`) appears in the window: a cell of a virtual list or grid that scrolls out and back in does not replay it. Give such cells an `.id(..)` from the item they show, so a different item at the same position plays it again.

### `exit`

```rust
fn exit(self, a: Animation) -> Self
```

Play `a` after this element disappears from the view (a conditional child that is no longer returned): its last frame stays on screen, drawn above the rest, while `a` runs (`Animation::fade_out(150.0)`, `slide_out(0.0, 12.0, 200.0)`), then goes. It is a picture only: not clickable, and the space is already given back to its siblings. The element needs a stable identity for this (`.id(..)` in lists).

### `exit_space`

```rust
fn exit_space(self, s: gui_style::ExitSpace) -> Self
```

What the removed element's place does while its `exit` plays. By default siblings close the gap at once; `ExitSpace::Hold` keeps the space until the exit ends, and `ExitSpace::Collapse` shrinks it away along the parent's direction so the neighbours slide together (list items).

### `row_heights`

```rust
fn row_heights(self, height_of: impl Fn(usize) -> f32 + 'static) -> Self
```

Give the rows of a `virtual_list` **different heights**: `height_of(i)` (logical px) says how tall row `i` is, and is asked for every row whenever the view is rebuilt, so keep it cheap (a lookup in a `Vec`, a line count times a line height; fine up to a few hundred thousand rows). The total height, the scrollbar and keyboard paging follow the real heights. Rows are found by binary search, so scrolling costs what a fixed-height list does. The `item_h` given to `virtual_list` is then only a fallback. A grid has one cell size.  ```ignore virtual_list(self.msgs.len(), 28.0, |i| row(i)).row_heights({ let h = self.heights.clone(); move |i| h[i] }) ```

### `cell_gap`

```rust
fn cell_gap(self, x: f32, y: f32) -> Self
```

`virtual_list` / `virtual_grid`: space between the cells, logical px.

### `active_cell`

```rust
fn active_cell(self, index: Option<usize>) -> Self
```

Virtual list / grid: the cell the keyboard cursor is on. The app owns it: arrow keys (when the list has focus or `Action::nav` targets it) ask for a new one through `on_cell_active`. Changing it scrolls the cell into view.

### `on_cell_active`

```rust
fn on_cell_active(self, f: impl Fn(usize) -> M + 'static) -> Self
```

Virtual list / grid: the keyboard wants the cursor on cell `i` (arrows, PageUp/Down, Home/End). Store it and pass it back with `active_cell`. Give the list `.focusable()` so clicking it focuses it.

### `on_cell_activate`

```rust
fn on_cell_activate(self, f: impl Fn(usize) -> M + 'static) -> Self
```

Virtual list / grid: Enter (or `Action::press` on the list) with the cursor on cell `i`.

### `cell_stretch`

```rust
fn cell_stretch(self, on: bool) -> Self
```

`virtual_grid`: widen the cells so every row fills the width.

### `overscan`

```rust
fn overscan(self, rows: usize) -> Self
```

`virtual_list` / `virtual_grid`: rows built above and below the visible ones (default 2). More makes fast scrolling safer and rebuilds rarer, at a cost per rebuild.

### `child`

```rust
fn child(self, c: impl Into<Element<M>>) -> Self
```

Add a child. Anything that converts into an `Element` works (widgets included).

### `children`

```rust
fn children<C: Into<Element<M>>>(self, cs: impl IntoIterator<Item = C>) -> Self
```

Add several children.

### `provide`

```rust
fn provide<T: 'static>(self, value: T) -> Self
```

Hand `value` to every widget below this element: they read it with `cx.get::<T>()`. The nearest provider of a type wins.

### `with_component`

```rust
fn with_component(self, f: impl FnOnce(&WidgetCx) -> Element<M> + 'static) -> Self
```

Turn this element into a component: `f` makes the real element when the tree is built, with the inherited values in hand, and what is set on `self` (style, name, handlers, children, ...) is laid over it, so the caller's choices win.

### `window_role`

```rust
fn window_role(self, role: WindowRole) -> Self
```

What this element means to the window frame (frameless windows only): a `Drag` region moves the window, the others are the caption buttons. Elements with their own handlers inside a drag region (a search box in the titlebar) stay normal clickable client area.

### `window_drag`

```rust
fn window_drag(self) -> Self
```

Shorthand for `window_role(WindowRole::Drag)`.

### `native_view`

```rust
fn native_view(self, content: NativeContent) -> Self
```

Make this element the placeholder of a native view (an embedded web page): the box is laid out like any other, and the platform puts the view over it. See `NativeView` for the limits of native views.

### `native_content`

```rust
fn native_content(&self) -> Option<&NativeContent>
```

The native view this element stands for, if it is one (see `native_view`).

### `overlay`

```rust
fn overlay(self, o: Overlay<M>) -> Self
```

Attach an overlay (see `Overlay`). Anchored placements use this element's box.

### `overlay_if`

```rust
fn overlay_if(self, open: bool, f: impl FnOnce() -> Overlay<M>) -> Self
```

`overlay` when `open`; handy for `popup.overlay_if(state.open, || ...)`.

### `id`

```rust
fn id(self, id: impl Hash) -> Self
```

Explicit identity, e.g. `.id(("todo", item.id))`. Keep unique among siblings.

### `autofocus`

```rust
fn autofocus(self, on: bool) -> Self
```

Make this element a Tab stop / click-to-focus target. Elements with a click, key or char handler are focusable already. Take keyboard focus when this element appears in the view: the first frame, when a conditional child is added, or when it becomes `true` after being `false`. While it stays `true` and on screen, focus is left alone. The element must be focusable (inputs and anything clickable are).

### `click_through`

```rust
fn click_through(self, on: bool) -> Self
```

Make the element (and everything inside it) invisible to the pointer: hover, clicks, drags, the wheel and tooltips go to whatever is underneath, as if it were not there. For decoration laid over content (a glow, a gradient fade, a badge, a drag shield).  Unlike `.disabled(true)` it changes no style and does not stop Tab focus; unlike `.visibility(..)` it is still drawn. A native web view inside is a separate window and is not affected.

### `plug`

```rust
fn plug(self, plugin: impl Plugin<M>) -> Self
```

Attach a [`Plugin`]: a self-contained view (the node editor, a plot, a map) that paints the element and handles its input with state of its own, and reports to the app through callbacks.

### `paint_with`

```rust
fn paint_with(self, f: impl Fn(Rect, &mut Vec<DrawCmd>) -> bool + 'static) -> Self
```

Paint the element's content yourself. `f` gets the box in window space (logical px) and appends [`DrawCmd`]s; what it draws is clipped to the box and goes above the element's own background and below its children. Return `true` to be called again next frame (an animation in progress), `false` once at rest.  This is the hook for self-contained views such as the node canvas: the painter and the pointer/key handlers share state outside the app model, and a handler that changed it calls `gui_core::request_repaint()` so the retained tree is painted again without `update` or `view` running.

### `name`

```rust
fn name(self, name: impl Into<String>) -> Self
```

Give the element a name that keyboard shortcuts can address: `Action::focus("search")`, `Action::press("save")`, `Action::nav("grid", Nav::Down)` (see `App::keys`), and `set_focus(name)`, which moves keyboard focus here from `update`. Names should be unique in the view.

### `style_of`

```rust
fn style_of( self, target: impl Into<String>, on: Trigger, f: impl FnOnce(StateStyle) -> StateStyle, ) -> Self
```

Style another element by its `name`, driven by this element's state: while `on` holds here, `f`'s style is laid over the element called `target` (anywhere in the view, a parent, a sibling, a distant panel). Visual properties only (colors, border, opacity, shadow, ...): layout does not change. `.transition(..)` on the target eases it.  ```ignore div().name("card").transition(140.0) .child(icon_button(..).hover_of("card", |s| s.bg(t::accent().with_alpha(0.2)))) ```

### `hover_of`

```rust
fn hover_of( self, target: impl Into<String>, f: impl FnOnce(StateStyle) -> StateStyle, ) -> Self
```

`style_of(target, Trigger::Hover, f)`: while the pointer is over this element.

### `active_of`

```rust
fn active_of( self, target: impl Into<String>, f: impl FnOnce(StateStyle) -> StateStyle, ) -> Self
```

`style_of(target, Trigger::Active, f)`: while this element is pressed.

### `focus_of`

```rust
fn focus_of( self, target: impl Into<String>, f: impl FnOnce(StateStyle) -> StateStyle, ) -> Self
```

`style_of(target, Trigger::Focus, f)`: while this element has keyboard focus.

### `hotkey`

```rust
fn hotkey(self, spec: &str) -> Self
```

Pressing this key combination (`"ctrl+s"`, `"f2"`, `"/"`) activates the element as if it was clicked (a focusable element without a click handler takes focus instead), wherever the keyboard focus is. Plain keys without ctrl/alt are ignored while a text field has focus. Can be given several times.  A `spec` that isn't a valid key combination is skipped, with one warning on stderr, instead of panicking.

### `scrollbar_track_click`

```rust
fn scrollbar_track_click(self, on: bool) -> Self
```

A press on this scroll container's scrollbar track beside the thumb pages toward the pointer (like native scrollbars). Off by default: the thin strip at the edge then stays clickable for the content under it (list rows, for instance).

### `scroll_edge`

```rust
fn scroll_edge(self, color: gui_core::Color, size: f32) -> Self
```

The scroll edge effect for a scroll container: where content has scrolled under an edge, that edge fades into `color` (use the container's or the bar's background) over `size` logical px, so content slides softly under bars and headers instead of being cut off. The fade grows in with the first `size` px of scrolling and is absent when the content is at rest at that edge.

### `tooltip`

```rust
fn tooltip(self, text: impl Into<String>) -> Self
```

A tooltip: a small label next to the pointer after it has rested on this element for about half a second; it goes when the pointer leaves, presses or the window loses it. Works on every element and widget (`button(..).tooltip("Save")`); the innermost hovered element with a tooltip wins. Disabled elements show theirs too.

### `effect`

```rust
fn effect(self, effect: impl Into<gui_core::fx::Effect>) -> Self
```

Run a shader effect (`gui::fx`) over everything drawn inside this element's box, its own content included, but not what is painted after it (later siblings, overlays). With a `duration_ms` it plays once, from when the element first appears. `.effect("ripple")` or `.effect(Effect::new("ripple").param(0, 0.8))`. A name that is not registered, or a shader that failed to compile, draws nothing extra.  An element has **one** effect: calling `effect`, `effect_on_click` or `effect_on_change` again replaces the earlier one (and its trigger). To run two, put the second on a wrapper or on a child that fills the box.

### `effect_on_click`

```rust
fn effect_on_click(self, effect: impl Into<gui_core::fx::Effect>) -> Self
```

Play a shader effect (`gui::fx`) over this element's box each time it is clicked (mouse released over it), for the effect's `duration_ms` (300 ms when it has none). Skipped under Reduce Motion.

### `effect_on_change`

```rust
fn effect_on_change( self, value: impl std::hash::Hash, effect: impl Into<gui_core::fx::Effect>, ) -> Self
```

Play a shader effect (`gui::fx`) over this element's box **each time `value` changes** between two views: `.effect_on_change(self.tab, Effect::new("slot").duration_ms(900.0))`. Nothing plays when the element first appears (an initial tab does not spin), and the element keeps its identity, so scroll position, focus and hover inside it survive. The effect plays for its `duration_ms` (300 ms when it has none) and is skipped under Reduce Motion. `value` is anything `Hash`: an index, an enum, a string, a tuple.

### `focusable`

```rust
fn focusable(self) -> Self
```

Lets the element take keyboard focus (by click or Tab) even without key handlers.

### `disabled`

```rust
fn disabled(self, disabled: bool) -> Self
```

A disabled element (and its descendants) gets no events and is skipped by Tab; it takes the `.when_disabled(..)` style layer.

### `on_mouse_enter`

```rust
fn on_mouse_enter(self, msg: M) -> Self where M: Clone + 'static,
```

The pointer entered this element or one of its descendants (like DOM `mouseenter`: it does not fire again when moving between children). Every element can have it, `div`s and widgets alike.

### `on_mouse_enter_with`

```rust
fn on_mouse_enter_with(self, f: impl Fn() -> M + 'static) -> Self
```

`on_mouse_enter` computing the message.

### `on_mouse_leave`

```rust
fn on_mouse_leave(self, msg: M) -> Self where M: Clone + 'static,
```

The pointer left this element and all its descendants (like DOM `mouseleave`). Also fires when the pointer leaves the window.

### `on_mouse_leave_with`

```rust
fn on_mouse_leave_with(self, f: impl Fn() -> M + 'static) -> Self
```

`on_mouse_leave` computing the message.

### `on_hover`

```rust
fn on_hover<F>(self, f: F) -> Self where F: Fn(bool) -> M + 'static,
```

Hover state in one handler: `f(true)` when the pointer enters this element (or a descendant), `f(false)` when it leaves, replacing a pair of `on_mouse_enter` / `on_mouse_leave`: `.on_hover(move |on| Msg::Hover(i, on))`. It sets both of those handlers.

### `on_mouse_move`

```rust
fn on_mouse_move(self, f: impl Fn(&PointerEvent) -> Option<M> + 'static) -> Self
```

The pointer moved while over this element or a descendant (no button needed; use `on_pointer_drag` for a press-drag). `e.local` is relative to this element. Fires for the deepest hovered element that has the handler and returns `Some`; `None` lets it bubble to the next one up.

### `on_click`

```rust
fn on_click(self, msg: M) -> Self where M: Clone + 'static,
```

Shortcut: emit a clone of `msg` when clicked (mouse down + up inside the element, or Enter/Space while focused).

### `on_click_with`

```rust
fn on_click_with<R: Into<Option<M>>>(self, f: impl Fn() -> R + 'static) -> Self
```

Emit whatever `f` returns when clicked. `f` may return the message itself (no `Clone` needed) or an `Option` of it, where `None` sends nothing: run a side effect, or decide at click time. The modifier keys held at the click are `gui::modifiers()`: `.on_click_with(|| if gui::modifiers().ctrl { Msg::OpenInNewTab } else { Msg::Open })`.

### `on_key_down`

```rust
fn on_key_down(self, f: impl Fn(&KeyEvent) -> Option<M> + 'static) -> Self
```

Key press on this element when focused (or bubbling from a focused descendant). With nothing focused, keys go to the root element. Return `None` to pass it on.

### `on_char`

```rust
fn on_char(self, f: impl Fn(char) -> Option<M> + 'static) -> Self
```

Typed text, same routing as `on_key_down`.

### `on_pointer_down`

```rust
fn on_pointer_down(self, f: impl Fn(&PointerEvent) -> Option<M> + 'static) -> Self
```

Left button pressed on this element. The element then *captures* the pointer: it receives every move (`on_pointer_drag`) and the release (`on_pointer_up`) even when the pointer leaves the element or the window, until release, Esc or window focus loss. The deepest element under the pointer that has any pointer handler captures.

### `on_pointer_drag`

```rust
fn on_pointer_drag(self, f: impl Fn(&PointerEvent) -> Option<M> + 'static) -> Self
```

Pointer moved while this element holds the capture.

### `on_pointer_up`

```rust
fn on_pointer_up(self, f: impl Fn(&PointerEvent) -> Option<M> + 'static) -> Self
```

Button released while this element holds the capture (anywhere on screen).

### `on_pointer_cancel`

```rust
fn on_pointer_cancel(self, f: impl Fn() -> Option<M> + 'static) -> Self
```

The capture was aborted (Esc, window lost focus) instead of released: undo any preview.

### `on_wheel`

```rust
fn on_wheel(self, f: impl Fn(f32, f32) -> Option<M> + 'static) -> Self
```

Wheel over this element (or bubbling from a descendant): `f(dx, dy)` in notches.

### `on_aux_pointer`

```rust
fn on_aux_pointer(self, f: impl Fn(&AuxEvent) -> Option<M> + 'static) -> Self
```

Middle and right mouse button on this element: `f` gets a [`AuxEvent`] for the press, every move while it is held (the element has captured the pointer) and the release. The left button keeps using the `on_pointer_*` handlers. Pressing also focuses the element.

### `own_keys`

```rust
fn own_keys(self) -> Self
```

Give this element its own keyboard realm: while it (or a descendant) has focus, every key and character goes to its `on_key_down` / `on_char` handlers and to nothing else. The app's hotkeys and keymap, Tab focus movement and the default arrow/Enter actions do not run. For self-contained views (a node editor, a canvas) with hotkeys of their own.

### `on_wheel_capture`

```rust
fn on_wheel_capture(self, f: impl Fn(f32, f32) -> bool + 'static) -> Self
```

Wheel that is consumed without producing a message: `f(dx, dy)` returns `true` when it used the wheel (it stops bubbling and scrolling ancestors). For self-contained views that keep their own state and call `gui_core::request_repaint()` themselves.
