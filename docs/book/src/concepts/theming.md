# Theming

A theme is a set of **color tokens** (`primary`, `secondary`, `accent`, `neutral`, `info`,
`success`, `warning`, `error`, `base-100..300`, each with a `-content` text color) plus
**metrics** (`radius_box`, `radius_field`, `radius_selector`, `field_h`, `text_base`,
`size_scale`, ...).

```rust
theme::apply("light");                       // switch by name; every widget follows
theme::names();                              // all registered themes

theme::define(theme::ThemeDef {              // your own: change a few tokens of a built-in
    name: "brand".into(),
    colors: theme::Tokens { primary: rgb(0xf43f5e), ..theme::Tokens::dark() },
    metrics: theme::Metrics { radius_field: 4.0, ..Default::default() },
    ..theme::ThemeDef::dark()
});
```

Widgets read tokens through accessors (`theme::color::primary()`), so a theme change repaints
the whole UI. `Tone` (`Primary`, `Secondary`, `Accent`, `Neutral`, `Info`, `Success`,
`Warning`, `Error`) is how a widget picks which token family to use.

## Translucent surfaces (system backdrops)

When the window has a system backdrop (`Backdrop::Mica` or `Backdrop::Acrylic`, see
[The window](window.md)), solid cards, panels and inputs would hide it. Make the theme
translucent instead:

```rust
let mut d = theme::current_def().translucent(0.4);   // 0.35 .. 0.6 reads well
d.name = "my-mica".into();
theme::define(d);
theme::apply("my-mica");
```

`ThemeDef::surface_alpha` fades `bg`, `surface`, `surface_hi`, `surface_lo`, `surface_deep`, the
hover shade and the borders (each keeps its own proportion of `alpha`: raised shades stay
stronger, the page background weaker); text and accent colors are untouched. The widgets are
plain tinted fills, so a screen of cards costs nothing extra.
