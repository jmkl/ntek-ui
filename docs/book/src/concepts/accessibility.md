# Accessibility settings

The library reads three Windows preferences at startup and when they change, and follows them
without any code in your app:

| Windows setting | `gui_core::accessibility()` | What happens |
|---|---|---|
| Animation effects off | `reduce_motion` | transitions and `layout_transition` stop, one-shot (`Once`) keyframe animations jump to their end state, so enter animations just appear, and scrolling jumps to its target instead of easing. Looping animations (spinners) keep running: they are feedback. |
| Transparency effects off | `reduce_transparency` | HyperGlass switches itself off, theme glass and translucent surfaces (`ThemeDef::translucent`) become opaque, the palette is re-derived. |
| A contrast theme on | `high_contrast` | borders and separators use the text color (`border` 75 % of it, `border_hi` full). |

```rust
let a = gui::core::accessibility();
if a.reduce_motion { /* skip your own decorative animation */ }
```

* An app can set them itself (`gui::core::set_accessibility(..)`, for an in-app switch); the theme listens (`on_accessibility_change`) and re-derives the palette.
* For testing without touching Windows: `GUI_REDUCE_MOTION=1`, `GUI_REDUCE_TRANSPARENCY=1`, `GUI_HIGH_CONTRAST=1` force a preference on.
* Not covered yet: a window opened with a system backdrop (Mica/Acrylic) or desktop glass keeps it; scroll easing is not reduced.
