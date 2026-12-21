# Window control

`gui::window()` returns a handle with these methods. Setters take effect right after the current `update` returns; sizes and positions are logical px. With no window (tests) every call is a no-op. Generated from the source by `tools/gen_book_reference.py`.

## General

### `size`

```rust
fn size(&self) -> (f32, f32)
```

Client area size `(w, h)`, logical px; `(0, 0)` without a window.

### `set_size`

```rust
fn set_size(&self, w: f32, h: f32)
```

Resize the client area (logical px).

### `position`

```rust
fn position(&self) -> (f32, f32)
```

Top-left of the window frame on the virtual screen, logical px.

### `set_position`

```rust
fn set_position(&self, x: f32, y: f32)
```

Move the window frame to `x`, `y` on the virtual screen, logical px.

### `center`

```rust
fn center(&self)
```

Center on the monitor the window is on.

### `set_topmost`

```rust
fn set_topmost(&self, on: bool)
```

Keep the window above all non-topmost windows.

### `is_topmost`

```rust
fn is_topmost(&self) -> bool
```

Whether the window is topmost.

### `set_undecorated_shadow`

```rust
fn set_undecorated_shadow(&self, on: bool)
```

The system drop shadow (and the Windows 11 rounded corners) of a frameless window, like tao's `set_undecorated_shadow`. On by default; `WindowOptions::no_shadow` starts without. Windows with a system frame always have theirs.

### `has_undecorated_shadow`

```rust
fn has_undecorated_shadow(&self) -> bool
```

Whether the frameless-window shadow is on.

### `set_title`

```rust
fn set_title(&self, title: &str)
```

Set the window title.

### `set_icon`

```rust
fn set_icon(&self, icon: &crate::WindowIcon)
```

Set the icon shown in the title bar, the taskbar and Alt+Tab. Any `WindowIcon` works (an SVG in one color, or a decoded image), so it can change at run time, e.g. to show a status. For a fixed icon, `WindowOptions::icon_png` sets it at creation.

### `minimize`

```rust
fn minimize(&self)
```

Minimize to the taskbar.

### `maximize`

```rust
fn maximize(&self)
```

Maximize the window.

### `restore`

```rust
fn restore(&self)
```

Restore from minimized or maximized.

### `close`

```rust
fn close(&self)
```

Close like the X button (so `WM_CLOSE` cleanup still runs).

### `quit`

```rust
fn quit(&self)
```

Exit the application now, even when closing the window only hides it.

### `set_visible`

```rust
fn set_visible(&self, on: bool)
```

Hide the window (it stays alive, e.g. behind a tray icon) or bring it back, restored and in front.

### `bring_to_front`

```rust
fn bring_to_front(&self)
```

Bring the window to the front: restored if minimized, shown if hidden (a tray app), raised above the other windows and given the keyboard focus, even when the app is in the background (a global hotkey, a key remapper, IPC): the input queue is attached to the foreground thread for the moment of the switch. Windows can still refuse in rare cases (a fullscreen game, an elevated foreground window); the window is then raised and its taskbar button flashes. Does not change `set_topmost`.

### `set_debug_boxes`

```rust
fn set_debug_boxes(&self, on: bool)
```

Turn the debug boxes on or off: the element under the pointer is outlined and tagged with its size (`W x H`, logical px). Same as starting with `GUI_DEBUG_BOXES=1`. Takes effect at the next repaint (moving the pointer is enough).

### `debug_boxes`

```rust
fn debug_boxes(&self) -> bool
```

Whether the debug boxes are on.

### `toggle_debug_boxes`

```rust
fn toggle_debug_boxes(&self) -> bool
```

Flip the debug boxes; returns the new state.

### `cursor_position`

```rust
fn cursor_position(&self) -> Option<(f32, f32)>
```

The mouse cursor on the virtual screen, logical px (see [`NamedWindow::cursor_position`], the same from any thread).

### `cursor_in_window`

```rust
fn cursor_in_window(&self) -> Option<(f32, f32)>
```

The mouse cursor relative to this window's client area (see [`NamedWindow::cursor_in_window`]).

### `is_visible`

```rust
fn is_visible(&self) -> bool
```

Whether the window is visible.

### `is_focused`

```rust
fn is_focused(&self) -> bool
```

Whether this is the window the user is working in (the foreground window). To react to changes instead of polling, implement `App::window_focus`.

### `set_close_hides`

```rust
fn set_close_hides(&self, on: bool)
```

The X button / `close()` hide the window instead of ending the app: the tray keeps it running. `quit()` still exits.

### `is_maximized`

```rust
fn is_maximized(&self) -> bool
```

Whether the window is maximized.

### `set_backdrop`

```rust
fn set_backdrop(&self, b: Backdrop) -> bool
```

Returns false if the window can't do it (not created transparent, or the OS is too old).

### `backdrop`

```rust
fn backdrop(&self) -> Backdrop
```

The active backdrop material.

### `set_desktop_glass`

```rust
fn set_desktop_glass(&self, on: bool) -> bool
```

Turn glass over the desktop on or off (the window must have been created `transparent`, or with `desktop_glass`). The window is then left out of screen captures (screenshots, recordings), as it has to be for the glass not to see itself. False if it can't be done.

### `desktop_glass`

```rust
fn desktop_glass(&self) -> bool
```

Whether glass over the desktop is on.

### `is_translucent`

```rust
fn is_translucent(&self) -> bool
```

A non-opaque backdrop is showing: leave your root background transparent.

### `set_dark_mode`

```rust
fn set_dark_mode(&self, on: bool)
```

Use the dark title bar and dark backdrop material (`true`) or the light ones.
