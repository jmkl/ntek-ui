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
