# Sortable list: drag to reorder

`sortable` is a container whose items the user reorders by dragging. Fill it with anything:
each item is any element (a `div()` with your own contents). The app owns the order, like all
state; the widget only reports a move.

```rust,ignore
// state
sort: SortState,
layers: Vec<Layer>,

// update
Msg::Sort(m) => {
    if let Some(Move { from, to }) = self.sort.apply(&m) {
        let item = self.layers.remove(from);
        self.layers.insert(to, item);          // `to` is the index it has afterwards
    }
}

// view
sortable(&self.sort, Msg::Sort)
    .gap(1.0)
    .items(self.layers.iter().map(|l| layer_row(l)))
```

- Each item has a **grip** (⠿) on the left that starts the drag, so buttons and toggles inside an
  item keep working. `.whole_item()` drags from anywhere on the item instead.
- **Your own handle.** Three ways, from least to most control:
  `.grip(|i| icon_element)` replaces the ⠿ glyph with your own element (an SVG icon, a styled
  `div`); `.whole_item()` removes the grip and drags from anywhere on the item; and
  `.item_with(|h| ...)` lets an item mark any element of itself as the handle, with
  `h.attach(element)`. An item added that way has no grip and no other drag area:

  ```rust,ignore
  sortable(&self.sort, Msg::Sort).item_with(|h| {
      div().flex_row().gap(2.0)
          .child(h.attach(div().w(6.0).h(6.0).rounded(1.0).bg(rgb(0x64748b))))   // the handle
          .child(text(&layer.name))
  })
  ```
- `.horizontal()` lays the items out left to right (a tab strip, a filmstrip).
- `.gap(n)` is the space between items, in scale units.
- **While dragging, the list animates.** The items glide (140 ms) to open a hole where the item
  would land, so passing the pointer over the next or previous item nudges it out of the way, and
  a ghost of the dragged item follows the pointer inside the list. `.ghost(|i| row(&items[i]))`
  makes the ghost the same row the list shows (the default is a plain translucent block).
- On release the list does not animate: the items are already where the hole put them, so the
  reordered list simply replaces it without a jump.
- The dragged item's own element stays in the tree, folded to zero size, so the pointer capture on
  its grip survives. The drop position is worked out against the slots as they were when the
  drag began, so the gliding items never change the answer under the pointer (no flicker).
- Moving less than 4 px is a click and reorders nothing. Dropping where the item already is
  gives no `Move`.
- `sort.dragging()` and `sort.gap()` tell you the state, e.g. to dim other things.
- A `Move` comes only on release; call `SortState::apply` for every `SortMsg`.

The pure helpers `drop_gap` and `gap_to_move` are public for lists you draw yourself.

Limits: the ghost moves along the list's axis only, there is no dragging between two lists, and
no auto-scroll when the list is inside a scroll area. See the Outliner in
`examples/dock`.
