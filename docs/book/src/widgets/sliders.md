# Sliders

## `slider`

```rust
slider(self.volume, Msg::Volume)      // value 0..=1, Fn(f32) -> Msg; dragging outside the track keeps tracking
```

![slider](../img/widgets/dark/slider.png)

`.default(v)` makes a double click reset the slider to `v`. `.track_height(units)` and `.track_radius(units)` (4 px units; radius default fully round) change the rail. Takes `.range(min, max)` (the value and the messages then use that range, default 0..=1), `.step(s)` (snap to multiples of `s` from the minimum; arrow keys move one step, default continuous), `.tone(Tone)` and `.disabled(bool)`; e.g. `slider(self.vol, Msg::Vol).range(0.0, 100.0).step(5.0)`; give it a width with `.w(..)` (it fills its parent
otherwise).

## `range_slider`

One or two handles over any range, with ticks (pips), value bubbles and snapping:

```rust
range_slider(&self.range, |v| Msg::Range(v))   // RangeValue: one value or a (low, high) pair
    .range(0.0, 100.0)
    .step(5.0)
    .pips(Pips::Labeled)
    .float(Float::Active)
    .format(|v| format!("{v:.0}%"))
    .stops([0.0, 25.0, 50.0, 100.0])   // only these values can be picked
    .pushy(true)                       // a handle pushes its neighbour
```

Rail and reset: `.track_height(2.0)` / `.track_radius(0.5)` change the rail's thickness and corners (4 px units, default the theme's rail and fully round). `.default(50.0)` makes a double click reset the nearest handle to that value; `.defaults([20.0, 80.0])` gives each handle its own. The held handle now grows around the rail's centre line.

`.stops([..])` together with `.step(..)` gives the **union**: the handle moves in steps and also
snaps to every stop. With stops `[0, 10, 14, 29, 40]` and step 5 you can pick 0, 5, 10, 14, 15,
20, 25, 29, 30, 35 and 40; the arrow keys walk the same list. Without `.step(..)` only the
stops can be picked.

`Pips::Stops` marks and labels only the `.stops([..])` values (nothing for the step grid between them), so `.stops([0.0, 14.0, 29.0, 40.0]).step(5.0).pips(Pips::Stops)` shows four marks while 5-steps stay pickable.

The handle that is being dragged grows a little and every handle, the bar and the value follow the pointer with a soft spring (as in svelte-range-slider-pips); see `Easing::spring` to tune the feel.

![range slider](../img/widgets/dark/range-slider.png)

Other settings: `.fill(RangeFill)`, `.pip_step(..)`, `.track_colors(..)`, `.handle_color(..)`,
`.color(..)`, `.disabled(bool)`, `.sized(..)`.
