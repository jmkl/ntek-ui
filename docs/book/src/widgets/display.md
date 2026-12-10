# Badge, progress, avatar, spinner, card, separator

```rust
badge("beta").tone(Tone::Info)
progress(0.4).tone(Tone::Success)          // fraction 0..=1
avatar("MK").diameter(11.0).tone(Tone::Accent)   // diameter in scale units
spinner().tone(Tone::Primary)
card("Title", body)                        // titled surface
separator()                                // .vertical() for a vertical rule
```

![badge](../img/widgets/dark/badge.png)
![progress](../img/widgets/dark/progress.png)
![avatar](../img/widgets/dark/avatar.png)
![spinner](../img/widgets/dark/spinner.png)
![card](../img/widgets/dark/card.png)
![separator](../img/widgets/dark/separator.png)

Text helpers: `heading(..)`, `subheading(..)`, `label(..)`, `muted(..)`; they follow the
inherited font and are sized from the theme.

![density](../img/widgets/dark/density.png)

The picture above shows the same row of widgets under `.sized(Size::Sm)`, `Md` and `Lg`.
