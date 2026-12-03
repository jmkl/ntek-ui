# gui-workspace

Windows-only, minimal-dependency GUI toolkit skeleton.
windows-window (window/message loop) + wgpu/DX12 (render) + taffy (layout). Elm-style app model, Tailwind-like styling.

```
cargo run -p counter
```

## Pinned versions (see root Cargo.toml)

| crate          | version  |
|----------------|----------|
| wgpu           | =30.0.1 (default-features off: std, dx12, wgsl) |
| taffy          | =0.16.0  |
| windows-window | =0.100.0 |
| bytemuck       | =1.25.2  |
| pollster       | =1.0.1   |

Commit `Cargo.lock` after the first build.

## Crates

| crate          | role |
|----------------|------|
| gui-core       | Point/Rect/Color, `Event`, `DrawCmd` display list. No deps. |
| gui-style      | `StyleRefinement` + `Styled` trait (Tailwind-like). No taffy dependency. |
| gui-ui         | `App` trait, `Element`, taffy layout, paint, hit-testing, hover/click. |
| gui-render     | wgpu renderer: instanced rounded-rect SDF quads, scissor clips. |
| gui-platform   | windows-window glue, WM_* -> `Event`, a few hand-declared Win32 fns (`sys.rs`). |
| gui            | facade: `use gui::prelude::*;` |
| examples/counter | demo app |

API-drift hot spots if something fails to compile: `gui-render/src/lib.rs` (wgpu 30),
`gui-ui/src/ui.rs` (`to_taffy`, measure closure), `gui-platform/src/lib.rs` (windows-window builder).

## Not done yet (in rough order)

1. **Text.** `DrawCmd::Text` is emitted but not drawn; measurement is a stub (0.55em per char).
   Plan: DirectWrite glyph rasterization -> atlas -> textured quad pipeline.
2. **DPI.** Everything is physical pixels. Add per-monitor DPI awareness + scale factor.
3. **Retained nodes / explicit `.id()`.** Identity is currently the child-index path, rebuilt every paint.
4. **Animation.** `AnimatedValue<T>` ticked by the framework, `InvalidateRect` self-scheduling while active.
5. Focus, keyboard, text input, scroll, WM_MOUSELEAVE tracking (`TrackMouseEvent`).
6. Widgets: button, checkbox, text input, scroll view.
