# Responsive layout and long lists

## The window size

`view` gets a `ViewCx` with the window `width`, `height` (logical px) and `maximized`. The view is rebuilt
whenever the size changes, so you can branch on it:

```rust
fn view(&self, cx: &ViewCx) -> Element<Msg> {
    if cx.at_least(Breakpoint::Md) {
        row_layout(self)
    } else {
        stacked_layout(self)
    }
}
```

`cx.breakpoint()` returns Tailwind's widths: `Xs` (< 640), `Sm` 640, `Md` 768, `Lg` 1024, `Xl` 1280;
`cx.at_least(b)` compares against one. For layouts that adapt without branching, use `flex_wrap` with
`grow` and `basis` (an auto-fitting grid) and fractions (`w_frac(0.5)`).

## Virtual lists

`virtual_list(count, item_h, |i| row(i))` builds only the rows on screen, so a million rows cost what a
screenful costs. `virtual_grid(count, item_w, item_h, build)` lays cells out in as many columns as fit.

```rust
virtual_list(self.items.len(), 28.0, {
    let items = self.items.clone();            // cheap: Rc inside
    move |i| text(items[i].clone()).px(3.0)
})
.h(60.0)
.focusable()
.active_cell(self.cursor)
.on_cell_active(Msg::Cursor)                   // arrows, PageUp/PageDown, Home/End
.on_cell_activate(Msg::Open)                   // Enter
```

- `build` runs outside `view`: cache what is expensive (decoded images) in your state.
- `cell_gap(x, y)`, `cell_stretch(true)` (grid rows fill the width) and `overscan(rows)` tune the layout.
- Rows have one height by default; for rows of different heights use
  `virtual_list(count, item_h, build).row_heights(|i| height_px(i))` (see below).
- Keep the cursor in your model: the list reports `on_cell_active(i)` and you pass it back with `active_cell(i)`.

### Rows of different heights

```rust
virtual_list(self.msgs.len(), 28.0, move |i| message_row(i)).row_heights({
    let h = self.heights.clone();              // Rc<Vec<f32>>, measured or estimated by you
    move |i| h[i]
})
```

`height_of(i)` is asked for every row on each rebuild of the view, so keep it a lookup. The total
height, the scrollbar, PageUp/PageDown and `reveal` of the cursor row all follow the real heights;
rows are found by binary search, so scrolling costs the same as with a fixed height. Lists only: a
grid has one cell size. Values below 1 px count as 1; a NaN falls back to the default height.

### Keyboard

- Arrows, PageUp/PageDown, Home/End move the cursor and Enter activates it (as above).
- **The cursor follows the focus**: when a focusable cell (a button or input inside a row) gets the
  focus by Tab or a click, `on_cell_active(i)` reports its row, so the highlight and the arrow keys
  carry on from there.
- A focused cell keeps the focus across rebuilds while it is built; scrolled far away it is dropped
  and the focus is lost.

### Overlays inside cells

A cell can open `Overlay`s (menus, popovers, tooltips, dialogs) like any element. They live while
the cell is built: scroll the cell out of the built range and its overlay disappears; scroll it back
and (if your state still says it is open) it reappears. Keep "which row's menu is open" in your model.

### Scroll direction for enter animations

Inside the cell builder, `scroll_direction()` is `1.0` when the list last scrolled down, `-1.0` when up
(`0.0` before it ever scrolled), and `scroll_delta()` is how many px it moved since the previous frame.
So new rows can slide in from the side they come from:

```rust
virtual_list(n, 28.0, |i| {
    let from = 12.0 * gui::scroll_direction();   // rows enter from below when scrolling down
    row(i).enter(Animation::slide_in(0.0, from, 180.0))
})
```

The direction is kept after the list stops, so a cell built later (a keyboard jump, a rebuild) still gets
the last direction. `scroll_delta()` is 0 when the cells are built for another reason than scrolling.
