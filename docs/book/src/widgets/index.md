# Widgets

Every widget is a function returning a builder. Configure it with chained calls and pass it to
`.child(..)`:

```rust
div().flex_col().gap(2.0)
    .child(button("Save", Msg::Save).tone(Tone::Success))
    .child(checkbox("Remember me", self.remember, Msg::Remember).disabled(self.busy))
```

What you can chain on any widget:

1. the widget's own settings (`.tone(..)`, `.selected(..)`, `.rows(..)`, see its page),
2. every `Element` method: `.name(..)`, `.id(..)`, `.on_click(..)`, `.overlay(..)`,
   `.hover_of(..)`, ...
3. every styling method: `.w(..)`, `.bg(..)`, `.px(..)`, `.sized(Size::Lg)`, ...

What you set always wins over the widget's own defaults. What you leave alone comes from the
theme and from the [cascade](../concepts/cascade.md).

Two rules hold for all of them:

* **`.disabled(bool)`** works on every widget (and on any container, for everything inside).
* **One vocabulary for color roles**: `Tone` (`Primary`, `Secondary`, `Accent`, `Neutral`,
  `Info`, `Success`, `Warning`, `Error`) and, where it applies, `Variant` (`Solid`, `Soft`,
  `Ghost`). The same words mean the same thing on a button, a badge, a progress bar, a slider.

A widget converts into an `Element` wherever one is expected. A function that returns
`Element<Msg>` ends with `.into()`:

```rust
fn save_button() -> Element<Msg> { button("Save", Msg::Save).into() }
```

Pictures on these pages come from the gallery's Shots page (`tools/screenshots.ps1`).
