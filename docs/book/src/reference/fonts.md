# Fonts (`gui::font`)

Register fonts and set the default family. Generated from the source by `tools/gen_book_reference.py`.

## General

### `family`

```rust
fn family(name: &str) -> FamilyId
```

Intern a family name.

### `family_name`

```rust
fn family_name(id: FamilyId) -> String
```

Name of an interned family.

### `resolve`

```rust
fn resolve(key: FontKey) -> FontId
```

Intern a face request.

### `key`

```rust
fn key(id: FontId) -> FontKey
```

The request behind an id (unknown ids give the default).

### `family_of`

```rust
fn family_of(key: FontKey) -> String
```

The family a request really uses (the default UI family when it names none).

### `set_default_family`

```rust
fn set_default_family(name: &str)
```

Change the UI font (default "Segoe UI"). Call it at startup, before the first frame.

### `epoch`

```rust
fn epoch() -> u32
```

Bumped when something the text backend caches changed (a font was loaded, the default family changed).

### `load`

```rust
fn load(bytes: &[u8]) -> Option<LoadedFont>
```

Register a TTF / OTF / TTC font from memory for this process. Returns its family, or None when the data is not a font. Do it before the first frame (`main`, before `run`).  ```ignore let inter = gui::font::load(include_bytes!("../assets/Inter-Regular.ttf")).unwrap(); div().font_family(&inter.family) ```

### `load_file`

```rust
fn load_file(path: impl AsRef<std::path::Path>) -> Option<LoadedFont>
```

`load` a font file.

### `take_pending`

```rust
fn take_pending() -> Vec<Vec<u8>>
```

Fonts waiting to be registered with the system (the text backend drains this).

### `parse`

```rust
fn parse(b: &[u8]) -> Option<LoadedFont>
```

Family (name ID 1), weight class and italic flag of the first font in `b`.
