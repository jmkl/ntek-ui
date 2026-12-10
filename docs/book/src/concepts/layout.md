# Layout and units

Layout is flexbox (taffy). `div()` is a **row** by default; `.flex_col()` makes a column.

## Two unit systems

| methods | unit |
|---|---|
| `w`, `h`, `min_w`, `min_h`, `max_w`, `p`, `px`, `py`, `gap`, `left`, `top`, `rounded`, ... | **scale units**, 1 unit = 4 logical px |
| `w_px`, `h_px` | raw logical px |

So `.p(4.0)` is 16 px of padding and `.h_px(30.0)` is exactly 30 px. Everything is in logical
pixels; the renderer applies the monitor's scale.

## Common patterns

```rust
div().size_full().flex_col()                 // fill the parent, stack children
    .child(header)
    .child(div().flex_1().min_h(0.0).overflow_y_scroll().child(body))   // body scrolls
```

`flex_1()` makes a child take the remaining space of its parent; `h_full()` sets 100 % of the
parent's height. On a child that also shares a column, prefer `flex_1()` plus `min_h(0.0)`:
`h_full()` plus siblings overflows the parent.

## Where is that element?

`rect_of("name")` returns the window-space rectangle (logical px) of the element called
`name` (`.name("name")`) from the last laid-out frame. `Rect` has `left()`, `top()`, `right()`,
`bottom()`, `center()`, `relative_to(&parent)`, `inflate(d)` and `intersects(&other)`:

```rust
let (Some(card), Some(page)) = (rect_of("card"), rect_of("page")) else { return };
let inside = card.relative_to(&page);   // where the card sits within the page
```

## Scrolling

`.overflow_y_scroll()` (and the `x` / both forms) makes a container scroll:

* mouse wheel and touch pad, eased (about 50 ms); a container at its end passes the wheel on to
  the one above, unless it was told to keep it (`contain_wheel`),
* PageUp / PageDown / Home / End when it has focus,
* a **scrollbar thumb** at the edge: thin by default, 8 px wide while the pointer is on it or
  drags it. Press on the thumb and drag; the content follows the pointer exactly (no easing).
  Only the thumb takes the press: the rest of the edge still clicks the content under it.

Virtual lists and grids (`virtual_list`, `virtual_grid`) use the same scrollbar, so dragging
through thousands of rows only builds the rows on screen.

## Absolute placement and overlays

`.absolute().top(2.0).right(2.0)` positions a child against its parent. Pop-ups (`select`
lists, menus, dialogs, toasts) are overlays: `.overlay(Overlay::new(el, Placement::BelowEnd))`
or `.overlay_if(open, || ..)`; they are placed against the element that owns them and flip near
window edges.
