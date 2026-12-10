# Components and context

## Components

A component is an element made when the tree is built, with the inherited values at hand:

```rust
fn chip<M: 'static>(label: &'static str) -> Element<M> {
    component(move |cx| {
        let size = cx.text_size().unwrap_or(13.0);
        div().px(2.0).rounded_full().child(text(label).text_size(size))
    })
}
```

Whatever the caller sets on the result (`.w(..)`, `.name(..)`, handlers, extra children) is
laid over what the component made: the caller always wins, and the caller's identity is kept.
Built-in widgets are components too; see [Write your own widget](../widgets/custom.md) for the
trait-based form with builder methods.

## Context

An ancestor can hand a value to everything below it:

```rust
div().provide(UserPrefs { compact: true }).child(settings_panel())
// in any component or widget below:
let prefs = cx.get::<UserPrefs>();           // Option<Rc<UserPrefs>>
```

The nearest provider of a type wins, like the cascade. Use it for app-level settings that many
custom widgets need (units, locale, feature flags) without threading arguments through every
function.
