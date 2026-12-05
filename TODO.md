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
[ ] Rust-side check of the sender's origin, devtools, settings, cookies (needs the windows-webview API names)

## UI
[ ] Custom font
[x] Custom style: `theme::define(ThemeDef{..})` (colors + metrics), `Styled::apply(&style)`, `theme::define_class/class`
[x] SVG icons: `gui::icon_svg(include_str!(..))`, `ui::icon(..)`, tinted by text color, `register_icon`/`icon_named` bundle, `w::icon_button`, `w::spinner` (lucide-style subset: path/rect/circle/line/poly*, strokes, dashes; no transforms/gradients)
[x] Animation API: `.animate(Animation::spin|pulse|blink|fade_in|new(ms).from(..).to(..))` (opacity, bg, border, text color, icon rotate)
[ ] icons: rasterize at the real device scale (now fixed 2x), transforms/`<use>`, gradient alpha ramps
[x] enter/exit animations for shown/hidden elements (`.enter(..)`, `.exit(..)`, `Animation::slide_in/slide_out`; translate is visual only; dialogs and menus use them)
[ ] animation: scale transforms, exit that holds layout space, animate layout (height collapse)
[ ] (was) animation: translate/scale transforms, spring easing, animate layout props, start/stop control from Rust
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
