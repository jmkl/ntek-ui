# Shader effects (`gui::fx`)

Register WGSL post-processing shaders and run them over the window; see the guide for the shader contract. Generated from the source by `tools/gen_book_reference.py`.

## General

### `new`

```rust
fn new(name: &str) -> Effect
```

An effect by name, live, with zero parameters.

### `params`

```rust
fn params(self, p: [f32
```

All four parameters.

### `param`

```rust
fn param(self, i: usize, v: f32) -> Effect
```

One parameter (0..4); an index outside that is ignored.

### `color`

```rust
fn color(self, c: Color) -> Effect
```

The shader's color input, `u.color`.

### `duration_ms`

```rust
fn duration_ms(self, ms: f32) -> Effect
```

Play once for `ms` milliseconds instead of running continuously. With `Element::effect` it plays when the element appears, with `Element::effect_on_click` after each click, with [`play`] right away. Skipped under Reduce Motion.

### `still`

```rust
fn still(self) -> Effect
```

The effect does not depend on time or the pointer: no continuous redraw, and it stays on under Reduce Motion.

### `register`

```rust
fn register(name: &str, wgsl: &str)
```

Add or replace the shader `name`. Registering the same name again recompiles it (hot reload). Errors do not show up here: the source is compiled when first drawn, see [`status`].

### `unregister`

```rust
fn unregister(name: &str)
```

Remove the shader `name`; elements that still ask for it draw nothing extra.

### `status`

```rust
fn status(name: &str) -> Status
```

What the renderer made of `name`.

### `set_screen`

```rust
fn set_screen(effect: Option<Effect>)
```

Run `effect` over the whole window, on top of everything (overlays included). `None` turns it off.

### `play`

```rust
fn play(effect: Effect)
```

Play `effect` once over the whole window, now: a flash, a transition, a glitch on a click. Without a duration it plays for 300 ms. Several can overlap. Nothing happens under Reduce Motion.

### `take_played`

```rust
fn take_played() -> Vec<Effect>
```

The effects started with [`play`] since the last call (UI side).

### `screen`

```rust
fn screen() -> Option<Effect>
```

The window-wide effect, if any.

### `source`

```rust
fn source(name: &str) -> Option<(u64, Arc<str>)>
```

The registered source of `name` and its version (renderer side).

### `set_status`

```rust
fn set_status(name: &str, version: u64, status: Status)
```

Record the outcome of compiling `version` of `name` (renderer side). Ignored when the source was replaced meanwhile.

### `set_pointer`

```rust
fn set_pointer(x: f32, y: f32, pressed: bool)
```

The pointer for `u.mouse` / `u.pressed`, logical px (UI side).

### `pointer`

```rust
fn pointer() -> (f32, f32, bool)
```

The pointer the UI last reported: logical x, y and whether a button is down (renderer side).
