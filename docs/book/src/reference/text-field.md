# TextField

The editing state behind `text_input` / `text_area`; keep one in your model. Generated from the source by `tools/gen_book_reference.py`.

## General

### `new`

```rust
fn new(text: impl Into<String>) -> Self
```

A field holding `text`, caret at the end.

### `text`

```rust
fn text(&self) -> &str
```

The whole text.

### `is_empty`

```rust
fn is_empty(&self) -> bool
```

No text at all.

### `caret`

```rust
fn caret(&self) -> usize
```

Caret position as a byte index into `text()`.

### `selection`

```rust
fn selection(&self) -> Option<Range<usize>>
```

The selected byte range, if any.

### `selected_text`

```rust
fn selected_text(&self) -> &str
```

The selected text, or "" with no selection.

### `set_text`

```rust
fn set_text(&self, text: impl Into<String>)
```

Replace everything; the caret goes to the end.

### `select_all`

```rust
fn select_all(&self)
```

Select the whole text, caret at the end.

### `set_caret`

```rust
fn set_caret(&self, idx: usize, extend: bool)
```

Move the caret to `idx` (clamped, snapped to a char boundary); `extend` keeps the anchor so the range between them becomes the selection.

### `select`

```rust
fn select(&self, r: Range<usize>)
```

Select the byte range `r`.

### `insert`

```rust
fn insert(&self, s: &str)
```

Replace the selection (or insert at the caret) with `s`.

### `backspace`

```rust
fn backspace(&self, word: bool)
```

Delete the selection, or the char (`word`: the word) before the caret.

### `delete`

```rust
fn delete(&self, word: bool)
```

Delete the selection, or the char (`word`: the word) after the caret.
