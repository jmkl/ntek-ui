# Theme functions (`widgets::theme`)

Define, apply and query themes, and derive colors from the palette. Generated from the source by `tools/gen_book_reference.py`.

## General

### `define`

```rust
fn define(def: ThemeDef)
```

Register a theme (replacing one with the same name; re-applies it if it is the current one).

### `names`

```rust
fn names() -> Vec<String>
```

Names of the registered themes, built-ins first.

### `apply`

```rust
fn apply(name: &str) -> bool
```

Switch to the registered theme `name` (also the window's clear color and title bar mode). Returns false, changing nothing, if there is none. Takes effect on the next `view()`.

### `glass`

```rust
fn glass() -> Option<gui_style::Glass>
```

The glass the current theme asks for (`ThemeDef::glass`), `None` for solid themes.

### `glass_surface`

```rust
fn glass_surface<M>(el: gui_ui::Element<M>) -> gui_ui::Element<M>
```

A popup / panel surface: frosted glass when the theme is a glass theme (no solid fill), otherwise `el` as it is (keep its `bg`). Each glass surface under another costs the renderer a backdrop copy, so use it for the few things that float, not for every box.

### `current_def`

```rust
fn current_def() -> ThemeDef
```

The current theme's definition.

### `current_name`

```rust
fn current_name() -> String
```

The name of the current theme.

### `epoch`

```rust
fn epoch() -> u32
```

Changes whenever the theme is switched or redefined.

### `set`

```rust
fn set(t: Theme)
```

Switch between the two original themes.

### `current`

```rust
fn current() -> Theme
```

`Dark` when the current theme is dark (custom themes count by their `dark` flag).

### `toggle`

```rust
fn toggle()
```

Dark <-> light: a dark theme switches to `light`, a light one to `dark`.

### `color_named`

```rust
fn color_named(name: &str) -> Option<Color>
```

A color of the current theme by its DaisyUI name (`"primary"`, `"base-100"`).

### `mix`

```rust
fn mix(a: Color, b: Color, k: f32) -> Color
```

`a` mixed `k` (0..1) of the way toward `b`.

### `lighten`

```rust
fn lighten(c: Color, k: f32) -> Color
```

`c` mixed `k` (0..1) of the way toward white.

### `darken`

```rust
fn darken(c: Color, k: f32) -> Color
```

`c` mixed `k` (0..1) of the way toward black.

### `define_class`

```rust
fn define_class(name: impl Into<String>, f: impl Fn() -> StyleRefinement + 'static)
```

Name a reusable style. `f` runs each time the class is used, so it can read the current theme: `define_class("card", || StyleRefinement::default().bg(color::base_200()).rounded(radius_box()))`. Use it with `element.apply(&theme::class("card"))`.

### `class`

```rust
fn class(name: &str) -> StyleRefinement
```

The style registered under `name` (empty if there is none), evaluated now.

### `radius_box`

```rust
fn radius_box() -> f32
```

Corner radius of cards, panels and dialogs (HyperGlass: rounder).

### `radius_field`

```rust
fn radius_field() -> f32
```

Corner radius of fields and controls (HyperGlass: rounder).

### `radius_selector`

```rust
fn radius_selector() -> f32
```

Corner radius of selectors: checkboxes, toggles, radios, badges (HyperGlass: capsule).

### `spec`

```rust
fn spec(cx: &gui_ui::WidgetCx) -> SizeSpec
```

The measurements a widget in this place uses: the theme's metrics at the density that cascaded down to it (`.density(..)` on an ancestor; the nearest one wins).

### `body_size`

```rust
fn body_size(cx: &gui_ui::WidgetCx) -> f32
```

Body text size in this place: the text size an ancestor set, else the theme's for the density.

### `small_size`

```rust
fn small_size(cx: &gui_ui::WidgetCx) -> f32
```

Small text size (badges, pips) in this place: 85% of the body size.

### `palette`

```rust
fn palette() -> Palette
```

The current theme's palette.
