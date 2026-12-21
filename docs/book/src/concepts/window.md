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
`transparent`), `dark_mode`, `no_shadow`, `desktop_glass` and `desktop_refresh_ms`, plus the overlay and placement options
below.

### Where the window opens, and overlay windows

| Field | Effect |
| --- | --- |
| `position: Some((x, y))` | open with the frame's top-left at `(x, y)` on the virtual screen (logical px; negative = left of / above the primary monitor). Save `window().position()` at exit and pass it back to restore the last spot. A spot that is off every monitor now (unplugged screen) is pulled back so a 64 px strip stays reachable |
| `center: true` | open centered on the work area of the monitor the OS chose |
| `bottom_center: Some(margin)` | bottom-center of the work area, `margin` logical px above the bottom edge (wins over `position` and `center`) |
| `topmost` | start above all non-topmost windows |
| `click_through` | mouse input passes to the windows below; no taskbar button (`WS_EX_LAYERED \| TRANSPARENT \| TOOLWINDOW`) |
| `no_activate` | never take focus (`WS_EX_NOACTIVATE`), for overlays |

The position is applied once the window has its final size, so `center` and `bottom_center` are exact. The
window is created first and moved right after, so on a slow machine it can show for a frame at the OS
default spot. The scale used for a logical `position` is the one of the monitor the window first appears on;
with mixed-DPI monitors save and restore in the same session layout. The same moves are available at run
time: `window().set_position(x, y)` and `window().center()`.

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
key remapper, hotkey or socket thread call `gui::main_window().bring_to_front()` (or `gui::window_named(..)`) instead; it
posts the request to the window, which raises it and takes the focus on the UI thread. (To do something
else in the app, e.g. switch a tab, send a message through the proxy and handle it in `update`.)

## Frame roles

With a frameless window the OS asks what is under the pointer before any mouse event.
`.window_role(WindowRole::..)` (drag area, minimize / maximize / close buttons) answers that so native behavior
(snap layouts, double-click maximize) works; the `titlebar` widget sets them for you. Resize grips are
provided at the window border.

## Is the window focused?

```rust
impl App for MyApp {
    // ...
    fn window_focus(&self, focused: bool) -> Option<Msg> {
        Some(Msg::Focus(focused))   // e.g. pause a poller, dim the UI, refresh on return
    }
}

gui::window().is_focused()                    // ask instead of reacting
gui::window_named("overlay").is_focused()     // any window, from any thread
```

"Focused" means the window is the **active (foreground) window**: the one the user is working
in. Clicking into a web view inside your window does not count as losing it, even though the
keyboard focus moves to the web view. Switching to another window or app does.

`window_focus` is called on every change. The first call comes when the window is first
activated, so for the state before that, ask `is_focused()` (for example in the first
`view`). A closed or unknown window is "not focused". The UI also drops drags, presses and hover
state when the window is deactivated, so a button never stays stuck "pressed" under another window.

## Clipboard

Text only: `gui::core::clipboard_text() -> Option<String>` and `set_clipboard_text(&str)`. Text fields
already handle Ctrl+C/X/V.

## Window icon

Two different icons, set in two different places. Set both for a finished app.

**The running window** (title bar, taskbar button, Alt+Tab) is set from your code:

```rust
let options = WindowOptions {
    icon_png: Some(include_bytes!("../assets/icon.png")),   // a square PNG, 256 px is plenty
    ..Default::default()
};

// later, e.g. to show a status; an SVG in one color works too
gui::window().set_icon(&WindowIcon::svg(BUSY_SVG, Color::hex(0xf59e0b)));
```

The image is scaled to the sizes Windows asks for (small and big, at the window's DPI) with an
averaging filter, so a large logo stays crisp at 16 px. Only the PNG variants the built-in
decoder reads work for `icon_png` (see `Image::from_png`); a file it rejects prints a line to
stderr and the window keeps the default icon. `set_icon` is for the window it is called from;
other windows are not reachable by name yet.

**The `.exe` file** (Explorer, the desktop, a pinned taskbar shortcut, the Start menu) is a
resource embedded at build time, which only your app's build can do. With the
[`winresource`](https://crates.io/crates/winresource) build dependency:

```toml
# Cargo.toml
[build-dependencies]
winresource = "0.1"
```

```rust
// build.rs
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.compile().expect("embedding the icon");
    }
}
```

The `.ico` should hold several sizes (256, 64, 48, 32, 16), for example
`magick icon.png -define icon:auto-resize=256,64,48,32,16 assets/app.ico`. Explorer caches icons:
if the old one still shows after a rebuild, rename the exe or restart Explorer.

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

## Where is the mouse?

```rust
let screen = gui::main_window().cursor_position();   // Option<(f32, f32)>: virtual screen, logical px
let local  = gui::main_window().cursor_in_window();  // Option<(f32, f32)>: relative to the client area
```

Both work from **any thread** (a key remapper, a timer) and whether or not the cursor is over your window,
which `on_pointer_move` cannot tell you. The screen position is negative on monitors left of or above
the primary. The window-relative one is negative or larger than `window().size()` when the cursor is
outside. Both are `None` before the window exists or when Windows has no cursor (a locked desktop). Values
are converted to logical px with the window's current scale; on mixed-DPI setups the screen position of a
cursor on another monitor is therefore approximate. `gui::window().cursor_position()` and
`.cursor_in_window()` are the same on the `Window` handle (UI thread).

## Several windows

One `gui::run_with` per thread gives one window per thread (an overlay next to the main window, say).
Each window has its own state: `gui::window()` always means **the window of the current thread**, and the
messages and `update` of each app run on its own thread. To control a window from *another* thread, pick it
by name:

```rust
// the name is `WindowOptions::name`, or the title when there is none
gui::run_with("overlay", (300, 700), WindowOptions { name: Some("overlay"), ..Default::default() }, app)

gui::window_named("overlay").bring_to_front();      // any thread
gui::window_named("overlay").set_position(1970.0, 670.0);
gui::window_named("main").set_visible(false);
let at = gui::window_named("overlay").cursor_in_window();
```

`NamedWindow` offers `exists`, `bring_to_front`, `set_visible`, `set_position`, `center`, `set_topmost`,
`set_size`, `set_title`, `cursor_position` and `cursor_in_window`. Every call is queued to the window and
carried out on its thread; it does nothing when no window has that name (not opened yet, or closed, which
removes the name). Two windows with the same name: the later one wins.

Shader effects are per window: `fx::play` / `fx::set_screen` act on the calling thread's window, and
`fx::play_on(name, ..)` / `fx::set_screen_on(name, ..)` address a named one from any thread.

`gui::main_window()` is the window opened **first** (the same handle as `window_named`, for a one-window app or
a helper thread that does not know the name); a window opened later never takes its place.

### Messages between windows

Each window runs its own app on its own thread. A message goes to an app by its **`Msg` type**:

```rust
// the overlay's app has `enum OverlayMsg`; any thread (including the main window's) can reach it
gui::proxy::<OverlayMsg>().send(OverlayMsg::Show("hello".into()));
```

So two windows with different message types already talk to each other: the main app sends an
`OverlayMsg`, the overlay sends a `MainMsg`. When two windows share **one** `Msg` type, name the one
you mean (the name is `WindowOptions::name`, or the title):

```rust
gui::proxy_to::<Msg>("overlay").send(Msg::Show("hello".into()));
```

A `proxy::<Msg>()` with several windows of the same type is taken by whichever of them runs first.
A named message for a window that is not open yet waits for it.

One thing stays process-wide: `window().set_debug_boxes(..)` is one switch for all windows.
