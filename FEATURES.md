# GUI Feature Requirements for CompNode Adoption

> **Purpose:** This document is the target feature list for adapting this GUI workspace so CompNode can replace its egui/eframe frontend with it.
>
> It is written as an implementation brief for an LLM or human contributor. Work through the P0 items first. Do not rewrite working subsystems merely to match CompNode's current internal names.

## How to use this document

For each feature:

1. Check whether it already exists in this workspace.
2. If it exists, verify it on Windows and add/extend a focused example or test.
3. If it is partial, complete the missing acceptance criteria below.
4. If it is missing, implement it in the smallest suitable crate.
5. Update this file only when the acceptance criteria actually pass.

Status markers:

- **Done** — implemented and verified.
- **Partial** — some implementation exists, but CompNode-facing requirements remain.
- **Missing** — not implemented yet.
- **Verify** — implemented according to docs/tests, but still needs Windows/manual verification.

Priorities:

- **P0** — required before CompNode can credibly replace egui/eframe.
- **P1** — required for feature parity after the first usable CompNode shell.
- **P2** — nice to have or only needed for advanced parity.

---

## 1. Product goal

Support a Windows-first desktop creative application with:

- a custom, frameless main window;
- docking/split workspaces;
- a high-performance node-graph editor;
- an image canvas/viewport with layers, gizmos, and previews;
- inspector panels with rich parameter widgets;
- painter and mask editor windows/panels;
- texture/smart-object library browsers;
- native file dialogs, clipboard, drag-and-drop, and webview/IPC;
- background jobs whose results return to the UI thread safely;
- wgpu compute interoperability for image operations.

The GUI crate itself must remain reusable. CompNode-specific node definitions, image operations, project formats, and model logic must not be hard-coded into the generic GUI crates.

---

## 2. Non-goals

- Do not port CompNode's project/session file format into the GUI crate.
- Do not make the GUI crate depend on `rembg-core`, `compnode-core`, `compnode-ui`, or `compnode-editor`.
- Do not require every widget to be rebuilt through the declarative view tree when a plugin/custom canvas needs direct pointer handling.
- Do not break existing examples for the sake of CompNode compatibility.
- Do not add a second evaluator inside `gui-nodes` if an application-provided evaluator trait can own execution.

---

## 3. Core application and windowing

### 3.1 Application lifecycle — Partial / Verify

Required:

- [ ] `App::update` / `App::view` lifecycle remains stable and documented.
- [ ] Worker threads can send typed messages through `Proxy` without accessing UI state directly.
- [ ] Delayed messages / timers wake the window only when needed.
- [ ] Cancellation tokens or an equivalent mechanism can abandon stale background work.
- [ ] Redraw requests are coalesced; idle applications do not repaint continuously.
- [ ] Panic/error reporting from background work can be surfaced as a normal UI message instead of only stderr.

Acceptance:

- A background image-processing example can start work, show pending state, cancel it, and apply the result without blocking pointer interaction.

### 3.2 Main window — Partial / Verify

Required:

- [ ] Frameless/undecorated window with custom drag region.
- [ ] Minimize, maximize/restore, close, fullscreen.
- [ ] Resize from edges/corners with appropriate cursors.
- [ ] Correct behavior while maximized and on multiple monitors.
- [ ] DPI/per-monitor awareness and logical-to-physical coordinate conversion.
- [ ] Window icon, title, position/size persistence hooks.
- [ ] Focus/activate/deactivate events.
- [ ] Optional system backdrop (mica/acrylic) without breaking custom rendering.

Acceptance:

- Maximizing, restoring, moving between monitors with different DPI scales, and resizing by every edge/corner work without distorted text or hit targets.

### 3.3 Multiple windows and child windows — Partial / Verify

Required:

- [ ] Multiple named windows can be created and addressed by name.
- [ ] Windows can be shown, hidden, focused, moved, resized, and closed from application code.
- [ ] Inter-window messages can be sent by named window or message type.
- [ ] Child/editor windows can request repaint independently.
- [ ] Window-close behavior can be intercepted when there are unsaved changes.

Acceptance:

- CompNode-style painter and mask windows can open beside the main window, receive their own events, and return results through typed messages.

### 3.4 Native host services — Partial / Missing

Required:

- [ ] Native Open File dialog.
- [ ] Native Save File dialog.
- [ ] Native folder picker.
- [ ] Clipboard text read/write.
- [ ] Clipboard image read/write where Windows supports it.
- [ ] External file drag-and-drop into a window/element.
- [ ] Dragging internal items between panels with a visible drop indicator.
- [ ] Cursor shapes for resize, pan, rotate, eyedropper, brush, lasso, and link/drag operations.
- [ ] System notifications or in-app toast API for completed/cancelled background jobs.

Acceptance:

- Dragging image files onto the canvas adds them; dragging a library thumbnail onto an image node or canvas layer replaces/adds correctly.

---

## 4. Layout, docking, and workspace shells

### 4.1 Basic layout — Done / Verify

Existing foundation includes flex layout via taffy, spacing, sizing, scroll containers, and virtualized lists/grids.

Still verify:

- [ ] Nested scroll regions do not steal wheel events incorrectly.
- [ ] Splitter/divider widgets are directly resizable by dragging.
- [ ] Minimum sizes are respected without layout feedback loops.
- [ ] Hover/press states do not cause relayout flicker.

### 4.2 Docking and split workspaces — Missing

CompNode uses a Blender-style split-area workspace. The GUI crate needs a reusable equivalent.

Required:

- [ ] Horizontal and vertical splits.
- [ ] Draggable splitter handles.
- [ ] Tabs within an area/panel.
- [ ] Panels can be assigned to areas by type/id.
- [ ] Areas can be closed, split, merged, and restored.
- [ ] Layout can be serialized to a plain snapshot and restored later.
- [ ] Collapsed panels and minimum panel sizes.
- [ ] Keyboard focus remains predictable after area changes.

Proposed API shape (adapt to existing conventions; do not treat the names as mandatory):

```rust
pub struct Workspace<Msg> { /* opaque */ }

impl<Msg> Workspace<Msg> {
    pub fn new(root: WorkspaceNode) -> Self;
    pub fn snapshot(&self) -> WorkspaceSnapshot;
    pub fn restore(&mut self, snapshot: WorkspaceSnapshot);
}
```

Acceptance:

- A demo shell can reproduce: canvas center, inspector right, library left/bottom, preview/output panel, and a floating painter/mask window.

### 4.3 Panels, toolbars, and titlebars — Partial

Required:

- [ ] Custom titlebar with app menu, document title, status/device indicator, and window controls.
- [ ] Toolbar groups with icon buttons, separators, overflow handling, and tooltips.
- [ ] Status bar with busy spinner, cancellable operation text, and device/backend indicator.
- [ ] Panel headers with collapse, close, pin, and settings actions.

---

## 5. Rendering, canvas, and GPU interoperability

### 5.1 Renderer fundamentals — Partial / Verify

Required:

- [ ] Rounded rectangles, borders, gradients, shadows, clipping/scissors.
- [ ] Paths: lines, polylines, beziers, polygons, dashed strokes.
- [ ] Images with nearest/linear filtering and aspect-fit/contain/cover modes.
- [ ] Texture creation, update, resize, and disposal.
- [ ] Custom paint callbacks/plugins that receive the current clip/rect and emit draw commands.
- [ ] Efficient hit-testing for custom painted surfaces.

Acceptance:

- A custom canvas can draw at device scale without blurry text or off-by-one clipping at fractional DPI.

### 5.2 Image textures — Partial / Missing

Required:

- [ ] Upload RGBA8 images to GPU textures.
- [ ] Replace/update an existing texture without reallocating when dimensions are unchanged.
- [ ] Create resized/mipmapped versions for previews.
- [ ] Checkerboard/transparent background compositing.
- [ ] Premultiplied vs straight-alpha handling must be explicit.
- [ ] Color-space designation: sRGB, linear, or identity/no conversion.
- [ ] Texture handles usable from both retained widgets and custom plugins.

Acceptance:

- A 4K image preview updates interactively while a slider changes, without recreating the entire UI or leaking GPU textures.

### 5.3 Custom canvas/plugin surface — Partial

Required:

- [ ] Plugins can own mutable state without forcing the whole app view to rebuild on every pointer event.
- [ ] Plugins receive pointer, wheel, keyboard, focus, resize, and cancellation events.
- [ ] Plugins can request repaint only for their rect.
- [ ] Plugins can expose named hit regions for accessibility/testing where practical.
- [ ] Nested custom surfaces clip correctly inside scroll/split panels.

### 5.4 wgpu sharing with application compute — Missing / Design required

CompNode has wgpu compute shaders for blur, raw filter/curves/color operations, and compositing. The GUI renderer must not force a second incompatible device if interoperation is practical.

Required investigations and, where feasible, APIs for:

- [ ] Sharing the GUI renderer's wgpu `Instance`, `Adapter`, `Device`, and `Queue` with application compute code.
- [ ] Registering an application-owned texture/buffer with the renderer.
- [ ] Rendering an offscreen compute result without a CPU readback where possible.
- [ ] Falling back to CPU readback when sharing is unavailable.
- [ ] Reporting adapter identity, backend, limits, and fallback reason to the app.

Acceptance:

- One demo performs a wgpu compute blur/filter and displays the result in a custom canvas through the shared device, with no full-image CPU readback in the fast path.

If sharing is not feasible, document the limitation and provide a clean texture-upload fallback.

### 5.5 Rendering performance — Verify

Required:

- [ ] No full-window repaint merely because a small plugin changed.
- [ ] Virtualized lists/grids remain usable with thousands of thumbnails.
- [ ] Node canvas performs acceptably with several hundred visible nodes/wires.
- [ ] Frame-time diagnostics can be enabled without recompiling.

Acceptance:

- Run a nodes stress demo at 500+ nodes and a library demo at several thousand thumbnails; record frame time and confirm pointer interaction remains responsive.

---

## 6. Text, fonts, and input

### 6.1 Text system — Partial / Verify

Required:

- [ ] Custom TTF/OTF loading.
- [ ] Font weight/style selection.
- [ ] Text measurement API available to custom painters/plugins, not only retained text widgets.
- [ ] Wrapping, truncation/ellipsis, alignment, line height, and multi-line layout.
- [ ] Unicode shaping and fallback for symbols/icons where practical.
- [ ] Right-to-left behavior documented, even if not fully supported initially.

Acceptance:

- The node painter can measure the same strings used for rendering and size nodes/fields dynamically without overlap.

### 6.2 Text input — Partial

Required:

- [ ] Single-line and multi-line editing.
- [ ] Caret rendering/blinking.
- [ ] Selection by keyboard and pointer.
- [ ] Word selection, Home/End, Ctrl+A/C/X/V.
- [ ] Undo/redo.
- [ ] IME support for composed text.
- [ ] Number-field mode with validation and commit/cancel semantics.

Acceptance:

- Text fields inside nodes behave like desktop text fields under keyboard, mouse, IME, paste, and focus loss.

### 6.3 Keyboard and focus — Partial / Verify

Required:

- [ ] Focus scoping for plugins/canvases so app hotkeys do not fire while typing or interacting with a modal editor.
- [ ] Named focus lookup and programmatic focus.
- [ ] Tab order that can be customized by hosts.
- [ ] Escape cancels transient drags, menus, and text edits predictably.
- [ ] Keyboard shortcuts can be disabled contextually by modal/popups.

### 6.4 Pointer and wheel — Partial / Verify

Required:

- [ ] Left/middle/right pointer press, drag, release, capture, cancel.
- [ ] Double/triple click where meaningful.
- [ ] Wheel and precise/trackpad scrolling with modifier variants.
- [ ] Zoom gestures/events where the platform provides them.
- [ ] Pointer capture must survive leaving the element bounds during drags.

---

## 7. Widgets needed by CompNode

Existing widget coverage is broad. The following are the gaps or verification items that matter most.

### 7.1 General controls — Partial / Verify

Required and verify:

- [ ] Button, icon button, toggle, checkbox, radio, segmented control.
- [ ] Slider and range slider with keyboard support and commit-on-release events.
- [ ] Numeric field with range, step, scrubbing, typed entry, and undo integration.
- [ ] Dropdown/select with keyboard navigation, search/filter, and popup positioning.
- [ ] Text field and text area.
- [ ] Color well and color picker:
  - [ ] HSV/RGB editing
  - [ ] hex entry
  - [ ] alpha editing
  - [ ] recent colors
  - [ ] eyedropper if platform support is practical
- [ ] Progress, spinner, badge, toast/banner for background-job status.
- [ ] Tabs, accordion/disclosure, tree/list, table where useful.

### 7.2 Creative-editor widgets — Missing / Partial

Required for CompNode parity:

- [ ] **Curve editor**: points, handles, interpolation, zoom/pan, keyboard nudging, reset.
- [ ] **Gradient editor**: stops, interpolation/color-space choice, drag/add/remove stops.
- [ ] **Knob/dial** or an equivalent compact rotary/drag control where used by existing node designs.
- [ ] **Layer list**: reorder by drag, visibility, opacity, blend mode, group headers, selection.
- [ ] **Image viewport**: pan/zoom, fit, checkerboard, rulers/guides if practical, overlay drawing.
- [ ] **Gizmo handles**: move/scale/rotate handles with pointer capture and snapping.
- [ ] **Pen/path editor primitives**: anchors, handles, segment insertion/deletion, hit-testing.
- [ ] **Brush controls**: size, hardness, opacity/flow, spacing preview.
- [ ] **Histogram/scope view** if CompNode adopts it later; P2.

Acceptance:

- Each widget exposes value-change and commit events separately; dragging does not commit undo steps until release unless the host explicitly chooses live commits.

### 7.3 Virtualized media browsers — Partial / Verify

Required:

- [ ] Virtual grid/list with variable row heights where needed.
- [ ] Keyword filtering without rebuilding every cell model.
- [ ] Thumbnail placeholders while decoding.
- [ ] Drag source support from cells.
- [ ] Keyboard navigation and active-cell activation.
- [ ] Multi-selection if the host library requires it.

---

## 8. Overlays, menus, dialogs, and popups

### 8.1 Menus and context menus — Partial / Verify

Required:

- [ ] Application menu bar.
- [ ] Context menus at pointer position.
- [ ] Submenus, disabled items, checkable items, shortcuts, icons.
- [ ] Keyboard navigation and Escape behavior.
- [ ] Menu dismissal on outside click, focus loss, and window deactivation.
- [ ] Popup anchoring that stays within the window on small screens.

### 8.2 Dialogs and modal surfaces — Partial

Required:

- [ ] Modal dialog that blocks the parent window but not background completion messages.
- [ ] Non-modal floating windows/panels.
- [ ] Settings-style form dialog.
- [ ] Confirmation dialog for destructive close operations.
- [ ] Toasts/banners that do not steal focus.

### 8.3 Popovers and pickers — Partial

Required:

- [ ] Dropdown/color-picker popovers anchored to fields.
- [ ] Add-node searchable menu with categories.
- [ ] Popup scaling/positioning inside zoomed canvases.
- [ ] Focus return to the invoking element after dismissal.

---

## 9. Node-graph widget (`gui-nodes`)

This is the critical missing/partial subsystem for CompNode adoption. Treat the existing `gui-nodes` implementation as the starting point; do not discard it without a parity inventory.

### 9.1 Graph data model — Partial

Required:

- [ ] Stable node IDs that survive save/load and undo/redo.
- [ ] Typed input/output sockets with names and types.
- [ ] Type compatibility rules supplied by the host (`same_or_any` is not enough for CompNode).
- [ ] Multi-input sockets and multi-output nodes.
- [ ] Link replacement semantics when connecting to an occupied single socket.
- [ ] Cycle detection and clear user-facing errors.
- [ ] Reroute nodes/wires.
- [ ] Node groups/frames as data, not only visual backgrounds.
- [ ] Optional sticky notes/annotations.
- [ ] Node kind/schema registry separate from graph instances.
- [ ] Serialization/deserialization with schema versioning.

Acceptance:

- A graph can be saved, loaded, undone, redone, and reloaded without losing ids, fields, links, view state, groups, or socket defaults.

### 9.2 Canvas interaction — Partial / Verify on Windows

Required:

- [ ] Pan by middle-drag, space-drag, and/or scroll.
- [ ] Zoom by wheel and keyboard.
- [ ] Frame all / frame selection.
- [ ] Rubber-band and click selection; consumed-area vs additive selection.
- [ ] Drag nodes with optional grid snapping.
- [ ] Click/drag wires; drop on socket, node body, or empty canvas.
- [ ] Right-click context menus.
- [ ] Shift+A or equivalent add-node menu with categories and search.
- [ ] Delete, duplicate, copy/cut/paste, mute, collapse.
- [ ] Undo/redo with coalescing for drags and text edits.
- [ ] Resize nodes from corners/edges.
- [ ] Minimap with viewport rectangle and click/drag navigation.

Acceptance:

- All interactions work on Windows with left/middle/right buttons, wheel zoom, keyboard focus, and pointer capture outside the canvas.

### 9.3 Node rendering — Partial

Required:

- [ ] Header, title, subtitle/category, badges, status/error/pending indicators.
- [ ] Socket labels aligned to actual socket positions used for hit-testing.
- [ ] Dynamic content height based on fields, previews, and text measurement.
- [ ] Collapsed and muted states.
- [ ] Selected/hovered/active/disabled styling from theme.
- [ ] Preview area for images and other host-supplied thumbnails.
- [ ] Footer/action area for host buttons such as Run, Edit Mask, Reload, Fetch.
- [ ] Wire rendering with bezier curves, hover highlight, selected state, and invalid-target feedback.
- [ ] Culling for off-screen nodes/wires.
- [ ] Minimap rendering.

Acceptance:

- A 500-node graph pans/zooms/drag interactions without laying out or painting the entire graph every frame.

### 9.4 Node fields and embedded controls — Partial / Missing

Required field types:

- [ ] Number (slider + typed entry)
- [ ] Integer
- [ ] Toggle/checkbox
- [ ] Text and multi-line text
- [ ] Dropdown/select
- [ ] Color picker/color well
- [ ] Button
- [ ] Image preview
- [ ] Curve editor
- [ ] Gradient editor
- [ ] Range values
- [ ] Host-custom fields/widgets

Additional field requirements:

- [ ] Field-to-socket linking where a control can also accept a wire.
- [ ] Live change vs commit distinction for undo and evaluation.
- [ ] Keyboard navigation between fields.
- [ ] Text selection, wrapping, IME, blinking caret, hex color entry.
- [ ] Image fit modes: fill, contain, cover, actual size.
- [ ] Embedded real widgets must receive pointer/keyboard events without the canvas stealing them.

### 9.5 Evaluator integration — Missing / Major redesign required

The current `gui-nodes::flow` evaluator is synchronous and concrete. CompNode requires an application-owned execution model.

Required abstraction:

```rust
pub trait NodeEvaluator {
    fn evaluate(&mut self, request: EvaluationRequest) -> EvaluationHandle;
    fn poll(&mut self, handle: EvaluationHandle) -> Poll<EvaluationResult>;
    fn cancel(&mut self, handle: EvaluationHandle);
}

pub struct EvaluationRequest<'a> {
    pub graph: &'a Graph,
    pub dirty: &'a [NodeId],
    pub scale: u32,
    pub exact: bool,
}
```

The exact API may differ, but it must support:

- [ ] Host-defined node implementations, not only closures returning `Result<(), String>`.
- [ ] Opaque payloads beyond a fixed `Value` enum, including images and host handles.
- [ ] Multi-output results.
- [ ] Pending/async nodes without blocking pan/zoom/drag.
- [ ] Cancellation of superseded work.
- [ ] Per-node pending, error, and upstream-error propagation.
- [ ] Muted-node pass-through.
- [ ] Reroute pass-through.
- [ ] Preview-scale evaluation and exact/full-resolution evaluation.
- [ ] Layer/group-aware nodes where the host needs them.
- [ ] Deterministic dirty propagation and cached outputs.

Acceptance:

- A demo node performs background work for at least 300 ms; the canvas remains interactive, cancellation works, and downstream nodes show pending then result/error states.

### 9.6 Node catalog and definitions — Partial

Required:

- [ ] Categories and nested search.
- [ ] Keywords/aliases.
- [ ] Creation defaults for sockets and fields.
- [ ] Header color/icon.
- [ ] Version/schema identifier per node kind.
- [ ] Host can register definitions after startup and refresh catalogs safely.

### 9.7 Serialization and project compatibility — Missing

Required:

- [ ] Versioned graph serialization.
- [ ] Node kind, fields, socket defaults/links, position/size, collapsed/muted, groups/frames, selection, and view transform.
- [ ] Lossless round-trip for unknown/custom host fields where practical.
- [ ] Migration/error reporting for unsupported future versions.
- [ ] A converter boundary for importing CompNode's existing project format; converter belongs in the CompNode adapter crate, not in `gui-nodes`.

---

## 10. Image canvas, painter, and mask surfaces

These are application-level surfaces, but the GUI crate must provide primitives that make them practical.

### 10.1 Image viewport — Missing / Partial

Required:

- [ ] Pan/zoom/fit/100% controls.
- [ ] Checkerboard background.
- [ ] Image layer compositing supplied by the host.
- [ ] Overlay vector drawing in image coordinates.
- [ ] Pointer coordinates mapped between window, canvas, and image space.
- [ ] Optional rulers/grid/snap guides.

### 10.2 Drawing tools — Missing / Partial

Required primitives:

- [ ] Brush dab/stroke overlay rendering.
- [ ] Lasso/polygon hit-testing display.
- [ ] Pen anchors/handles and segment editing.
- [ ] Transform gizmos: move, scale, rotate, crop.
- [ ] Selection marquee and region outlines.
- [ ] Cursor preview for brush size/hardness.

Acceptance:

- A minimal painter demo can draw strokes on an image, show selection outlines, transform a layer, and return the edited image to the host.

---

## 11. Webview integration

### 11.1 WebView widget — Partial / Verify

Required:

- [ ] Embedded webview element with resize and focus handling.
- [ ] JavaScript execution.
- [ ] Rust↔JS typed message bridge (`window.ipc` or equivalent).
- [ ] Origin allow-list and navigation restrictions.
- [ ] Image/file transfer helpers used by GPT-style nodes.
- [ ] DevTools toggle for development.
- [ ] Native timeout/cancellation independent of page JavaScript.

Acceptance:

- A GPT-style demo can send text/image input, show pending state, cancel or time out, and receive a result through a typed Rust message.

---

## 12. Theming, icons, and accessibility

### 12.1 Theme system — Partial / Verify

Required:

- [ ] Named themes with color, typography, spacing, radius, border, and state tokens.
- [ ] Theme switching at runtime without losing widget state.
- [ ] Density/size variants.
- [ ] Focus-visible, hover, pressed, disabled, selected, error, warning, and success states.
- [ ] Custom canvas/plugin styling follows the active theme.

### 12.2 Icons — Partial

Required:

- [ ] Icon font and/or SVG icons.
- [ ] Device-pixel-aware rasterization or vector rendering.
- [ ] Tinting by semantic color.
- [ ] Icon-only buttons with tooltips/accessible names.

### 12.3 Accessibility — P1/P2

Required before claiming broad desktop readiness:

- [ ] Keyboard-only operation for core flows.
- [ ] Visible focus indication.
- [ ] Reduced-motion support.
- [ ] High-contrast/reduced-transparency fallbacks where platform APIs permit.
- [ ] Screen-reader names/roles for standard widgets where practical.

---

## 13. Diagnostics, testing, and developer experience

### 13.1 Diagnostics — Partial

Required:

- [ ] Frame-time profiler or hooks compatible with the GUI runtime.
- [ ] Layout debug overlay (`GUI_DEBUG_BOXES` equivalent).
- [ ] Named-element rect lookup for tests/debugging.
- [ ] Clear errors for unsupported adapters, shader compilation, missing fonts, and failed texture upload.
- [ ] Optional wgpu timestamp queries for custom canvas/compute demos.

### 13.2 Automated tests — Required

Add or extend tests for:

- [ ] Layout invariants for split/dock snapshots.
- [ ] Text measurement and wrapping.
- [ ] Node graph link/cycle/undo/redo/serialization.
- [ ] Evaluator dirty propagation, pending, cancellation, and upstream errors.
- [ ] Texture update/resize.
- [ ] Keyboard/focus behavior for fields and popups.
- [ ] Virtual list/grid with large item counts.

### 13.3 Examples — Required

Maintain runnable examples for:

- [ ] Counter / basic widgets.
- [ ] Gallery of all widgets.
- [ ] Node editor with host-defined async node.
- [ ] Image viewport with pan/zoom/gizmo.
- [ ] Docked application shell.
- [ ] Webview/IPC.
- [ ] GPU compute texture displayed in a custom canvas.

Each example must build and run on Windows.

### 13.4 Documentation — Required

- [ ] Book chapter: application model, plugins/custom canvas, node editor, text/input, docking, textures, background work.
- [ ] API docs for every public type introduced for CompNode.
- [ ] Migration guide from egui concepts to this toolkit where terminology differs.
- [ ] Known limitations list kept in `TODO.md` and linked from the book.

---

## 14. Adapter contract for CompNode

A future `compnode-gui` adapter should be able to implement the following without forking the GUI crate:

| CompNode need | GUI capability required |
| --- | --- |
| Custom titlebar and menus | Frameless window, drag region, menu bar, window controls |
| Split workspace | Dock/split layout with tabs and snapshots |
| Node graph canvas | `gui-nodes` plugin with host evaluator trait |
| Node inspector | Widget set plus curve/gradient/layer controls |
| Image canvas | Texture viewport, overlays, gizmos, pointer mapping |
| Painter/mask windows | Multiple windows, custom canvas, keyboard realm |
| Library browser | Virtual grid/list, thumbnails, drag sources |
| AI/GPU jobs | Proxy messages, cancellation, pending/status, GPU sharing |
| GPT/web node | WebView widget and typed IPC |
| File/image ingest | Native dialogs, clipboard, external drag-and-drop |
| Settings/project windows | Modal/non-modal dialogs, focus management, text fields |

If an adapter needs private GUI internals for any row above, treat that as a GUI-crate gap and add a public, documented hook instead of exposing internals ad hoc.

---

## 15. Implementation order

### Milestone A — Windows verification baseline

- Verify gallery, counter, nodes, and webipc examples on Windows.
- Verify line rendering, aux pointer routing, keyboard realm, clipboard text selection, popup scaling, and DPI behavior.
- Fix compile/runtime issues found; record results in `TODO.md`.

### Milestone B — Node graph parity core

- Serialization.
- Host evaluator trait with pending/cancelled/async support.
- Dynamic text measurement and node sizing.
- Embedded fields/widgets and field-to-socket links.
- Minimap.
- Frames/groups.

### Milestone C — App shell primitives

- Dock/split workspace with tabs and snapshots.
- Texture upload/update API.
- Image viewport and gizmo primitives.
- Native dialogs/clipboard/drag-drop completion.
- Curve/gradient/layer-list widgets.

### Milestone D — GPU interop

- Decide and document shared-device strategy.
- Demo a compute shader result displayed without CPU readback, or provide the best supported fallback.
- Add adapter/limit reporting.

### Milestone E — CompNode adapter prototype

Build a throwaway CompNode shell using only public GUI APIs:

- titlebar + menus;
- docked node canvas;
- inspector with representative widgets;
- image source → simple filter → preview;
- one async AI-like node with pending/cancel;
- save/load graph round-trip.

Only after this prototype works should the production CompNode app migrate.

---

## 16. Definition of done for this feature list

CompNode can replace egui/eframe when all P0 items above are either:

- implemented and verified on Windows, or
- represented by a documented public hook that the CompNode adapter can use without forking `gui`, `gui-ui`, `gui-render`, `gui-platform`, or `gui-nodes`.

The migration is not done merely because the node demo compiles. It is done when a real CompNode graph can be opened, edited, evaluated asynchronously, previewed, saved, reloaded, and exported through the new GUI stack.
