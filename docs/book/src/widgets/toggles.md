# Checkbox, radio, toggle

```rust
checkbox("Remember me", self.remember, Msg::Remember)   // Fn(bool) -> Msg, or a Msg constructor
radio("Small", self.size == 0, Msg::Size(0))            // one per option; you decide which is on
toggle("Notifications", self.notify, Msg::Notify)
```

![checkbox](../img/widgets/dark/checkbox.png)
![radio](../img/widgets/dark/radio.png)
![toggle](../img/widgets/dark/toggle.png)

State is yours: the widget shows what you pass and reports the change as a message. All three
accept `.tone(Tone)` for the accent color and `.disabled(bool)`.
