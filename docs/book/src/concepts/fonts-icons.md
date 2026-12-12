# Fonts, icons and images

## Fonts

The UI font is the system one until you register another. `gui::font` (see [Fonts](../reference/fonts.md)):

```rust
if let Some(f) = gui::font::load_file("assets/Inter.ttf") {
    gui::font::set_default_family(&f.family);   // every text uses it (`family` is for `.font_family(..)`)
}
```

`font::load` takes bytes (`include_bytes!`) instead of a path. A single element picks a family with
`.font_family("Name")` and a weight with `.font_bold()`, `.font_semibold()`, `.font_medium()`,
`.font_light()`, `.font_normal()`; `.italic()` / `.not_italic()` switch the slant. Font, size and color
cascade to descendants (see [Cascade](cascade.md)). A missing family falls back to the default.

## Icons

An icon is an SVG drawn with the current text color (`currentColor`), so it follows themes and states:

```rust
icon(gui::icon_svg(r#"<svg viewBox="0 0 24 24" stroke="currentColor" fill="none">...</svg>"#)).size(5.0)
```

- `icon_svg(src: &'static str)` parses once and reuses the result, so it is safe to call from `view`
  (`icon_svg(include_str!("house.svg"))`). An SVG that fails to parse is reported on stderr and draws nothing.
- `register_icon("save", svg)` (at startup) gives it a name; `icon_named("save")` returns `Option<Icon>`.
- `Icon::from_svg(&str)` returns `Result<Icon, String>` when you want to handle the error yourself.
- Style an icon with `.size(units)`, `.text_color(c)` and `.icon_rotate(deg)`.

## Images

`image(Image)` draws a decoded image; `Image::from_png(bytes)` decodes a PNG and `Image::from_rgba(w, h, pixels)`
wraps raw pixels (`None` if the length is not `w * h * 4`). `.image_fit(ImageFit::Cover | Contain | Fill)`
chooses how it fills its box, `.image_tint(color)` multiplies it. Clone an `Image` freely: the pixels are shared and
the GPU copy is cached by identity.
