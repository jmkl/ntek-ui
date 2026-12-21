# Select, menu, dialog

All three are drawn as overlays: above everything, placed against their owner, closed by Esc or
a click outside. Open/closed state is yours.

## Select

```rust
select(["Small", "Medium", "Large"])
    .selected(self.size)
    .open(self.size_open)
    .width(36.0)
    .on_toggle(Msg::SizeToggle)
    .on_pick(Msg::SizePick)           // Fn(usize) -> Msg
```

![select](../img/widgets/dark/select.png)

## Menu

```rust
button("Actions", Msg::Noop)
    .on_click(Msg::MenuToggle)
    .overlay_if(self.menu_open, || {
        Overlay::new(
            menu([
                menu_item("Rename", Msg::Rename),
                menu_item("Duplicate", Msg::Duplicate),
            ]).width(36.0),
            Placement::BelowEnd,
        )
        .on_dismiss(Msg::MenuToggle)
    })
```

![menu](../img/widgets/dark/menu.png)

## Dialog

```rust
div().size(full())
    .overlay_if(self.confirm_open, || {
        dialog("Delete project?", muted("This cannot be undone."), Msg::CloseDialog)
            .action(button("Cancel", Msg::CloseDialog).tone(Tone::Neutral).soft())
            .action(button("Delete", Msg::Delete).tone(Tone::Error))
            .into_overlay()           // modal: dims the page, traps Tab, Esc closes
    })
```

![dialog](../img/widgets/dark/dialog.png)
