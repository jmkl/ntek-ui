# Events, keys and focus

Every element takes the same event methods (full list in [Element methods](../reference/element.md)).
`on_click(Msg::Go)` sends a message, `on_click_with(|| ..)` computes one. Key, char, pointer and wheel handlers take the event and return `Option<Msg>`: `None` means "not handled" and the event goes on to the ancestors.

| What | Methods |
|---|---|
| Click | `on_click`, `on_click_with`, `on_click_opt` (send nothing when `None`) |
| Pointer | `on_pointer_down`, `on_pointer_drag`, `on_pointer_up`, `on_pointer_cancel` (a `PointerEvent` with `local` position and `size`) |
| Hover | `on_mouse_enter`, `on_mouse_leave` (DOM semantics: fire once per element, not per child), `on_mouse_move` |
| Wheel | `on_wheel` |
| Keyboard | `on_key_down`, `on_char` (typed text, after layout and IME) |
| Tooltip | `tooltip("text")`: a bubble after 500 ms of hovering |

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
        .bind_typing("escape", Action::msg(Msg::Close)) // also while a text field has focus
}
```

- `bind` shortcuts are not delivered while a text field has focus (plain keys must type); `bind_typing`
  ones are. `bind_repeat` / `bind_typing_repeat` also fire on key auto-repeat.
- A spec is `"ctrl+shift+k"`, `"alt+right"`, `"/"`, `"f5"`. An invalid spec is skipped and reported once
  on stderr instead of crashing.
- `Action` is `msg(m)`, `send(|| m)`, `focus(name)`, `press(name)` (click a named element),
  `nav(name, Nav::Down)` (move the cursor of a [virtual list](responsive.md#virtual-lists)) or `chain([..])`.
- `Keymap::merge` combines keymaps, so a page can add its own bindings to the app's.

## Window dragging

With a frameless window, mark the titlebar with `.window_drag()` (the `titlebar` widget does). Buttons
inside it stay clickable.
