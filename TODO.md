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
[x] hyperglass round 1 (in-app glass): `.glass()` / `.glass_with(Glass::pane().frost(..).tint(..).refraction(..).saturation(..).shadow(..))`, `.lens()`, `gui::ui::backdrop_luma(name)`. gui-render/src/glass.{rs,wgsl}; WGSL checked in Chromium WebGPU, Rust side unverified (Windows).
[x] hyperglass round 2: `WindowOptions{desktop_glass:true}` / `window().set_desktop_glass(on)` + `Glass::pane().desktop()` / `Glass::lens().desktop()`; one GDI snapshot of the whole desktop on activation (+ optional `desktop_refresh_ms`); moving/resizing only moves the crop (gui-platform/src/desktop.rs); `Glass::fill_window()` leaves corners to Windows, window excluded from capture; example `hyperglass` (verify on Windows)
[x] toast: `gui::toast("..")` / `Toast::new(..).success().detail().action("Undo", Msg).key(..).sticky()` from update; bottom-right stack, themed, timed, hover-pause, click-dismiss, `dismiss_toast(key)`; `Frame.wake_ms` + `Host::request_redraw_after` so a timeout wakes the window without continuous frames (Windows: SetTimer, untested)
[x] animation: allocation-free sampling, `Animation::stagger(i, ms)` (capped), `Element::enter_once` (no replay when a virtual cell scrolls back), `on_click_opt`, `Placement::Aligned(x, y, margin)`
[x] `Action::chain([..])` runs actions in order (e.g. Blur then a message); invalid hotkey specs are skipped with one stderr warning instead of panicking
[x] toast widget (could surface warnings like bad hotkeys, in-app)
[x] `.hover_of("name", |s| ..)` / `.active_of` / `.focus_of` / `.style_of(name, Trigger, ..)`: an element restyles another element by `.name(..)` while its own state holds (child styles its parent); visual properties only
[x] `.group_hover(|s| ..)`: a child restyles while the pointer is over it or any ancestor (hover-revealed card buttons); pointer only, never keyboard
[x] glass widgets (v1): `theme::apply("glass")` / `"glass-light"` (or `ThemeDef.glass = Some(params)`): menus, select dropdowns, dialogs and toasts become frosted glass, tab bars a pane with the selected tab as a lens; `theme::glass_surface(el)` for your own popups
[x] glass widgets: sliding lens under the selected tab (`tabs`, measured with `rect_of`, untested on Windows)
[ ] glass widgets (later): sliding lens for list selection (needs scroll-aware rects) and menu hover, glass for inline cards (each costs a backdrop copy)
[ ] glass later: WGC is default now (GDI 40 ms vs WGC 15 ms; still one full CPU readback: share the texture with wgpu, or copy a region plus guard band, NOT a bare region: it lags while the window moves), skip capture while the window is fully covered, lens slot manager, dock-style shapes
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

## Glass text (out76)
- [x] `.text_on_glass(on_dark, on_light)`: text/icon color from the measured backdrop brightness of a named glass element, with hysteresis
- [x] plain `text(..)` now inherits `.text_color(..)` from ancestors (it never did; docs said it did)
- [x] `table` fills its parent's width (percentage columns had nothing to divide)
- [x] theme widgets following `text_on_glass` via `.text_color_themed(c, strength)` (label/muted, checkbox/radio labels, ghost button, nav tabs, chevrons); explicit `.text_color` still wins (test in gui-ui)
- [x] still theme-colored on glass: select/menu/dialog text, text fields, range slider labels, titlebar, table headers (convert with `text_color_themed` as needed)

## Windows.Graphics.Capture (out77)
- [x] `wgc` feature, default on (gui-platform/src/wgc.rs), `GUI_CAPTURE=gdi` forces GDI, GDI fallback, `desktop capture:` / `desktop snapshot N ms` in `GUI_TRACE` log; documented in concepts/glass.md
- [x] verified on Windows: compiles, 15 ms vs 40 ms

## Gallery (out80)
- [x] Glass page: "Glass over the desktop" toggle with a desktop pane using `text_on_glass` and themed widgets (verify on Windows)
- [x] gallery Window page: Backdrop row Opaque / Mica / Acrylic / Mica Alt / HyperGlass (full-window desktop glass with `text_on_glass`); window composited by default (`GUI_TRANSPARENT=0` turns it off)
- [x] `ThemeDef::surface_alpha` / `.translucent(a)`: translucent surfaces for glass windows; gallery HyperGlass derives `hyper-<theme>` (tune alpha 0.4 on Windows; select/menu text, text fields still use solid ink)

## HyperGlass style set (out83)
- [x] `widgets::hyper`: own style set (theme gives only tint + text color), Regular/Clear variants (`Glass::variant/clear/tint_color/dim`, `GlassLook::clear/tinted/dimmed`), materials, vibrancy levels, prominent buttons, capsule controls, concentric helper; gallery HyperGlass uses it (replaces the translucent-theme sync); Glass page shows the variants
- [x] knobs (slider/toggle) become glass while pressed; press scale/shimmer on controls
- [ ] glass morphing container (`GlassEffectContainer`): merge nearby glass shapes in the renderer
- [x] scroll edge effect under bars; background extension under sidebars
- [x] Reduce Transparency / Increase Contrast / Reduce Motion fallbacks from Windows settings (`gui::accessibility()`, read in `gui-platform/sys.rs`, honored by theme, HyperGlass and the animation system; `GUI_REDUCE_*` env vars force them)
- [ ] verify on Windows: clear variant looks (blur 0.3x, lum 1.0, tint 0.15x are first guesses), prominent tint, specular border, text contrast in hyper palette

## Threads (out84)
- [x] `gui::proxy::<Msg>()` / `Proxy::send`, `send_after`: update app state from worker threads through `update` (gui-core/src/proxy.rs, WM_PROXY in the platform); book recipe "Background work"
- [ ] verify on Windows (message pump path is compile-checked only); async/await executor integration and cancellation tokens if wanted
- [x] HyperGlass v2: tint strength owned by the set (`Glass::tint_alpha`), rounder radii (`theme::radius_*` follow the set), sheen gradients + lit edges on buttons/cards, glass-bead knobs, gallery enables the set directly (the window command had not run yet when it was read back)
- [x] corrected: cards/panels are content layer (plain material + hairline, no sheen or lit edge); sheen only on controls. TODO: real glass for buttons (lens per control) instead of the gradient approximation, once performance allows
- [x] reference look (user image): glass cards/panels (`HyperSet::glass_cards`), glossy solid buttons with glow, white glass neutral buttons, glass checkbox/radio/rails, gallery "Liquid Glass" page
- [x] reference widgets missing: stepper, search field (clear button), tooltip, notification banner, date picker, color well, half/full sheet, action sheet, sidebar selected pill, toolbar capsule groups
- [x] F12 screenshot (renderer readback, gui-core png encoder), widgets stepper/tab_bar/toolbar/banner/tooltip/disclosure_row, sidebar pill, capsule tabs/menus/fields; Liquid Glass page follows the reference layout
- [x] still missing from the reference: search field with clear button, circular progress ring, date picker, color well, half/full sheets, action sheet, nav bar (back + title + actions), glass knob while pressed, toggle knob as wide pill
- [x] HyperGlass v3 (user list): buttons are lens glass (no outline, no gradient), flat white pill knobs, green toggle, flatter menu/dialog corners and no outline; range slider stops + step union; `on_mouse_enter/leave/move` on every element; `WindowOptions::transparent` clears to transparent (no root background); styling docs for hover-reveal
- [ ] verify HyperGlass v3 on Windows with F12 screenshots (button lens tint strengths, knob size 1.6:1, toggle track width)
- [x] HyperGlass v3.1: range-slider pill handles, text area / accordion corners, stronger solid button tint, gallery paints opaque root when no material is active
- [x] gallery Window page 'Clear' backdrop (no root background) to show a fully transparent window
- [x] `Visibility::{Visible,Invisible,Hidden}` + `.visibility(..)` on every element/widget (layout, paint, hit-test, focus); transparent windows extend the DWM frame so Opaque+transparent no longer shows black (verify on Windows)
- [x] `slider().range(min,max).step(s)`; range slider: held handle grows + spring follow, `Pips::Stops` (marks only at the stops)
- [x] `Element::tooltip(text)` on every element/widget (0.5 s delay, overlay bubble); slider/range_slider `.default(v)` double-click reset, `.track_height/.track_radius`; held range handle stays centred on the rail
- [x] `w::color_picker` / `color_picker_list` (square, hue strip, palette + recent, N slots); todo: hex text entry, alpha strip, eyedropper
- [x] color picker: hex text box (type/paste moves the pointer), square drawn as two layers for smoother edges
- [x] book: custom widget settings are an extension trait (inherent impl on `Built` is E0116 outside the library); example compiled in crates/gui/tests/custom_widget.rs
- [x] search_field, progress_ring, color_well, nav_bar, action_sheet, sheet, date_picker (widgets/extras.md); open: accessibility fallbacks (Reduce Transparency / Increase Contrast / Reduce Motion), themed text on remaining widgets, remove_script
- [x] accessibility: Reduce Motion / Reduce Transparency / High Contrast read from Windows (concepts/accessibility.md); open: system backdrops + desktop glass under Reduce Transparency, scroll easing, verify on Windows
- [x] HyperGlass v4: press scale (`scale`, `.active(scale 0.96)`), glass knob while held (`group_active`), `scroll_edge(color, px)`; still open: glass morphing (shape merge needs a renderer pass; `layout_transition` already glides a glass pane), real blur under scroll edges
- [x] `Pips::StopLabels` (removed again: pips are arrows now, never one per step)
- [x] Themed text on remaining widgets (menu/select/text field/range labels use text_color_themed).
- [x] Reduce Motion: scroll offsets snap to their target instead of easing
- [x] HyperGlass: select dropdown rows are capsules with vibrancy hover (like menu items)
- [x] HyperGlass buttons: tone-colored glow, top highlight band (reference image); verify look on Windows
- [x] `GUI_DEBUG_BOXES=1` now outlines only the hovered element and tags it with `W x H` (replaces the all-elements view)
- [x] HyperGlass: toggle follows the theme's Primary color (no forced green); button highlight inset inside the capsule curve; light themes get fainter glass shadows (`hyper::soft`) and lighter neutral buttons
- [x] HyperGlass buttons: one consistent construction (top highlight + complementary bottom glow), soft tinted labels readable; `GUI_DEBUG_BOXES` now picks the deepest element under the pointer, with or without event handlers
- [x] hardening: `WidgetCx::id()` keys per-widget state (color picker / well / date picker no longer share state when made in a loop); slider, range slider, progress and date picker repair NaN / inverted / empty input; `Built::map` and `hyper::sheen` removed from the public surface; the prelude lists every widget constructor
- [x] book: guides for events/keys/focus, responsive + virtual lists, fonts/icons/images, window/clipboard/tray; generated Reference section (`tools/gen_book_reference.py`, `--check` in CI), `tools/check_book_links.py`
- [x] HyperGlass buttons: removed the bottom complementary glow; tinted buttons are translucent with an inner glow of their own color (frosted-glass reference)
- [x] HyperGlass buttons: removed the inner glow blob; tinted buttons keep the translucent tint, top highlight and an even outer glow
- [x] HyperGlass: the slider knob grows 20 % while held (scale tween), besides turning to glass (toggle only turns to glass)
- [x] HyperGlass: neutral buttons use the same tinted-glass recipe (ink tint + faint glow) as the colored ones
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

