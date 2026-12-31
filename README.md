# gui-workspace

Windows-only, minimal-dependency GUI toolkit.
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
| gui-widgets    | ready-made widgets, theme, `sortable`. |
| gui-nodes      | node editor plugin, `flow` evaluator, `host::Scheduler`. |
| gui-dock       | Blender-style split workspace (areas, tabs, corner split/join). |
| gui-viewport   | Photoshop-style image canvas with a transform gizmo. |
| gui            | facade: `use gui::prelude::*;` |
| examples/*     | `counter`, `gallery`, `dock`, `nodes`, `viewport`, `webipc`, `gpt`, `shaderlab` |

API-drift hot spots if something fails to compile: `gui-render/src/lib.rs` (wgpu 30),
`gui-ui/src/ui.rs` (`to_taffy`, measure closure), `gui-platform/src/lib.rs` (windows-window builder).

## Docs

* Guide: `docs/book` (mdBook: `mdbook serve docs/book`). Published with the API reference by
  `.github/workflows/docs.yml` (set Pages to "GitHub Actions" in the repository settings).
* Widget pictures: run `powershell -File tools\screenshots.ps1` on Windows and commit
  `docs/book/src/img/widgets/`.
* API reference: `cargo doc --workspace --no-deps --open`.
* Coming from the old positional widget API: `MIGRATION.md`.

Roadmap and open items: `TODO.md`. LLM and contributor guide: `AGENTS.md`.
