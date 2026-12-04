# TODO LIST
## WINDOW API
[x] window_size (get/set)
[x] window_position (get/set)
[x] Backdrop (acrylic/opaque)
[x] drag region flag for div (`window_drag()`) + manual min/max/close via `window().minimize()` etc.
[x] topmost (get/set)
[ ] multiple window with ipc bridge connection between parent >< children

## WEBVIEW
[ ] expose controller to access webview api (ie. zoom_factor)
[ ] execute_script , initialize_script, ipc comm, etc (communication pip between webview and parent window)

## UI
[ ] Custom font
[ ] Custom style
[ ] Icon Bundle
[ ] color_name (base on daisyui)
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
