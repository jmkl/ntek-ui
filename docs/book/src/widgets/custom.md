# Write your own widget

A custom widget is a struct plus an implementation of `Widget`; wrapping it with `.build()`
gives it the same builder behaviour as the built-ins: all `Element` and styling methods, the
caller's settings laid over yours, and access to the cascade and the theme.

```rust
use gui::prelude::*;
use gui::widgets::theme;

pub struct Stat { label: String, value: String, tone: Tone }

pub fn stat<M: 'static>(label: impl Into<String>, value: impl Into<String>) -> Built<Stat, M> {
    Stat { label: label.into(), value: value.into(), tone: Tone::Primary }.build()
}

// settings of your own: a normal impl on the built form
impl<M: 'static> Built<Stat, M> {
    pub fn tone(self, tone: Tone) -> Self { self.set(|w| w.tone = tone) }
}

impl<M: 'static> Widget<M> for Stat {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let spec = theme::spec(cx);                       // sizes for the inherited density
        div().flex_col().p(spec.pad_x * 0.5).rounded(theme::radius_box())
            .bg(theme::color::base_200())
            .child(text(self.value).text_size(spec.text * 1.6)
                   .text_color(theme::color::primary()))
            .child(text(self.label).text_size(theme::small_size(cx))
                   .text_color(theme::color::base_content()))
    }
}
```

To make your own widget follow `text_on_glass` like the built-in ones, color its text with
`.text_color_themed(color, strength)` instead of `.text_color(color)`: the color is used as
written, except inside a `text_on_glass` ancestor, where the glass's color replaces it
(`strength` 1.0 for body text, about 0.65 for muted). A color from `cx.text_color()` (set by
the app) stays plain `.text_color(..)`.

Using it:

```rust
div().sized(Size::Lg).child(stat("Users", "1,204").w(30.0).name("users"))
```

* `.sized(Size::Lg)` on the parent changes the stat's sizes, because `view` reads `cx`.
* `.w(30.0)` and `.name("users")` are the caller's: they are laid over what `view` returned and
  win.
* `disabled` inherited from ancestors is in `cx.disabled()`; read it to dim your widget.

## Rules for widgets that fit in

1. Take sizes from `theme::spec(cx)`, `body_size(cx)`, `small_size(cx)`; colors from
   `theme::color::*`; never literals.
2. Don't take a `size` or `font` argument: those are the cascade's job.
3. Provide `.tone(..)` (and `.variant(..)` if it makes sense) with the shared enums.
4. Return messages, keep no state. If you need state, take a value from the app like
   `text_input` takes a `TextField`.
5. Constructors are `#[track_caller]` (put the attribute on yours) so two instances in one
   function stay distinct.

## Without a struct

For a one-off, `component(|cx| ..)` returns an `Element` directly; see
[Components and context](../concepts/components.md).
