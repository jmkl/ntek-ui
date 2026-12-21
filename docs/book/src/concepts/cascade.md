# Cascade: font, size, density, disabled

These five things are set **once, high in the tree**, and inherited by everything below:

| set with | affects |
|---|---|
| `.font_family("..")`, `.font_weight(700)`, `.italic()` | the font of all text below |
| `.text_size(px)` | body text size |
| `.text_color(c)` | default text color |
| `.density(step)` or `.sized(Size::Lg)` | heights, paddings, icon and control sizes (-2 .. 2 = `Xs` .. `Xl`) |
| `.disabled(true)` | every widget below ignores input and looks disabled |

Text color and text size reach plain `text(..)` and `icon(..)` too: `div().text_color(c)
.child(text("x"))` is `c` unless the text sets its own.

**Nearest wins.** If a descendant sets its own value, it replaces the inherited one for itself
and its subtree. A value set directly on a widget (`button(..).h(px(40.0))`) wins over
everything.

```rust
div().size(full())
    .font_family("Segoe UI Variable")
    .text_size(14.0)
    .density(0)                               // the default size, stated once at the root
    .child(button("Normal", Msg::A))
    .child(button("Large", Msg::A).sized(Size::Lg))        // this one only
    .child(div().sized(Size::Sm).child(tabs(..)))          // everything in this div
    .child(div().disabled(self.busy).child(form))
```

## Where widget defaults come from

Widgets never hard-code a size, color or font. When the tree is built each widget receives a
`WidgetCx` with the values it inherited, and reads:

* the theme: colors (`theme::color::*`) and metrics (radii, field height, base text size,
  `size_scale`), and
* the size spec for the inherited density: `theme::spec(cx)`, `theme::body_size(cx)`,
  `theme::small_size(cx)`.

Change the theme or a metric and every widget follows; change density at the root and every
widget scales together. There is no per-widget `size` argument: use `.sized(..)` on the widget
or any ancestor.
