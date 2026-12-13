# Sliders

## `slider`

```rust
slider(self.volume, |v, commit| Msg::Volume(v, commit))      // value 0..=1, Fn(f32, Commit) -> Msg; dragging outside the track keeps tracking
```

![slider](../img/widgets/dark/slider.png)

`.default(v)` makes a double click reset the slider to `v`. `.track_height(units)` and `.track_radius(units)` (4 px units; radius default fully round) change the rail. Takes `.range(min, max)` (the value and the messages then use that range, default 0..=1), `.step(s)` (snap to multiples of `s` from the minimum; arrow keys move one step, default continuous), `.tone(Tone)` and `.disabled(bool)`; e.g. `slider(self.vol, Msg::Vol).range(0.0, 100.0).step(5.0)`; give it a width with `.w(..)` (it fills its parent
otherwise).

`commit` is `false` while the pointer is pressed on the track or dragging, and `true` once when it is released and for each arrow / Home / End key press (the same `Commit` flag as `range_slider`). Update your state on every message and do the costly part (save, search, network) only when `commit` is true.

## `range_slider`

One or two handles over any range, with ticks (pips), value bubbles and snapping:

```rust
range_slider(&self.range, |v, commit| Msg::Range(v, commit))   // RangeValue: one value or a (low, high) pair
    .range(0.0, 100.0)
    .step(5.0)
    .pips(Pips::Labeled)
    .float(Float::Active)
    .format(|v| format!("{v:.0}%"))
    .stops([0.0, 25.0, 50.0, 100.0])   // only these values can be picked
    .pushy(true)                       // a handle pushes its neighbour
```

`commit` (`Commit`, a `bool`) is `false` for every value streamed while a handle is dragged or the rail is pressed, and `true` once when the pointer is released, and for each keyboard step and each double-click reset. Update your state on every message so the handle follows the pointer, and do the costly part (save, search, network) only when `commit` is true.

Rail and reset: `.track_height(2.0)` / `.track_radius(0.5)` change the rail's thickness and corners (4 px units, default the theme's rail and fully round). `.default(50.0)` makes a double click reset the nearest handle to that value; `.defaults([20.0, 80.0])` gives each handle its own. The held handle now grows around the rail's centre line.

`.stops([..])` are landing places: **Shift+drag pulls the handle onto one within 10 px**, the arrow keys walk the
stops (and the step grid too, when `.step(..)` is set: with stops `[0, 10, 14, 29, 40]` and step 5
they visit 0, 5, 10, 14, 15, 20, 25, 29, 30, 35, 40). A plain drag only keeps the step's resolution.

### Pips: arrows, not ticks

Marks under the rail are small **arrows**. They are never drawn per step, so `0..4096` with `.step(5.0)` costs the same as `0..100`.

* `Pips::Ends`: an arrow at each end. `Pips::Steps`: one every `.pip_step(..)`. `Pips::Stops`: one at each `.stops([..])` value.
* `Pips::Labeled`: like `Steps`, with the value written under each arrow. Use it only when there are few marks, or the numbers run into each other.
* Hovering an arrow shows its value. **Clicking an arrow moves the nearest handle to it** (one finished change: `commit` is `true`).

```rust
range_slider(&self.r, |v, c| Msg::R(v, c))
    .range(0.0, 4096.0).step(5.0)
    .stops([0.0, 1872.0, 2497.0, 4096.0])   // arrows only here; every multiple of 5 stays pickable
    .pips(Pips::Stops)
```

Dragging is **free**: the handle follows the pointer at the `.step(..)` resolution and ignores the stops. **Hold Shift while dragging to be pulled onto stops**: a stop within 10 px of the pointer captures the handle, otherwise it stays free. Pressing or releasing Shift in the middle of a drag takes effect at once, without moving the mouse. (Without stops, Shift changes nothing.) Arrow keys step from stop to stop, and a click on a pip arrow jumps the nearest handle onto its stop.

**Keyboard:** pressing the rail (or a handle) focuses the handle that was taken, so Left/Right/Up/Down, PageUp/PageDown, Home and End work right after a click, as on `slider`. Tab also walks the handles.

Handles snap in O(log n) in the number of stops, whatever the range. The handle that is held grows (a paint-only scale, no layout), and the bar follows the pointer without easing: dragging never lags behind the hand.

![range slider](../img/widgets/dark/range-slider.png)

Other settings: `.fill(RangeFill)`, `.pip_step(..)`, `.track_colors(left, center, right)` (or one segment at a time with `.left_color(c)`, `.center_color(c)`, `.right_color(c)`), `.segment_colors(vec![..])` (one color per segment, left to right: `n + 1` for `n` handles; wins over the three above), `.handle_color(..)`,
`.color(..)`, `.disabled(bool)`, `.sized(..)`.
