# AGENTS.md: how to use and change this GUI library

For an LLM (or a new contributor) working with this repository. Read this first; it tells you what
exists, where to look, and what to run. **When you add or change a feature, document it in the
same change** (see "Checklist" at the end).

## What this is

A **Windows-only, minimal-dependency Rust GUI toolkit**: window and message loop
(`windows-window`), wgpu/DX12 rendering, `taffy` flex layout, GDI text. Elm-style apps
(`App { Msg, update, view }`) styled with a Tailwind-like typed method chain. Every external
dependency is pinned with `=` in the root `Cargo.toml`; do not add a dependency without asking.

You usually cannot run it (it needs Windows and a GPU). Check with `cargo check`, `cargo test`
and `cargo doc`, and say plainly what you could not verify.

## Where things are

| Crate | What it is |
|---|---|
| `gui` | The facade. Apps do `use gui::prelude::*;`. Re-exports `gui::dock`, `gui::nodes`, `gui::viewport`, `gui::widgets`, `gui::style`, `gui::core`. |
| `gui-core` | Geometry (`Point`, `Rect`, `Color`, `Corners`), input `Event`s, the `DrawCmd` display list, icons/SVG, PNG, `Proxy` (post messages from threads), window/tray/clipboard/web types. No dependencies. |
| `gui-style` | The `Styled` trait: every styling method (`p`, `gap`, `bg`, `rounded`, `hover(..)`, `transition`, ...). No taffy. |
| `gui-ui` | `App`, `Element`, `div()`/`text()`/`image()`/`icon()`, layout (taffy), reconciliation, paint, hit testing, overlays, toasts, the `Plugin` trait. |
| `gui-widgets` | Ready-made widgets built on the public API (`button`, `slider`, `text_input`, `select`, `menu`, `tabs`, `sortable`, ...) and `theme` (`gui::widgets::theme as t`). |
| `gui-nodes` | Node editor plugin: `Graph`, `Canvas`, `NodeEditor`, `flow` (values, registry, evaluator), `host::Scheduler` (async evaluation bookkeeping), custom node fields. |
| `gui-dock` | Blender-style split workspace: `Workspace` (plain data), `dock(..)` view, corner-drag split/join, tabs, snapshots. |
| `gui-viewport` | Photoshop-style image canvas plugin: pan/zoom, transform gizmo. The host composites the image. |
| `gui-render`, `gui-text`, `gui-runtime`, `gui-platform` | wgpu renderer, GDI text, backend-agnostic runtime, Win32 glue. You rarely touch these; `gui-platform` and `gui-render` do not build their Windows parts on Linux. |
| `examples/*` | `counter` (smallest app), `gallery` (every widget), `dock` (workspace with canvas, nodes, layers), `nodes`, `viewport`, `webipc`, `gpt`, `shaderlab`. **Copy from these.** |
| `tools/` | `gen_built_forwarders.py`, `gen_book_reference.py`, `check_book_links.py`, `screenshots.ps1`, `bridge_test.mjs`. |

## Where to look for what

1. **The book** (`docs/book/src`, mdBook; `mdbook build docs/book`). Start with `SUMMARY.md`.
   - `quick-start.md`, `concepts/elm-loop.md`: the app model.
   - `concepts/layout.md` (units!), `styling.md`, `cascade.md`, `theming.md`, `animation.md`,
     `events.md`, `responsive.md` (long lists), `fonts-icons.md`, `window.md`, `effects.md`.
   - `concepts/node-editor.md`, `docking.md`, `viewport.md`: the three plugins.
   - `widgets/*.md`: one page per widget family, with the options of each. `widgets/custom.md`:
     writing your own widget.
   - `recipes*.md`: web view driving, background threads (`Proxy`).
   - `reference/*.md`: **generated** lists of every `Styled` and `Element` method with its doc.
     Do not edit by hand (see tools).
   - `migration.md`: every breaking change. `MIGRATION.md` (root) is the older positional-API one.
2. **rustdoc**: `cargo doc --workspace --no-deps --open`. Each crate's `lib.rs` has the overview
   (the plugins' crate docs include a worked example); every public item has a doc comment.
3. **Examples** (`examples/`): the quickest way to see a pattern in working code.
4. **`TODO.md`**: what is done, what is open, and what has not been verified on Windows.
5. **Source entry points**: `gui-style/src/lib.rs` (all style methods), `gui-ui/src/element.rs`
   (all `Element` methods), `gui-widgets/src/lib.rs` (the widget list), `gui-core/src/lib.rs`
   (`DrawCmd`, events, `Color`).

## The model in ten lines

```rust
use gui::prelude::*;

struct Counter { n: u32 }
#[derive(Clone)]
enum Msg { Inc }

impl App for Counter {
    type Msg = Msg;
    fn update(&mut self, m: Msg) { match m { Msg::Inc => self.n += 1 } }
    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        div().size(full()).flex_col().p(4.0).gap(2.0)
            .child(text(format!("{}", self.n)))
            .child(button("+", Msg::Inc))
    }
}
fn main() { run("counter", (400, 300), Counter { n: 0 }).unwrap(); }
```

- State lives in the `App`. `view` describes the UI; only `update` mutates state. `Msg: Clone`.
- `div()` is a **row** by default; `.flex_col()` for a column. Children: `.child(..)`, `.children(iter)`.
- Handlers return `Option<Msg>`: `on_click(Msg::X)`, `on_pointer_down(|p| ..)`, `on_key_down(|k| ..)`.
- Elements built in a loop need `.id(..)` so hover/focus/animation state follows them.
- Work on other threads: `Proxy` posts messages back (`recipes-threads.md`, `reference/proxy.md`).

## Units and styling: the usual mistakes

- **Bare numbers in `w/h/p/px/py/gap/m*/rounded/top/left/...` are scale units, 1 unit = 4 px**
  (`p(4.0)` = 16 px). For exact pixels use `px(n)`; `full()` and `frac(f)` for percentages.
  `border`, `text_size` and `shadow_*` are **raw px**.
- Colors: `rgb(0xRRGGBB)`, `Color::hex(..)`, `.with_alpha(a)`, `.lerp(other, t)`. Use the theme
  (`use gui::widgets::theme as t;` then `t::surface()`, `t::text()`, `t::muted()`, `t::accent()`,
  `t::border()`, ...) so your UI follows theme changes.
- States: `.hover(|s| ..)`, `.active(..)`, `.focus(..)`, `.transition(ms)`, `.layout_transition(ms)`
  (glide when layout moves), `.when(cond, |e| ..)`, `.style(|s| ..)`.
- Widgets are `Built<..>`: they take their own settings (`.variant(Variant::Ghost)`,
  `.tone(Tone::Error)`), every `Element` method and the whole `Styled` API. A widget's density is
  `.sized(Size::Sm)` (**not** `.size(..)`, which is `Styled::size(width_height)`).
- Popups, menus, dialogs and tooltips are overlays: `Element::overlay(Overlay::new(el, Placement::..))`
  (see `reference/overlay.md`).

## Custom drawing and plugins

- `Element::paint_with(|rect, out: &mut Vec<DrawCmd>| -> bool)` draws above the element's
  background and below its children (window-space `rect`). Return `true` to be called next frame
  (animation). Draw commands: `Rect`, `Gradient`, `Shadow`, `Image` (axis-aligned **only**, no
  rotation), `Line`, `Text`, `Effect`, `PushClip`/`PopClip`.
- `Element::plug(plugin)` attaches a `Plugin<M>`: a self-contained stateful view with its own
  event handling. The node editor, the viewport and your own canvases use it. Pattern to copy:
  `crates/gui-viewport/src/view.rs` (state in `Rc<RefCell<..>>`, handlers return semantic events
  that become messages through `.on_event(..)`).
- App-owned plain-data components (the dock's `Workspace`, `SortState`) follow another pattern:
  the widget emits `XxxMsg`, the app wraps it in its own `Msg` and calls `state.apply(&msg)` in
  `update`. Copy `gui-dock` or `widgets/sortable.rs`.
- The pointer cursor set is small (`CursorIcon`: Arrow, Text, Pointer, ResizeH, ResizeV,
  NotAllowed).

## The three big components in one paragraph each

- **Docking (`gui::dock`)**: `Workspace` is data you own (tree of areas, tabs, ratios).
  `dock(&ws, Msg::Dock).panel(id, "Title").icon(id, icon).header_end(..).style(DockStyle{..}).body(|panel, area| ..)`.
  Corner drag splits/joins (only direct siblings join; siblings share a tint). `snapshot()`/`restore()`
  save the layout as text. See `concepts/docking.md`, `examples/dock`.
- **Node editor (`gui::nodes`)**: `NodeEditor::new(graph).catalog(..).on_event(..)`, `Graph` of
  `NodeSpec`s with `Socket`s and `Field`s (text, number, button, dropdown, color, image, toggle,
  and `Field::Custom` with your own `CustomWidget`). `flow` adds typed values, a `Registry` of
  node definitions (`NodeDef` or the `NodeImpl` trait) and an inline `Evaluator`; `host::Scheduler`
  is the bookkeeping for evaluating on your own threads (pending, cancel, preview/exact).
  See `concepts/node-editor.md`, `examples/nodes`.
- **Viewport (`gui::viewport`)**: `ImageView::new(w, h)`, give it the composited image and the
  layers' `Xform`s; it draws the checkerboard and the transform gizmo and reports
  `Transforming`/`Committed`. Compositing is the host's. See `concepts/viewport.md`.

## Building and checking

```
cargo check --workspace --all-targets
cargo test -p <crate> --lib                 # per crate: the Windows-only parts do not link elsewhere
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
python3 tools/check_book_links.py           # book links must resolve (use plain backticks, not links, for code)
```

On Linux, `cargo test --workspace` fails to link `gui-platform`/`gui` and the example binaries:
that is expected, not a bug. Renderer and shader code can only be parse-checked there; say so.
Run the apps on Windows: `cargo run -p dock` (or `counter`, `gallery`, `nodes`, `viewport`).

Generated files (run from the repo root, then commit the output):

| After you change... | Run |
|---|---|
| a method on `Element` (`gui-ui/src/element.rs`) | `python3 tools/gen_built_forwarders.py` (regenerates `gui-widgets/src/built_fwd.rs`), then `python3 tools/gen_book_reference.py` |
| a method on `Styled` (`gui-style/src/lib.rs`) | `python3 tools/gen_book_reference.py` |

## Conventions

- `#![warn(missing_docs)]` on the crates: every public item gets a `///` comment. Rustdoc builds
  with `-D warnings`: broken intra-doc links fail the build (link with a full path, e.g.
  `crate::graph::CustomField::get`).
- Prefer principled fixes over hacks; no workarounds that will bite later. Breaking changes are
  allowed, but record each in `docs/book/src/migration.md`.
- Pure logic goes in plain functions/structs with unit tests (geometry, state machines, the dock's
  `corner_intent`, the sortable's `drop_gap`); keep window and GPU code thin around it.
- Do not run `rustfmt` over files you did not write: the repo is not uniformly formatted.
  Format only files that are entirely yours (new modules, new examples).
- Do not edit generated files by hand (`built_fwd.rs`, `docs/book/src/reference/*.md`).
- Never touch `.git`; do not commit `target/`.

## Checklist when you add or change a feature

1. Code with doc comments and unit tests for the logic.
2. A book page or section (`docs/book/src/...`, linked from `SUMMARY.md`), with a short example.
3. `TODO.md`: tick what is done, list the limits and anything **unverified on Windows**.
4. A row in `docs/book/src/migration.md` if anything breaking changed.
5. Run the generators above if `Element` or `Styled` changed.
6. `cargo check --workspace --all-targets`, the crate's tests, rustdoc with `-D warnings`,
   `check_book_links.py`.
7. If an example shows the feature, update it (examples are the main documentation by use).
8. Say in your summary what you could not run (Windows, GPU, shaders).
