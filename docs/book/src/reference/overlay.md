# Overlay methods

What you can set on an `Overlay` (a popup, menu or dialog layer) before attaching it with `.overlay(..)` / `.overlay_if(..)`. Generated from the source by `tools/gen_book_reference.py`.

## General

### `new`

```rust
fn new(el: impl Into<Element<M>>, placement: Placement) -> Self
```

An overlay showing `el` at `placement`, non-modal and with no backdrop.

### `modal`

```rust
fn modal(self) -> Self
```

Blocks everything under it (clicks, wheel, Tab), dims the window and traps keyboard focus inside; focus returns to where it was when the overlay goes away.

### `backdrop`

```rust
fn backdrop(self, c: Color) -> Self
```

Color of the layer dimming the window behind the overlay (`modal` defaults it to 50% black).

### `on_dismiss`

```rust
fn on_dismiss(self, msg: M) -> Self where M: Clone + 'static,
```

Message for "close me": a press outside the overlay (not on its anchor) or Esc.

### `on_dismiss_with`

```rust
fn on_dismiss_with(self, f: impl Fn() -> M + 'static) -> Self
```

Like `on_dismiss`, for messages that are not `Clone`: `f` builds the message each time.

### `component`

```rust
fn component<M>(f: impl FnOnce(&WidgetCx) -> Element<M> + 'static) -> Element<M>
```

An element made when the tree is built, with the inherited values (`WidgetCx`) known: the way to write a widget as a plain function. What the caller sets on the returned element (`.w(..)`, `.name(..)`, handlers) is laid over what `f` makes.  ```ignore fn badge<M: 'static>(label: &'static str) -> Element<M> { component(move |cx| { let size = cx.text_size().unwrap_or(13.0); div().px(2.0).rounded_full().child(text(label).text_size(size)) }) } ```

### `virtual_list`

```rust
fn virtual_list<M>( count: usize, item_h: f32, build: impl Fn(usize) -> Element<M> + 'static, ) -> Element<M>
```

A scrolling list of `count` equally tall rows (`item_h` logical px) of which only the visible ones exist: `build(i)` is called for the rows on screen (and a couple beyond), as the scroll position changes, never for the other thousands. Size it like any element (`.h(..)` / `.flex_1()`); it scrolls vertically by itself (wheel, keys, touch pad).  Rows get a fixed height and the full width; don't set those yourself. `build` runs outside `view()`, so cache whatever is expensive to make (decoded images) in your app state and clone it in. Rows may hold overlays (menus, popovers, tooltips): see `virtual_list_heights`.

### `virtual_list_heights`

```rust
fn virtual_list_heights<M>( count: usize, height_of: impl Fn(usize) -> f32 + 'static, build: impl Fn(usize) -> Element<M> + 'static, ) -> Element<M>
```

A virtual list whose rows have **different heights**: `height_of(i)` (logical px) says how tall row `i` is, and is asked for every row whenever the view is rebuilt, so keep it cheap (a lookup in a `Vec`, a line count times a line height; fine up to a few hundred thousand rows). The total height, the scrollbar and keyboard paging all follow the real heights. Rows are found by binary search, so scrolling costs what a fixed-height list does. List only (a grid has one cell size).  ```ignore virtual_list_heights(self.msgs.len(), { let h = self.heights.clone(); move |i| h[i] }, |i| row(i)) ```

### `virtual_grid`

```rust
fn virtual_grid<M>( count: usize, item_w: f32, item_h: f32, build: impl Fn(usize) -> Element<M> + 'static, ) -> Element<M>
```

Like `virtual_list`, laid out as a grid of `item_w` x `item_h` cells (logical px) with as many columns as fit the width; the last row may be partly empty. `.cell_gap(x, y)` spaces the cells, `.cell_stretch(true)` widens them so rows fill the width.

### `div`

```rust
fn div<M>() -> Element<M>
```

An empty flex container; style it and add children with the builder methods.

### `text`

```rust
fn text<M>(s: impl Into<String>) -> Element<M>
```

A text element showing `s`; font, size and color cascade from its ancestors unless set.

### `image`

```rust
fn image<M>(img: Image) -> Element<M>
```

An image element: sized to the image unless the style says otherwise.

### `icon`

```rust
fn icon<M>(icon: Icon) -> Element<M>
```

An SVG icon element: sized to the icon's declared size unless the style says otherwise. It is drawn as a mask in the nearest explicit `.text_color(..)` of itself or an ancestor (so a button's hover color recolors its icon), or in `.icon_color(..)`.
