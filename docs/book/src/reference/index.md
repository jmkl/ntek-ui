# Reference

These pages list every method with its signature and doc comment. They are generated from the source by
`python3 tools/gen_book_reference.py`, so they cannot fall behind the code; the guides explain how the
pieces fit together.

| Page | Covers |
|---|---|
| [Styling methods](styled.md) | the whole `Styled` trait: layout, sizing, color, borders, shadows, glass, transitions, state variants |
| [Element methods](element.md) | events, focus, names, overlays, animation, virtual lists, native views |
| [Overlay methods](overlay.md) | placement and dismissal of popups |
| [TextField](text-field.md) | the editing state behind text inputs |
| [Window control](window.md) | `gui::window()` |
| [System tray](tray.md) | `gui::tray()`, `TraySpec`, `TrayItem` |
| [Toasts](toast.md) | `gui::toast(..)` and the `Toast` builder |
| [Fonts](fonts.md) | `gui::font` |
| [Proxy](proxy.md) | sending messages from other threads |
| [Shader effects](fx.md) | `gui::fx`: register, `Effect`, `set_screen` |
| [Theme functions](theme-api.md) | `widgets::theme`: define, apply, query, color helpers |

Widget constructors and their settings are on the [widget pages](../widgets/index.md); Rust's own `cargo doc`
has the type-level detail.
