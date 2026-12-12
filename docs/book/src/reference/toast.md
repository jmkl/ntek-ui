# Toast functions and builder

Show a toast from `update` with `gui::toast(..)`; build richer ones with `Toast::new(..)`. Generated from the source by `tools/gen_book_reference.py`.

## General

### `new`

```rust
fn new(text: impl Into<String>) -> Toast
```

A toast with this text: an info toast that disappears after 3.5 s.

### `info`

```rust
fn info(self) -> Toast
```

Make it an info toast (the default); an unchanged display time follows the kind.

### `success`

```rust
fn success(self) -> Toast
```

Make it a success toast; an unchanged display time follows the kind (3 s).

### `warning`

```rust
fn warning(self) -> Toast
```

Make it a warning toast; an unchanged display time follows the kind (5 s).

### `error`

```rust
fn error(self) -> Toast
```

Make it an error toast; an unchanged display time follows the kind (7 s).

### `detail`

```rust
fn detail(self, s: impl Into<String>) -> Toast
```

A second, dimmer line.

### `duration`

```rust
fn duration(self, ms: f32) -> Toast
```

Show for this many milliseconds (the default depends on the kind).

### `sticky`

```rust
fn sticky(self) -> Toast
```

Stay until clicked or dismissed from code.

### `key`

```rust
fn key(self, key: impl Hash) -> Toast
```

Showing a toast with a key that is already on screen replaces that one in place (and restarts its timer) instead of stacking a new one: progress, "saving…", repeats.

### `action`

```rust
fn action<M: Clone + 'static>(self, label: impl Into<String>, msg: M) -> Toast
```

A button on the toast; pressing it dismisses the toast and sends `msg`.

### `toast`

```rust
fn toast(t: impl Into<Toast>)
```

Show a toast. A `&str` / `String` is an info toast with the default time.

### `dismiss_toast`

```rust
fn dismiss_toast(key: impl Hash)
```

Dismiss the toast shown with `Toast::key(key)`.

### `clear_toasts`

```rust
fn clear_toasts()
```

Dismiss every toast.

### `set_toast_theme`

```rust
fn set_toast_theme(t: ToastTheme)
```

The look of toasts from now on. `gui_widgets::theme::apply` / `define` call this.
