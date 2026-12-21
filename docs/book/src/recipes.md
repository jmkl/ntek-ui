# Recipes

## Buttons that appear when a card is hovered

```rust
div().name("card").p(4.0).rounded(2.0).bg(t::surface())
    .child(image(texture).w(full()))
    .child(
        div().absolute().top(2.0).right(2.0).flex_row().gap(1.0)
            .opacity(0.0).group_hover(|s| s.opacity(1.0)).transition(120.0)
            .child(icon_button(edit_icon, Msg::Edit))
            .child(icon_button(trash_icon, Msg::Delete)),
    )
```

The buttons are invisible until the pointer is over the card (pointer only: keyboard focus
doesn't reveal them).

## Style a parent from its child

```rust
div().name("row").transition(120.0)
    .child(icon_button(icon, Msg::Delete)
        .hover_of("row", |s| s.bg(t::danger().with_alpha(0.15))))
```

## Blur an input and do something on a key

```rust
fn keys(&self) -> Keymap<Msg> {
    Keymap::new().bind("down", Action::chain([Action::Blur, Action::msg(Msg::Next)]))
}
```

## A larger UI for the whole window

```rust
div().size(full()).sized(Size::Lg).child(..)
```

## Disable a whole form while saving

```rust
div().disabled(self.saving).flex_col().gap(3.0)
    .child(text_input(&self.name, Msg::Name))
    .child(button("Save", Msg::Save))
```

## Place something relative to another element

```rust
if let (Some(anchor), Some(page)) = (rect_of("anchor"), rect_of("page")) {
    let at = anchor.relative_to(&page);         // at.x, at.y inside the page
}
```
