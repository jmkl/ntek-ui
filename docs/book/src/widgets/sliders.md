# Sliders

## `slider`

```rust
slider(self.volume, Msg::Volume)      // value 0..=1, Fn(f32) -> Msg; dragging outside the track keeps tracking
```

![slider](../img/widgets/dark/slider.png)

Takes `.tone(Tone)` and `.disabled(bool)`; give it a width with `.w(..)` (it fills its parent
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

`.stops([..])` together with `.step(..)` gives the **union**: the handle moves in steps and also
snaps to every stop. With stops `[0, 10, 14, 29, 40]` and step 5 you can pick 0, 5, 10, 14, 15,
20, 25, 29, 30, 35 and 40; the arrow keys walk the same list. Without `.step(..)` only the
stops can be picked.

![range slider](../img/widgets/dark/range-slider.png)

Other settings: `.fill(RangeFill)`, `.pip_step(..)`, `.track_colors(..)`, `.handle_color(..)`,
`.color(..)`, `.disabled(bool)`, `.sized(..)`.
