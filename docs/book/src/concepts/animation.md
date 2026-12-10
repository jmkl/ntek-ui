# Animation

Transitions and enter/exit animations run on the GPU-friendly property set (opacity, offset,
scale) and are driven by the framework; the loop sleeps when nothing moves.

```rust
div()
    .transition(120.0)                              // style changes (hover, ...) ease over 120 ms
    .layout_transition(200.0)                       // moving to a new place glides
    .enter(Animation::slide_in(-12.0, 0.0, 200.0))  // when it first appears
    .exit(Animation::slide_out(24.0, 0.0, 180.0))   // kept alive while it leaves
    .exit_space(ExitSpace::Collapse)                // neighbours close the gap smoothly
```

* `Animation::pop_in(from, ms)`, `pop_out`, `slide_in(dx, dy, ms)`, `slide_out`, ... are
  ready-made; `.stagger(index, step_ms)` on an animation delays it by `index * step_ms`, so a
  list's items arrive one after another.
* `enter_once(..)` plays only the first time an element with that identity appears (not again
  after every rebuild).
* Popups (select, menu, dialog) use `pop_in` / `pop_out` already.

Animations are interruptible: changing state mid-way continues from the current value.
