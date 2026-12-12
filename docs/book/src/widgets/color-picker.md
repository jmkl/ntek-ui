# Color picker

A simple picker for one or several colors: a saturation/brightness square, a hue strip, a row of predefined and recent colors, and one slot per color to assign.

```rust
// exactly three colors: `[Color; 3]` in, `Msg::Colors([Color; 3])` out
w::color_picker(&self.colors, Msg::Colors)
    .palette([rgb(0x5b2a2a), rgb(0x0b3d0b), rgb(0xe6e6e6), rgb(0xc26a00)])

// any number, from a slice or Vec: the message carries a `Vec<Color>`
w::color_picker_list(&self.theme_colors, Msg::Colors)
```

The app owns the colors, as with every widget; the picker hands back the whole new list on every change.

* **Slots** (the big swatches at the bottom): click one to choose which color is edited; the selected one has an accent border. Its hex value is printed under it.
* **Square and strip:** drag the square for saturation (left to right) and brightness (bottom to top), the strip for hue. A gray or black has no hue, so the picker remembers the last one.
* **Hex box:** type or paste `#RRGGBB`, `RRGGBB` or `#RGB`; a valid value is assigned to the selected slot at once and the square's pointer and the strip jump to it. While you type something incomplete the color stays as it was. Dragging, swatches and slot changes rewrite the box.
* **Swatches:** `.palette([..])` gives the predefined colors; colors you pick become the *recent* row after them (`.recent(n)`, default 5, 0 turns it off). Clicking a swatch assigns it to the selected slot.
* `.width(px)` (default 248) sizes the square and strip; `.disabled(true)` and the rest of the usual styling work.

The selected slot, remembered hue and recent colors live in the widget (per call site), not in your state. `w::rgb_to_hsv` and `w::hsv_to_rgb` are exported for your own use.

See the gallery's Inputs page.
