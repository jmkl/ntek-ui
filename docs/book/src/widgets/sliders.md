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

`.stops([..])` together with `.step(..)` gives the **union**: the handle moves in steps and also
snaps to every stop. With stops `[0, 10, 14, 29, 40]` and step 5 you can pick 0, 5, 10, 14, 15,
20, 25, 29, 30, 35 and 40; the arrow keys walk the same list. Without `.step(..)` only the
stops can be picked.

`Pips::Stops` marks and labels only the `.stops([..])` values (nothing for the step grid between them), so `.stops([0.0, 14.0, 29.0, 40.0]).step(5.0).pips(Pips::Stops)` shows four marks while 5-steps stay pickable.

`Pips::StopLabels` keeps a tick at every step but writes a label only at the declared stops: `.stops([0.0, 14.0, 29.0, 40.0]).step(5.0).pips(Pips::StopLabels)` has ticks at 0, 5, 10, 14, 15, … and numbers under 0, 14, 29 and 40.

The handle that is being dragged grows a little and every handle, the bar and the value follow the pointer with a soft spring (as in svelte-range-slider-pips); see `Easing::spring` to tune the feel.

![range slider](../img/widgets/dark/range-slider.png)

Other settings: `.fill(RangeFill)`, `.pip_step(..)`, `.track_colors(left, center, right)` (or one segment at a time with `.left_color(c)`, `.center_color(c)`, `.right_color(c)`), `.handle_color(..)`,
`.color(..)`, `.disabled(bool)`, `.sized(..)`.
