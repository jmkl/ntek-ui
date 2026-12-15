# The window, clipboard and tray

## Starting

```rust
gui::run("My app", (900, 600), MyApp::default())?;                 // defaults

gui::run_with("My app", (900, 600), WindowOptions {
    frameless: true,          // you draw the titlebar (see the `titlebar` widget)
    ..Default::default()
}, MyApp::default())?;
```

The size is the client area in logical px. Both return `Result<(), gui::Error>`. `WindowOptions` has these
public fields (all off by default): `frameless`, `transparent` (the window clears to transparent: paint your
own root background, see [Glass](glass.md)), `backdrop` (initial Mica/Acrylic/Tabbed, implies
`transparent`), `dark_mode`, `no_shadow`, `desktop_glass` and `desktop_refresh_ms`.

## Changing it while running

`gui::window()` is callable from `update`; it is a no-op in headless tests:

```rust
Msg::Pin(on) => gui::window().set_topmost(on),
Msg::Wide => gui::window().set_size(1280.0, 720.0),
Msg::Hide => gui::window().set_visible(false), // keep running behind a tray icon
Msg::Show => gui::window().bring_to_front(),   // restore, show and raise (a tray click, a hotkey)
```

The full list (size, position, title, minimize/maximize/restore/close/quit, visibility, `bring_to_front`, backdrop, dark
mode, desktop glass) is in [Window control](../reference/window.md). Setters take effect right after the
current `update` returns, so a getter in the same `update` still shows the old value.

`bring_to_front()` restores a minimized window, shows a hidden one, raises it above the others and
gives it the keyboard focus (without changing `set_topmost`). It also works from the background, e.g.
a key remapper or global hotkey that should leave the app ready for keys: the call attaches to the
foreground thread's input for a moment, the usual way to get past Windows' focus-stealing rule. Rare
refusals remain (a fullscreen game, an elevated foreground window): then the window is raised and its
taskbar button flashes.

**`gui::window()` only works on the UI thread**: on any other thread it silently does nothing. From a
key remapper, hotkey or socket thread call the free function `gui::bring_to_front()` instead; it posts
the request to the window, which raises it and takes the focus on the UI thread. (To do something
else in the app, e.g. switch a tab, send a message through the proxy and handle it in `update`.)

## Frame roles

With a frameless window the OS asks what is under the pointer before any mouse event.
`.window_role(WindowRole::..)` (drag area, minimize / maximize / close buttons) answers that so native behavior
(snap layouts, double-click maximize) works; the `titlebar` widget sets them for you. Resize grips are
provided at the window border.

## Clipboard

Text only: `gui::core::clipboard_text() -> Option<String>` and `set_clipboard_text(&str)`. Text fields
already handle Ctrl+C/X/V.

## Tray icon

```rust
gui::tray().show(
    TraySpec::new(TrayIcon::svg(ICON_SVG, Color::WHITE), "My app")
        .menu(vec![TrayItem::new(1, "Show"), TrayItem::separator(), TrayItem::new(2, "Quit")]),
);
```

Handle clicks in `App::tray_event(&self, TrayEvent) -> Option<Msg>`; a menu choice arrives as
`TrayEvent::Menu(id)`. Combine with `gui::window().set_close_hides(true)` so the X button hides the window.
`tray().set_tooltip / set_icon / set_menu / notify(title, text) / hide()` change it later. See
[System tray](../reference/tray.md).

## Messages from other threads

`gui::proxy::<Msg>()` is a `Copy` handle that any thread can `send(msg)` through; the message arrives in `update`
on the UI thread. See [Background work](../recipes-threads.md) and [Proxy](../reference/proxy.md).
