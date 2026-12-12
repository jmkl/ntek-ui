# Text fields

```rust
text_input(&self.name, Msg::Name)          // &TextField: your state; Fn(TextField) -> Msg
    .placeholder("Your name")
    .on_submit(Msg::Submit)                // Enter
    .width(200.0)

text_area(&self.bio, Msg::Bio).rows(3).width(240.0)   // multi-line, wraps, scrolls
```

![text input](../img/widgets/dark/text-input.png)
![text area](../img/widgets/dark/text-area.png)

`TextField` holds the text, caret and selection; keep one per field in your state
(`TextField::new("initial")`) and read `.text()` when you need the string. Editing is complete:
selection by mouse, double-click to pick a word, shift-arrows, word moves, clipboard.

The font, text size and density come from the cascade like everywhere else. A field can still
have its own: `text_input(..).font_family("Consolas")`.

Moving focus from code: give a field `.focus_name("name")` and call `set_focus("name")` from
`update`.

## Colored text (code editors)

`.highlight(f)` on a `text_area` colors parts of the text. `f` gets the whole text and returns `(byte range, color)`
pairs; anything not listed keeps the normal color. Use a fixed-width font so the colors line up with the caret.

```rust
text_area(&self.code, Msg::Code)
    .font_family("Consolas")
    .highlight(|src| my_tokenizer(src))   // Vec<(Range<usize>, Color)>
```

It runs on every view of the field, so keep it linear in the text. `examples/shaderlab` is a complete example with
a WGSL tokenizer.
