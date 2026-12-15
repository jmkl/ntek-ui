# Buttons

```rust
button("Save", Msg::Save)                                  // solid primary
button("Delete", Msg::Delete).tone(Tone::Error)
button("Cancel", Msg::Cancel).tone(Tone::Neutral).soft()   // the quiet raised look
button("Ok", Msg::Ok).tone(Tone::Success).soft()           // daisyUI btn-soft: tinted fill, tone-colored text
button("Ok", Msg::Ok).tone(Tone::Success).soft_opacity(0.3) // stronger tint
button("More", Msg::More).ghost()                          // no fill until hovered
button("Close", Msg::Close).icon(icon)                     // icon before the label
icon_button(icon, Msg::Close).ghost()                      // square, icon only
button("Busy", Msg::Noop).disabled(true)
```

![button](../img/widgets/dark/button.png)
![button tones](../img/widgets/dark/button-tones.png)
![button variants](../img/widgets/dark/button-variants.png)
![icon button](../img/widgets/dark/icon-button.png)

| method | |
|---|---|
| `.tone(Tone)` | color role, default `Primary` (`icon_button` starts `Neutral`) |
| `.variant(Variant)` / `.soft()` / `.ghost()` | fill style |
| `.soft_opacity(0.0..1.0)` | soft look with your own tint strength (default 0.16): tone color at that opacity, text in the tone color |
| `.icon(Icon)` | icon before the label |
| `.disabled(bool)` | no input, dimmed |

Height, padding, text size and corner radius come from the theme and the inherited density:
`div().sized(Size::Lg).child(button(..))`.
