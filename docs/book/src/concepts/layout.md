# Layout and units

Layout is flexbox (taffy). `div()` is a **row** by default; `.flex_col()` makes a column.

## Two unit systems

| methods | unit |
|---|---|
| `w`, `h`, `min_w`, `min_h`, `max_w`, `p`, `px`, `py`, `gap`, `left`, `top`, `rounded`, ... | **scale units**, 1 unit = 4 logical px |
| `w_px`, `h_px` | raw logical px |

So `.p(4.0)` is 16 px of padding and `.h(px(30.0))` is exactly 30 px. Everything is in logical
pixels; the renderer applies the monitor's scale.

## Common patterns

```rust
div().size(full()).flex_col()                 // fill the parent, stack children
    .child(header)
    .child(div().flex_1().overflow_y_scroll().child(body))   // body scrolls
```

`flex_1()` makes a child take the remaining space of its parent **and lets it shrink below its
content** (it sets `min_w` / `min_h` to 0, which CSS does not). `h_full()` sets 100 % of the parent's
height; with siblings it overflows the parent, so prefer `flex_1()` there.

**A list that runs off the window?** Every ancestor between the scroll box and the window must have a
bounded height: `size_full()` / `h_full()` or `flex_1()`. One plain `flex_col()` wrapper in the chain
takes its content's height and breaks it. Elements that are not `flex_1()` keep CSS's rule (they do
not shrink below their content), because shrinking everything by default would squash buttons and
text rows instead of letting them overflow.

### A list that must not squeeze an image

An element's size is decided in this order: its basis (`flex_1()` = 0, otherwise its own size), then
free space is shared out by `flex_grow`, and only elements that may shrink (`flex_1()`, `shrink()`)
give space back. A big list with `flex_grow(1.0)` keeps its full content height as its basis, so a
`flex_1()` sibling is left with nothing. Give the list `flex_1()` and the thing that must keep its
place a size of its own:

```rust
div().flex_col().size(full())
    .child(header)
    .child(div().flex_1().overflow_y_scroll().child(list))      // takes what is left
    .child(
        gui::ui::image(img)
            .w(frac(0.8))
            .keep_aspect()          // height follows the width, from the image's own proportions
            .shrink(false)            // never squeezed by the list
            .image_fit(ImageFit::Contain),
    )
```

`aspect_ratio(16.0 / 9.0)` does the same for any element (`w_auto()` / `h_auto()` free the side that
should follow); `no_shrink()` protects an element from a sibling's `flex_1()`.

## Long text: wrap, clamp, truncate

Text wraps at words to the width its parent gives it. To keep it short:

```rust
text(msg).truncate()          // one line, ends in "…" when it does not fit
text(msg).line_clamp(3)       // at most 3 lines, the last one ends in "…" when text was cut
label(msg).line_clamp(2)      // widgets take them too
text(msg).nowrap()            // no wrapping, no cut: overflows (clip it with overflow_hidden)
```

Both cut to the **width the layout gives the text**, so the parent must limit it: a column or row with a
definite width, `w_full()` / `flex_1()` inside a bounded parent. In a row next to an icon button,
`div().flex_1().child(text(msg).truncate())` leaves the button its room. `truncate()` cuts between
characters; `line_clamp` keeps words together and cuts the last kept line. Text that fits is untouched,
and the element is only as tall as the lines it keeps. Use `.tooltip(full_text)` to show the rest.

**Expanding a clamped text smoothly** (e.g. on hover): the text's own box and the box around it glide
to the new height with `layout_transition`. Give the text and the row each an `.id(..)` (inside a loop)
and `.layout_transition(ms)`, and switch `line_clamp` from your state:

```rust
let lbl = label(msg).id(("msg", i)).layout_transition(150.0)
    .line_clamp(if open { 6 } else { 1 });
div().id(i).layout_transition(150.0).on_mouse_enter(Open(i)).on_mouse_leave(Close(i)).child(lbl)
```

While it grows, the text is clipped to the box it has reached, so lines are revealed top to bottom.
Closing is not mirrored: the clamped text (with its "…") is laid out at once and the box shrinks to
it. Let the hover come from a parent whose size does not depend on the clamp, or the row can flicker
(hover, grow, pointer leaves, shrink). Needs Reduce Motion off.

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
