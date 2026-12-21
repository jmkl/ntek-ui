# Events, keys and focus

Every element takes the same event methods (full list in [Element methods](../reference/element.md)).
`on_click(Msg::Go)` sends a message, `on_click_with(|| ..)` computes one. Key, char, pointer and wheel handlers take the event and return `Option<Msg>`: `None` means "not handled" and the event goes on to the ancestors.

| What | Methods |
|---|---|
| Click | `on_click(msg)`, `on_click_with(|| msg)` (the closure may return `Option`: `None` sends nothing) |
| Pointer | `on_pointer_down`, `on_pointer_drag`, `on_pointer_up`, `on_pointer_cancel` (a `PointerEvent` with `local` position and `size`) |
| Hover | `on_mouse_enter`, `on_mouse_leave` (DOM semantics: fire once per element, not per child), `on_mouse_move` |
| Wheel | `on_wheel` |
| Keyboard | `on_key_down`, `on_char` (typed text, after layout and IME) |
| Tooltip | `tooltip("text")`: a bubble after 500 ms of hovering |

`PointerEvent::mods` is live during a drag: pressing or releasing Shift/Ctrl/Alt while the button is held runs `on_pointer_drag` again at once (same position, new modifiers), so a drag can change behavior with a modifier without the mouse having to move.

A pointer press is *captured* by the element it started on: drag and up events keep arriving there even when
the pointer leaves it, with `local` possibly negative or beyond `size`. That is what sliders use.

## Focus

An element that handles keys, or is marked `.focusable()`, can take focus by click or with Tab / Shift+Tab.
`.autofocus(true)` focuses it when it first appears, `.name("search")` lets a shortcut address it
(`Action::focus("search")`), and `.focus(|s| ..)` styles the focused state. A disabled or hidden
(`Visibility::Hidden` / `Invisible`) element is skipped.

## Shortcuts

`App::keys` returns a `Keymap`, asked on every key press before the focused element sees it:

```rust
fn keys(&self) -> Keymap<Msg> {
    Keymap::new()
        .bind("ctrl+k", Action::focus("search"))
        .bind("ctrl+s", Action::msg(Msg::Save))
        .bind("f5", Action::chain([Action::msg(Msg::Refresh), Action::focus("list")]))
        .bind("escape", Action::msg(Msg::Close)).typing() // also while a text field has focus
}
```

- **Priority is dialog > text field > everything else.** While a text field has focus, the keys it uses
  (cursor keys, editing, Ctrl+A/C/V, and **Enter**: submit or a new line) go to the field first, even if
  you bound them with `.typing()`; a `.typing()` shortcut runs only for keys the field does not use
  (Esc, Down in a one-line field, F-keys, Ctrl+K...). `bind("enter", ..).typing()` therefore never fires
  while a field has focus; use `ctrl+enter`, or `.on_submit(..)` on the field. A modal dialog still shuts
  out the keymap behind it (see below).
- `bind` shortcuts are not delivered while a text field has focus (plain keys must type); `.typing()`
  ones are. `.repeat()` / `.typing().repeat()` also fire on key auto-repeat.
- A spec is `"ctrl+shift+k"`, `"alt+right"`, `"/"`, `"f5"`. An invalid spec is skipped and reported once
  on stderr instead of crashing.
- `Action` is `msg(m)`, `send(|| m)`, `focus(name)`, `press(name)` (click a named element),
  `nav(name, Nav::Down)` (move the cursor of a [virtual list](responsive.md#virtual-lists)) or `chain([..])`.
- `Keymap::merge` combines keymaps, so a page can add its own bindings to the app's.

### Is Ctrl (Shift, Alt) held?

```rust
button("Open", Msg::Open).on_click_with(|| if gui::modifiers().ctrl { Msg::OpenInNewTab } else { Msg::Open })

// or anywhere (update, view, a handler), like event.ctrlKey in a browser:
if gui::modifiers().shift { /* .. */ }
```

`gui::modifiers()` is the state as of the latest mouse or key event (so it is right inside any click or key
handler, and follows a modifier pressed or released on its own). Pointer handlers also get it as
`PointerEvent::mods`.

### Who gets the key

Element `.hotkey("..")`s are tried in this order: the **top-most layer** (an open popup, menu or
dialog), then the **focused element** and its ancestors (innermost first), then everything else
(top layer first, then the page). The app's `Keymap` comes last.

A **modal** overlay (a dialog) shuts out everything below it: the page's element hotkeys and the
`Keymap` do not fire while it is open. A bind that must still work (quit, say) opts in:

```rust
Keymap::new()
    .bind("ctrl+q", Action::msg(Msg::Quit)).global()   // fires even behind a dialog
```

**A keymap bind that "doesn't fire" inside a dialog** (with a text area in it, say) is usually this:
the dialog is modal. For `Esc` you often need nothing: `Overlay::on_dismiss(msg)` already closes the
top dialog on Esc, also while a text field has the focus. To run your own action there instead,
add `.global()` after the bind:

```rust
Keymap::new()
    .bind("esc", Action::chain([Action::Blur, Action::msg(Msg::EscapeKey)])).typing().global()
```

(`.typing()` lets it fire while a field has focus; `.global()` lets it fire behind a modal.)

### Asking for focus

`cx.has_focus("search")` in `view` is true while the element named `.name("search")` has keyboard
focus (`cx.focused` is the name, if any). The view is rebuilt when focus moves, so it can show or
hide things by it, e.g. a hint under a field only while it is being edited. For pure styling, `.focus_of(target, |s| ..)`
restyles a named element while another has focus, with no rebuild logic in your code.

## Letting the pointer through

`.click_through(true)` makes an element and everything inside it invisible to the pointer:
hover, clicks, drags, the wheel and tooltips go to whatever is underneath. Use it on decoration
laid over content (a fade at the edge of a list, a glow, a badge):

```rust
stack_child.child(
    div().absolute().bottom(0.0).w(full()).h(8.0).bg(fade).click_through(true),
)
```

It is still drawn. It differs from `.disabled(true)` (greys the element out, keeps it in the
Tab order, blocks the pointer *at* its place instead of passing it on) and from
`.visibility(Invisible)` (not drawn). A native web view inside is its own window and keeps its
mouse input. A window-drag area underneath works through it too.

## Window dragging

With a frameless window, mark the titlebar with `.window_drag()` (the `titlebar` widget does). Buttons
inside it stay clickable.
