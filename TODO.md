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
- [ ] virtual lists: draggable scrollbar thumb, variable row heights, keyboard cell navigation, overlays inside cells

## Keyboard & tray (done this round)
- `App::keys()` -> `Keymap` (bind / bind_typing / bind_repeat); actions Focus / Press / Nav / Msg / Blur on elements named with `.name(..)`; `Element::hotkey("ctrl+k")`; virtual lists: `active_cell`, `on_cell_active`, `on_cell_activate`.
- Tray: `gui::core::tray()`, `App::tray_event`, `window().set_visible/set_close_hides/quit`.
- Open: native tray menu is not dark-themed; OEM keys assume a US layout (`/` is VK 0xBF); Shell_NotifyIconW code is unverified until run on Windows; keymap scoping per modal/overlay; tray in multi-window.

## Sizes & range slider (done)
- `theme::Size` Xs..Xl, `Metrics.size_scale`, ambient scope `Size::Lg.of(|| ..)` / `w::lg(|| ..)`; text inputs / range sliders take `.size(..)`.
- `range_slider(&RangeValue, on_change)`: handles, fill, pips, float bubbles, pushy, keyboard per handle.
- Open: vertical orientation, draggable range bar (move both handles), clicking a pip to jump, clicking a handle focuses it only if hit-testing reaches the zero-width slot, size scope doesn't reach virtual-list cells (built later).

## Animation round (done)
- `Easing::spring(bounce)`; `.ease(..)` picks the curve of `.transition` / `.layout_transition`.
- `Element::animate_layout(ms)`: every direct child glides (curve = the container's `.ease`).
- `animate_manual(name, anim)` / `.anim_name(name)` + `gui::animation(name).start()/restart()/stop()/pause()/resume()`.
- `animation(name).seek(ms) / speed(f) / reverse()`; negative speed plays backwards, finished ones rest at either end.
- `rect_of(name) -> Option<Rect>`: window logical px, scroll applied, last laid-out frame (not the mid-transition draw position).
- Open: layout animation of virtual-list cells (skipped: cells are realized after layout).
