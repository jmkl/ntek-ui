# The Elm loop

```rust
trait App {
    type Msg;
    fn update(&mut self, msg: Self::Msg);
    fn view(&self, cx: &ViewCx) -> Element<Self::Msg>;
    // optional: keys(), tray_event(..), web_event(..), window_focus(..)
}
```

* `view` runs whenever the state may have changed (and on window resize: `cx` carries the
  size and breakpoint, so layouts can be responsive). It only describes the UI.
* Handlers (`on_click(Msg::Save)`, `on_key_down(|k| ..)`, widget callbacks) produce messages.
* `update` receives each message and changes the state. Nothing else mutates it.

Element identity is stable across rebuilds: the framework matches the new tree against the old
one (by `.id(..)` where you gave one, otherwise by position and call site), so hover, focus,
scroll position and running animations survive a rebuild.

## Keyboard shortcuts

`App::keys` returns a `Keymap`: bind a hotkey to a message or to an `Action`, and chain several
with `Action::chain(..)`:

```rust
Action::chain([Action::Blur, Action::msg(Msg::DoSomething)])
```

An invalid hotkey string is ignored with a warning instead of panicking.
