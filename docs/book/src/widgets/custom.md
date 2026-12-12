# Write your own widget

A custom widget is a struct plus an implementation of `Widget`; wrapping it with `.build()`
gives it the same builder behaviour as the built-ins: all `Element` and styling methods, the
caller's settings laid over yours, and access to the cascade and the theme.

```rust
use gui::prelude::*;
use gui::widgets::theme;

pub struct Stat { label: String, value: String, tone: Tone }

#[track_caller]
pub fn stat<M: 'static>(label: impl Into<String>, value: impl Into<String>) -> Built<Stat, M> {
    Stat { label: label.into(), value: value.into(), tone: Tone::Primary }.build()
}

// settings of your own: an extension trait on the built form (see the note below)
pub trait StatSettings {
    fn tone(self, tone: Tone) -> Self;
}

impl<M: 'static> StatSettings for Built<Stat, M> {
    fn tone(self, tone: Tone) -> Self { self.set(|w| w.tone = tone) }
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

**Why a trait?** `Built` belongs to the library, so in your crate `impl<M> Built<Stat, M> { .. }`
is rejected with `error[E0116]: cannot define inherent impl for a type outside of the crate`.
An extension trait is the way around it: define it next to the widget and `use` it where you call
`.tone(..)` (import the trait, or re-export it from your widget module). Inside the library
itself, plain `impl Built<..>` blocks are fine. The example above is compiled from outside the
library in `crates/gui/tests/custom_widget.rs`.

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
3. Provide `.tone(..)` (through your settings trait) (and `.variant(..)` if it makes sense) with the shared enums.
4. Return messages, keep no state. If you need state, take a value from the app like
   `text_input` takes a `TextField`.
5. Constructors are `#[track_caller]` (put the attribute on yours) so two instances in one
   function stay distinct.

## Without a struct

For a one-off, `component(|cx| ..)` returns an `Element` directly; see
[Components and context](../concepts/components.md).

## Keeping state inside a widget

Most state belongs in your model (the Elm way). When a widget needs a little of its own (an open flag, a
month on show), key it by `cx.id()`: a number that is the same on every rebuild and different for every
instance, including several made by one call site in a loop. Give an item an explicit `.id(..)` if the
list reorders, and its state follows it.

```rust
thread_local! { static OPEN: RefCell<HashMap<u64, bool>> = RefCell::new(HashMap::new()); }

impl<M: 'static> Widget<M> for Drawer<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let open = OPEN.with(|o| o.borrow().get(&cx.id()).copied().unwrap_or(false));
        // ...
    }
}
```

The built-in color picker, color well and date picker work this way.

## Bad input

Widgets accept whatever you give them without panicking: sliders sort and repair their range
(`range(10.0, 0.0)` becomes `0 ..= 10`, an empty range gets a width of 1), NaN and infinite values read as the
minimum (progress as 0), a date with month 0 or 13 is clamped, and an invalid hotkey is skipped with a note on
stderr. Do the same in your own widgets: a NaN that reaches layout or `f32::clamp` poisons or panics.
