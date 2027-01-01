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
selection by mouse, double-click to pick a word, shift-arrows, word moves, clipboard, undo / redo.

The font, text size and density come from the cascade like everywhere else. A field can still
have its own: `text_input(..).font_family("Consolas")`.

Moving focus from code: give a field `.name("name")` and call `set_focus("name")` from
`update`.

## Undo and redo

Ctrl+Z undoes, Ctrl+Y or Ctrl+Shift+Z redoes. Nothing to set up: the history lives inside the
`TextField` value, so every field has its own and it survives your `update` storing the new value.

- A run of typing is one step; a new step starts at the first letter after a space, so undo
  walks back word by word. Backspace and Delete runs are one step each.
- A paste, a cut, a word delete (Ctrl+Backspace) and Enter in an area are steps of their own.
- Undo puts the caret and selection back as they were (a replaced selection comes back selected).
- Moving the caret ends a run. Up to 500 steps are kept.
- With nothing left to undo, Ctrl+Z is **not** consumed by the field, so an app-level undo (a
  `Keymap` bind, an editor canvas) still gets the key.

From code: `field.undo()`, `field.redo()`, `can_undo()`, `can_redo()`, `clear_history()`.
`set_text(..)` means "new content" and clears the history; `insert(..)` is an ordinary, undoable
edit (so `select_all()` + `insert(..)` replaces the text in a way the user can still undo).
Two fields with the same text, caret and selection are equal whatever their history.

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

### Built-in highlighters

`gui::widgets::highlight` ships small tokenizers for **WGSL**, **JSON** and **JavaScript/TypeScript**, plus a
general-purpose one that takes a word list. `Palette` picks the colors (`dark()`, `light()`, or `from_theme()`
which follows the current theme's light/dark flag); `.highlighter(lang)` returns the closure `.highlight(..)`
takes.

```rust
use gui::widgets::highlight::{Lang, Palette};

text_area(&self.code, Msg::Code)
    .font_family("Consolas")
    .highlight(Palette::from_theme().highlighter(Lang::Wgsl))
```

`Palette::keywords(&["SELECT", "FROM", "WHERE"])` is the general-purpose one: your words get the keyword color,
and comments (`//`, `/* .. */`), strings and numbers are colored like everywhere. To follow `theme::apply(..)`
at runtime, build the palette inside the closure instead:

```rust
.highlight(move |src| {
    gui::widgets::highlight::highlight(src, Lang::Json, &gui::widgets::highlight::Palette::from_theme())
})
```

What they color: keywords, types (`vec4<f32>`, TS primitives, names after `class`), built-ins and function
calls, numbers (hex, exponents, `_` separators), strings (escapes, JS template literals), comments (WGSL block
comments nest), `@attributes` / decorators, and JSON property keys vs string values. They are tokenizers, not
parsers, and linear in the text: JS regex literals are not recognized, and template `${..}` interpolations are
colored as part of the string. For anything richer, write your own closure (or copy `examples/shaderlab`).
