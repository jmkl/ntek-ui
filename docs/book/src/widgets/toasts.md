# Toasts

Toasts are not widgets you place; call `toast(..)` from `update` and the framework shows a
stack in the bottom-right corner.

```rust
toast("Saved");                                             // info, 3.5 s
toast(Toast::new("Upload failed").error().detail("Check the network"));
toast(Toast::new("Deleted").action("Undo", Msg::Undo).duration(6000.0));
toast(Toast::new("Syncing...").key("sync").sticky());       // same key: replaced in place
```

Timers pause while the pointer is over the stack; each toast animates in and out; the event loop
sleeps between them. `dismiss_toast(key)` (for toasts shown with `.key(..)`) and `clear_toasts()` remove them early.
