# Quick start

Windows 10 2004 or newer, a recent stable Rust toolchain.

```text
cargo run -p counter     # the small one
cargo run -p gallery     # every widget, every page
```

Add the facade crate and import the prelude:

```rust
use gui::prelude::*;
```

The prelude has the element builders (`div`, `text`, `image`, `icon`), the styling trait,
`Color`/`rgb`, the `App` trait, `Tone`, `Variant`, `Size`, the toast function and every
built-in widget constructor (`button`, `checkbox`, `select`, ...).

## A window with a titlebar

```rust
run_with(
    "my app",
    (1100, 760),
    WindowOptions { frameless: true, ..WindowOptions::default() },
    MyApp::new(),
)
.expect("window");
```

With `frameless: true` you draw the titlebar yourself:

```rust
div().size(full()).flex_col()
    .child(titlebar("my app", cx.maximized))   // drag, minimize/maximize/close, snap layouts
    .child(body)
```

## Where to go next

* [The Elm loop](concepts/elm-loop.md) and [layout units](concepts/layout.md)
* [Cascade](concepts/cascade.md): the rule that makes widgets consistent
* [Widgets](widgets/index.md) and [writing your own](widgets/custom.md)
