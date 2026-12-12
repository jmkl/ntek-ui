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
- Rows have a fixed height; overlays inside rows are not supported.
- Keep the cursor in your model: the list reports `on_cell_active(i)` and you pass it back with `active_cell(i)`.
