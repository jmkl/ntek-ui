# System tray

`gui::tray()` controls the notification-area icon; describe it with `TraySpec`. Generated from the source by `tools/gen_book_reference.py`.

## General

### `svg`

```rust
fn svg(svg: impl Into<String>, color: Color) -> Self
```

An SVG icon drawn in `color`.

### `image`

```rust
fn image(img: Image) -> Self
```

A colored bitmap icon.

### `new`

```rust
fn new(id: u16, label: impl Into<String>) -> Self
```

A menu item with `id` (clamped to at least 1) and `label`, enabled and unchecked.

### `separator`

```rust
fn separator() -> Self
```

A divider line.

### `checked`

```rust
fn checked(self, on: bool) -> Self
```

Show or hide the check mark.

### `disabled`

```rust
fn disabled(self, on: bool) -> Self
```

Grey the item out (`true`) or enable it.

### `new`

```rust
fn new(icon: TrayIcon, tooltip: impl Into<String>) -> Self
```

A tray icon with `icon` and `tooltip` and no menu.

### `menu`

```rust
fn menu(self, items: Vec<TrayItem>) -> Self
```

Set the right-click menu items.

### `show`

```rust
fn show(&self, spec: TraySpec)
```

Show the icon, or replace what it shows.

### `hide`

```rust
fn hide(&self)
```

Remove the icon.

### `is_visible`

```rust
fn is_visible(&self) -> bool
```

Whether the icon is currently shown.

### `set_tooltip`

```rust
fn set_tooltip(&self, tooltip: impl Into<String>)
```

Change one part of a visible icon (no effect while hidden).

### `set_icon`

```rust
fn set_icon(&self, icon: TrayIcon)
```

Replace the icon.

### `set_menu`

```rust
fn set_menu(&self, items: Vec<TrayItem>)
```

Replace the right-click menu.

### `notify`

```rust
fn notify(&self, title: &str, text: &str)
```

A balloon notification (a toast on Windows 10/11) from the icon. Needs it to be visible.
