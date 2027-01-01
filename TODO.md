# TODO LIST
## WINDOW API
[x] window_size (get/set)
[x] window_position (get/set)
[x] Backdrop (acrylic/opaque)
[x] drag region flag for div (`window_drag()`) + manual min/max/close via `window().minimize()` etc.
[x] topmost (get/set)
[ ] multiple window with ipc bridge connection between parent >< children

## WEBVIEW
[x] expose controller to access webview api (ie. zoom_factor) — `gui::web(name)`
[x] execute_script, ipc comm (`window.ipc`, `WebEvent`) — bridge script is injected by default
[x] user-supplied initialization script (`Element::web_init_script`), `window.ipc` invoke/emit/listen API
[x] origin allow-list for `window.ipc` (`web_allow_origin`, iframes excluded by default), `web_no_context_menu`; page protocol tested in node (`tools/bridge_test.mjs`)
[x] Rust-side check of the sender's origin, devtools, settings, cookies (needs the windows-webview API names)

## UI
[x] Custom font
[x] Custom style: `theme::define(ThemeDef{..})` (colors + metrics), `Styled::apply(&style)`, `theme::define_class/class`
[x] SVG icons: `gui::icon_svg(include_str!(..))`, `ui::icon(..)`, tinted by text color, `register_icon`/`icon_named` bundle, `w::icon_button`, `w::spinner` (lucide-style subset: path/rect/circle/line/poly*, strokes, dashes; no transforms/gradients)
[x] Animation API: `.animate(Animation::spin|pulse|blink|fade_in|new(ms).from(..).to(..))` (opacity, bg, border, text color, icon rotate)
[x] icons: rasterized at the real device scale; SVG transforms, <use>/<defs>, gradient alpha ramps (masks, clip paths, text still skipped)
[x] enter/exit animations for shown/hidden elements (`.enter(..)`, `.exit(..)`, `Animation::slide_in/slide_out`; translate is visual only; dialogs and menus use them)
[x] animation: scale (Keyframe::scale, pop_in/pop_out/grow), exit that holds/collapses layout space (ExitSpace), layout_transition (boxes glide), tweened icon rotation, subtle default motion on every widget
[x] animation: spring easing, automatic sibling layout, start/stop/seek/reverse/speed control from Rust
[x] toast: `gui::toast("..")` / `Toast::new(..).success().detail().action("Undo", Msg).key(..).sticky()` from update; bottom-right stack, themed, timed, hover-pause, click-dismiss, `dismiss_toast(key)`; `Frame.wake_ms` + `Host::request_redraw_after` so a timeout wakes the window without continuous frames (Windows: SetTimer, untested)
[x] animation: allocation-free sampling, `Animation::stagger(i, ms)` (capped), `Element::enter_once` (no replay when a virtual cell scrolls back), `on_click_opt`, `Placement::Aligned(x, y, margin)`
[x] `Action::chain([..])` runs actions in order (e.g. Blur then a message); invalid hotkey specs are skipped with one stderr warning instead of panicking
[x] toast widget (could surface warnings like bad hotkeys, in-app)
[x] `.hover_of("name", |s| ..)` / `.active_of` / `.focus_of` / `.style_of(name, Trigger, ..)`: an element restyles another element by `.name(..)` while its own state holds (child styles its parent); visual properties only
[x] `.group_hover(|s| ..)`: a child restyles while the pointer is over it or any ancestor (hover-revealed card buttons); pointer only, never keyboard
[x] debug: `GUI_DEBUG_BOXES=1` outlines every element in its own colour (layout debugging)
[x] text optically centered: `TextSystem::cap_shift` nudges text so capitals sit mid line box (verify on Windows)
[x] `gui::ui::rect_of(name)`: getBoundingClientRect-like lookup of a named element
[x] color_name (base on daisyui): `theme::color::*()`, `ColorName`, `ButtonKind::Tonal(ColorName)`
    - primary
    - primary-content
    - secondary
    - secondary-content
    - accent
    - accent-content
    - neutral
    - neutral-content
    - base-100
    - base-200
    - base-300
    - base-content
    - info
    - info-content
    - success
    - success-content
    - warning
    - warning-content
    - error
    - error-content

- [x] frameless window system shadow: `window().set_undecorated_shadow(bool)`, `WindowOptions::no_shadow`, re-asserted on activate/restore/composition change
- [x] `TextInput::autofocus(bool)` / `gui::set_focus(name)`; `p()/m()/rounded()` accept `n`, `equal(n)`, tuples
- [x] gallery: shadow toggle (Window), focus demo (Inputs), padding/radius shorthand (Styling)
- [x] custom fonts: gui::font::load/load_file (TTF/OTF, process-private via AddFontMemResourceEx), font_family/font_weight/italic styles (inherited), TextInput.font_family; gallery Fonts page. Not yet: variable fonts, per-run font fallback chains, DirectWrite shaping

- [x] virtualized list/grid: virtual_list / virtual_grid (fixed cells, only visible rows built, 200k cells ~0.1 ms/frame in the offline harness); gallery "Big grid" page (3000 thumbnails + name filter)
- [x] draggable scrollbar thumb on every scroll container (hover widens it; the rest of the edge still clicks through)
- [x] virtual lists: variable row heights (`virtual_list_heights`), cursor follows focus, overlays inside cells (untested on Windows)

## Keyboard & tray (done this round)
- `App::keys()` -> `Keymap` (bind / typing() / repeat()); actions Focus / Press / Nav / Msg / Blur on elements named with `.name(..)`; `Element::hotkey("ctrl+k")`; virtual lists: `active_cell`, `on_cell_active`, `on_cell_activate`.
- Tray: `gui::core::tray()`, `App::tray_event`, `window().set_visible/set_close_hides/quit`.
- Open: native tray menu is not dark-themed; OEM keys assume a US layout (`/` is VK 0xBF); Shell_NotifyIconW code is unverified until run on Windows; keymap scoping per modal/overlay; tray in multi-window.

## Sizes & range slider (done)
- `theme::Size` Xs..Xl, `Metrics.size_scale`, ambient scope `Size::Lg.of(|| ..)` / `w::lg(|| ..)`; text inputs / range sliders take `.size(..)`.
- `range_slider(&RangeValue, on_change)`: handles, fill, pips, float bubbles, pushy, keyboard per handle.
- Open: vertical orientation, draggable range bar (move both handles), clicking a pip to jump, clicking a handle focuses it only if hit-testing reaches the zero-width slot, size scope doesn't reach virtual-list cells (built later).

## Animation round (done)
- `Easing::spring(bounce)`; `.ease(..)` picks the curve of `.transition` / `.layout_transition`.
- `Element::children_transition(ms)`: every direct child glides (curve = the container's `.ease`).
- `animate_manual(name, anim)` / `.anim_name(name)` + `gui::animation(name).start()/restart()/stop()/pause()/resume()`.
- `animation(name).seek(ms) / speed(f) / reverse()`; negative speed plays backwards, finished ones rest at either end.
- `rect_of(name) -> Option<Rect>`: window logical px, scroll applied, last laid-out frame (not the mid-transition draw position).
- Open: layout animation of virtual-list cells (skipped: cells are realized after layout).

## Widget API redesign (out70)
- [x] Built<W,M> builders for every widget; positional arg lists gone; `.disabled()` everywhere
- [x] Cascade: font, text size/color, density (`.density(n)` / `.sized(Size)`), disabled inherit parent→child, child wins
- [x] Components + context (`component`, `Element::provide`, `cx.get::<T>()`), user-space `Widget` trait + `WidgetExt::build`
- [x] One `Tone`/`Variant`; removed button_kind/icon_label_button/separator_v/webview_named/sm()/lg()/Size::of
- [x] `gui::prelude` carries Tone, Variant, Size, Built, Widget, WidgetCx, component and all widget constructors
- [x] Rect helpers (left/top/right/bottom/center/relative_to/inflate/intersects)
- [x] `#![warn(missing_docs)]` per crate, all items documented
- [x] mdBook (docs/book), rustdoc, Pages workflow (.github/workflows/docs.yml), gallery Shots page + tools/screenshots.ps1
- [ ] CI: set the repo variable WINDOWS_RS_REPO (and secret WINDOWS_RS_TOKEN if private) so CI can build the rustdoc (local windows-rs path dependency); without it CI publishes the book only
- [ ] Verify on Windows: gallery visuals after the port (nothing here has been run on a GPU)

## Web views (out72-74)
- [x] `WebView` widget keeps its `WebOptions`; `web_init_script` / `web_allow_origin` / `web_allow_navigation` / `web_no_context_menu` / `web_dev_tools` / `web_options` live on the widget (the first port silently dropped them)
- [x] init scripts: plain source in a function + try (no `eval`, so page CSP can't block them), one registration per script, each carrying the bridge (order-independent)
- [x] examples/gpt: ChatGPT image bridge (script + Rust caller + base64)
- [x] `web(name).add_script(js)` at runtime (runs now and on every later load; compile-checked only on Windows). `remove_script` still open: needs the backend's unregister call
- [x] scrollbar track click: `.scrollbar_track_click(true)` (opt-in so the edge stays clickable). Open: horizontal drag test, avoid the extra hit test per mouse move (reuse the one `refresh_hover` makes)

- [x] plain `text(..)` now inherits `.text_color(..)` from ancestors (it never did; docs said it did)
- [x] `table` fills its parent's width (percentage columns had nothing to divide)

## Windows.Graphics.Capture (out77)
- [x] verified on Windows: compiles, 15 ms vs 40 ms

## Gallery (out80)

- [x] scroll edge effect under bars; background extension under sidebars

## Threads (out84)
- [x] `gui::proxy::<Msg>()` / `Proxy::send`, `send_after`: update app state from worker threads through `update` (gui-core/src/proxy.rs, WM_PROXY in the platform); book recipe "Background work"
- [ ] verify on Windows (message pump path is compile-checked only); async/await executor integration and cancellation tokens if wanted
- [x] reference widgets missing: stepper, search field (clear button), tooltip, notification banner, date picker, color well, half/full sheet, action sheet, sidebar selected pill, toolbar capsule groups
- [x] gallery Window page 'Clear' backdrop (no root background) to show a fully transparent window
- [x] `Visibility::{Visible,Invisible,Hidden}` + `.visibility(..)` on every element/widget (layout, paint, hit-test, focus); transparent windows extend the DWM frame so Opaque+transparent no longer shows black (verify on Windows)
- [x] `slider().range(min,max).step(s)`; range slider: held handle grows + spring follow, `Pips::Stops` (marks only at the stops)
- [x] `Element::tooltip(text)` on every element/widget (0.5 s delay, overlay bubble); slider/range_slider `.default(v)` double-click reset, `.track_height/.track_radius`; held range handle stays centred on the rail
- [x] `w::color_picker` / `color_picker_list` (square, hue strip, palette + recent, N slots); todo: hex text entry, alpha strip, eyedropper
- [x] color picker: hex text box (type/paste moves the pointer), square drawn as two layers for smoother edges
- [x] book: custom widget settings are an extension trait (inherent impl on `Built` is E0116 outside the library); example compiled in crates/gui/tests/custom_widget.rs
- [x] search_field, progress_ring, color_well, nav_bar, action_sheet, sheet, date_picker (widgets/extras.md); open: accessibility fallbacks (Reduce Transparency / Increase Contrast / Reduce Motion), themed text on remaining widgets, remove_script
- [x] `Pips::StopLabels` (removed again: pips are arrows now, never one per step)
- [x] Reduce Motion: scroll offsets snap to their target instead of easing
- [x] `GUI_DEBUG_BOXES=1` now outlines only the hovered element and tags it with `W x H` (replaces the all-elements view)
- [x] book: guides for events/keys/focus, responsive + virtual lists, fonts/icons/images, window/clipboard/tray; generated Reference section (`tools/gen_book_reference.py`, `--check` in CI), `tools/check_book_links.py`
- [x] shader effects (`gui::fx`): WGSL post-process registry, `Effect`, `Element::effect`, `fx::set_screen`, `DrawCmd::Effect`, renderer pass in `gui-render/src/fx.rs` (**GPU side not compiled offline: verify on Windows**; error scope is `push_error_scope(..)` guard + `.pop()` in wgpu 30); gallery Window page has Ripple / Vignette
- [x] fx timed effects: `Effect::duration_ms/color`, `Element::effect_on_click`, `fx::play`, `u.t/progress/dt/frame/color`, Shadertoy `mainImage` mode (**renderer side uncompiled offline**)
- [x] shader studio (`examples/shaderlab`): folder of .wgsl files + watcher (Live Preview), targets Button / TextInput / Card / Canvas / Window, always or on click, `// @param` sliders, API reference panel; `TextInput::highlight` stays in the library
- [x] studio: per-shader saved slider values (kept while the studio runs), compile error shows `line N:`
- [ ] studio: recompile warm-up for on-click effects
- [x] slider and range_slider: `on_change(value, Commit)` (commit = drag released / key step / reset); pips row height was in the wrong unit (huge blank space)
- [x] slider / range_slider performance: pips are clickable arrows (no per-step elements; was ~800 for 0..4096 step 5), O(log n) snapping, no layout transitions while dragging (paint-only scale for the held handle)
- [x] shortcut priority: top layer > focus > rest; a modal shuts out page hotkeys and the keymap (`.global()` opts a bind in); `cx.has_focus(name)`
- [x] range_slider: free drag, Shift snaps to stops; pressing the rail focuses the taken handle (arrow keys work)
- [x] SHADER.md: an LLM brief for writing shaders (API, rules and traps, examples)
- [x] `flex_1()` also sets min_w/min_h 0 (a flex_1 column with a scroll box inside no longer needs min_h(0.0))
- [x] `aspect_ratio`, `no_shrink`, `w_auto`/`h_auto`, `Element::keep_aspect` (an image that keeps its place beside a scrolling list)
- [x] text clamping: `truncate()`, `line_clamp(n)` (ellipsis)
- [x] `Styled::style(|s| ..)` and `Styled::when(cond, |e| ..)`
- [x] `Element::effect_on_change(value, effect)`: play an effect when a value (tab, status) changes
- [x] fx is per window: `fx::play` / `set_screen` act on the calling thread's window; `fx::play_on(name, ..)` / `set_screen_on(name, ..)` from any thread (was one process-wide queue that another window could take)
- [x] expanding a `line_clamp` glides with `layout_transition` (text clipped to the box it has reached; closing is not mirrored)
- [x] keys: a focused text field gets its keys (cursor, editing, Enter) before `.typing()` shortcuts; Enter never reaches a `typing()("enter")` while typing
- [x] `gui::modifiers()` and `Element::on_click_mods(|mods| ..)`
- [ ] fx: per-element shard "explode" effect (captures a rectangle, draws triangle shards); effect parameters animated by the `Animation` system
- [x] color picker: the square's marker no longer jumps to the left edge at black (saturation/value remembered) and is no longer clipped at the corners
- [x] `scroll_direction()` / `scroll_delta()` for virtual-list cell builders (enter animations by scroll direction)
- [x] `Button::soft_opacity(a)`: soft (daisyUI btn-soft) look with a chosen tint strength
- [x] `gui::window().bring_to_front()` (untested on Windows)
- [x] `gui::main_window().bring_to_front()` callable from any thread (`gui::window()` is UI-thread only; the free `gui::bring_to_front()` is gone)
- [x] `window().set_debug_boxes(on)` / `toggle_debug_boxes()` / `debug_boxes()`
- [x] effects: `.effect*` calls replace each other (one slot per element); documented the nesting workaround
- [x] state layers (`hover`/`active`/`focus`/...) take a paint-only `StateStyle`: layout fields are a compile error instead of a silent no-op
- [ ] (maybe) expand-on-hover text / layout in hover: needs relayout on hover change + enter-small/leave-large hysteresis (flicker loop), test on Windows
- [x] `WindowOptions::position` / `center` (start position; clamps a saved spot back onto a screen). `topmost`, `click_through`, `no_activate`, `bottom_center` documented (untested on Windows)
- [x] `gui::main_window().cursor_position()` / `.cursor_in_window()` (any thread; untested on Windows)
- [x] docs: elements made in loops need `.id(..)` for transitions (animation.md)
- [x] multi-window IPC: `gui::proxy_to::<Msg>(window_name)` for windows that share a `Msg` type (windows with different types are reached by `gui::proxy::<ThatType>()`)
- [x] several windows (one `run_with` per thread): `WindowOptions::name`, `gui::window_named(name)` with `bring_to_front`/`set_visible`/`set_position`/... from any thread (untested on Windows)
- [x] window icon: `WindowOptions::icon_png` + `window().set_icon(&WindowIcon)` (small + big HICON at window DPI, alpha-weighted downscale; tray icons use the same scaler); exe-icon how-to in the window chapter. Untested on Windows; `NamedWindow::set_icon` not done
- [x] `.scale_origin(x, y)`: the point `.scale(k)` holds still (default center; (1,1) = bottom-right)
- [x] `Element::click_through(bool)`: the element and its subtree are skipped by hit-testing (pointer, wheel, tooltip go to what is below)
- [x] text fields: undo / redo (ctrl+Z, ctrl+Y / ctrl+shift+Z; word-wise typing steps, persistent history inside `TextField`, 500 steps; `undo/redo/can_undo/can_redo/clear_history`; `set_text` clears it)
- [x] `App::window_focus(bool)` + `gui::window().is_focused()` / `window_named(..).is_focused()` (active = foreground window, not keyboard focus; `WM_ACTIVATE`; untested on Windows)


## Node editor (out179)
- [x] `gui-nodes` (`gui::nodes`): Blender-style node canvas as a plugin: `div().plug(editor.clone())`; self-contained state, callback `on_event`, undo, culled painting; `DrawCmd::Line` (renderer + shader), `Element::{plug, paint_with, on_wheel_capture}`, `gui_core::request_repaint()`; book: concepts/node-editor; example `nodes`
- [ ] verify on Windows: the `Line` shader mode (compile-checked by parse only), wire quality and speed with a few hundred nodes
- [ ] route middle/right mouse to handlers (Blender-style middle pan, context menu); text measurer while painting; embedded widgets in nodes; minimap, frames/groups; optional evaluator trait; serialization

## Node editor fields (out180)
- [x] node fields: text / text area (caret, paste, undo), button, drop-down, color picker (SV square, hue, presets), image; reroute (Shift+click a wire), resizable nodes, mute (M), collapse (H / header arrow), multi-input sockets, drop a wire on a node body; `Event` is `#[non_exhaustive]`; book: concepts/node-editor
- [ ] node fields: text selection, wrapping, IME, blinking caret, hex entry in the color popup, keyboard navigation of the drop-down, field-to-socket links, image fit modes

## Node editor: realm, menus, flow (out181)
- [x] `Element::on_aux_pointer` (middle/right button press, drag, release with capture; `AuxEvent`), `Element::own_keys` (keyboard realm: app hotkeys/keymap/Tab do not run)
- [x] node canvas: middle-drag pan, right-click menus, Shift+A add menu with categories + search, `Catalog`, wire dropped on empty canvas opens it and connects, X/Delete, Shift+D, Ctrl+C/X/V, text selection (Shift+arrows, Ctrl+A/C/X/V, drag, double-click word), popups scale with the zoom, `Field::{Number, Toggle}`
- [x] `gui_nodes::flow`: `DataType`, `Value`, `NodeDef`, `Registry`, `Evaluator` (dirty propagation, mute pass-through, previews), std nodes (Float/Integer/Boolean/String/Color, Math, Clamp, Mix, Image Info/Preview, Rectangle/Circle/Polygon, Gradient)
- [ ] verify on Windows: right/middle button routing, key realm, clipboard text selection, popup scale feel
- [ ] flow: async nodes (file/URL/clipboard sources need a thread), frames, sticky notes, minimap, serialization

## Node editor: numbers, groups, node trait (out182)
- [x] inputs below outputs; Blender-style number widget (arrows, drag, click to type, `Socket::int`); Ctrl+Z/Ctrl+Y inside text and number edits (`Event::ValueActivated` removed)
- [x] flow: `NodeImpl` trait + `Registry::register`, `PortDef::new`, manual nodes (Run button, `Evaluator::{press, is_stale}`), `flow::thumbnail` (256 px) + `NodeDef::thumbnail`, Text Area node
- [x] node groups: Ctrl+G / Ctrl+Alt+G / Tab, Group Input/Output with the empty interface socket, nested evaluators (`apply_at`, `sync_previews_at`), `Canvas::{enter, exit, path, root, with_root}`
- [ ] groups: removing / reordering / renaming interface sockets, default values on group inputs, group-level undo merging, node-group assets
- [ ] verify on Windows: number widget arrows (U+2039/203A glyphs in the UI font), thumbnails speed with large images, group breadcrumb

## Docking (out182)
- [x] `gui-dock` (`gui::dock`): `Workspace` (split tree, tabs, close/merge, collapse, maximize, text snapshot/restore, `layout`), `dock(..)` view with draggable borders, tabs and a per-area menu; example `dock`; book: concepts/docking
- [x] dock: corner-drag split (new half on the swept side) and join (with the sibling area), live preview (out184)
- [ ] dock: join with a neighbor that is not the direct sibling (aligned edges), swap areas by dragging, a crosshair cursor, Esc to cancel a corner drag, drag a tab to another area or out into a floating window, per-area header slots for the app (tools, search), minimum sizes per panel, panel-level collapse (accordion) helpers
- [ ] verify on Windows: border drag speed and cursor, header menu, nested areas with the node editor inside

## Image viewport (out184)
- [x] `gui-viewport` (`gui::viewport`): `ImageView` plugin, `Viewport` state (pan, zoom about pointer, fit, 1:1, checkerboard), transform gizmo (move, 8 scale handles, rotate, Shift/Alt, snapping to the canvas, nudge, Esc cancel), `Transforming`/`Committed` events; example `viewport`; book: concepts/viewport
- [ ] viewport: cursor icons over handles (needs diagonal resize cursors in `CursorIcon`), multi-selection transform, guides/rulers, pixel grid at high zoom, a rotated `DrawCmd::Image` (or a textured quad) so layers can be drawn without the host compositing
- [ ] verify on Windows: checkerboard cost at high zoom, handle hit size on high-DPI, wheel zoom feel

## Sortable list and dock tints (out186)
- [x] `sortable` / `SortState` / `SortMsg` (gui-widgets): drag-to-reorder container for any items, grip or whole-item, vertical or horizontal, drop line; book: widgets/sortable; used by the dock example's Outliner
- [x] dock: joinable sibling areas share a tint (`Workspace::sibling_pairs`)
- [x] sortable: items glide apart and a ghost follows the pointer (out187)
- [x] sortable: `.grip(|i| ..)`, `.item_with(|h| ..)` + `DragHandle::attach` for custom handles; fixed horizontal lists comparing y instead of x (out193)
- [ ] sortable: drag between lists, auto-scroll
- [ ] verify on Windows: the sortable's hole/glide (layout_transition with margins) and ghost overlay under the pointer; grip glyph U+283F in the UI font, drop line position, dock tint contrast in both themes

## Custom node fields (out189)
- [x] `Field::Custom` + `CustomWidget` (paint, pointer with phases), data in the graph so undo/copy work, `Event::Custom`, `ctx.custom::<T>(i)`, Esc restores; book: node-editor "Custom widgets in nodes"
- [ ] custom fields: hover callback, keyboard focus and keys, popups, a cursor icon per field

## Host evaluator (out190)
- [x] `host::Scheduler`: jobs in dependency order, generations (stale results ignored), cancel, retry, failure blocks downstream, preview/exact quality with `refine`, manual nodes, progress, muted pass-through; `Status` marks on nodes (`Canvas::set_status(es)`); book: node-editor "Evaluating on the app's side"
- [ ] scheduler: groups (evaluate inside), per-node priority (visible/selected first), a cache keyed by (node, inputs, quality), a `Send` payload type so jobs can cross threads without conversion
- [ ] verify on Windows: the status marks (ring/dot/strip) at several zooms

## Dock customization, canvas in the dock example, AGENTS.md (out191)
- [x] dock: `DockStyle` (colors, pair tints), per-panel icons, `header_end` slot; the dock example now has the viewport canvas, an inspector and a sortable layer list
- [x] `AGENTS.md`: guide for LLMs and contributors
- [ ] dock: header height and border thickness as style options, a customizable area menu, tab shape/close-button options

## Web view keyboard (out194)
- [x] pages report ctrl/alt/F-key shortcuts (`WebEvent::Key`); the runtime runs them through the app's `Keymap`, so shortcuts work while a web view has the keyboard
- [x] `window().focus()` (`WindowControl::focus`); `Action::focus` / `set_focus` take the keyboard back from a web view
- [ ] a way for an app to swallow a key in the page (today the page keeps every key too)
- [ ] verify on Windows: Ctrl+Tab / Ctrl+T are not eaten by WebView2 itself before the page script sees them

## Built-in syntax highlighting
- [x] `gui::widgets::highlight`: built-in tokenizers for WGSL, JSON and JavaScript/TypeScript plus a general-purpose keyword-list one; `Palette::{dark,light,from_theme}` and `.highlighter(lang)` feed `Built::highlight`; unit tests (keywords, types, strings, templates, numbers, comments, JSON keys, char boundaries); book: widgets/text-fields.md
- [ ] verify on Windows: how the colors read in a real `text_area` (the tokenizers themselves are unit tested)
- [ ] limits: JS regex literals are not recognized; template `` interpolations are colored as part of the string; the whole text is re-tokenized on every view
