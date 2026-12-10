# Stepper, tab bar, toolbar, banner, tooltip, disclosure row

Widgets from the Liquid Glass design that the basic set lacked. They work in every theme and
take the glass look under [HyperGlass](../concepts/hyperglass.md).

```rust
use gui::widgets as w;

w::stepper(self.count, Msg::Count).range(0, 10)              // [ - 3 + ] capsule
w::tab_bar([(home, "Home"), (photos, "Photos")], self.tab, Msg::Tab)   // icon + label, selected bubble
w::toolbar().child(w::icon_button(share, Msg::Share).ghost())          // a capsule that groups controls
w::banner(info, "Update Available", "A new version is ready.").on_close(Msg::Dismiss)
w::tooltip("This is a tooltip")                               // a small floating label
w::disclosure_row("Details", Msg::Open)                       // "Details >" pill
```

* `stepper(value, on_change)`: minus and plus clamp to `.range(min, max)` (default
  -999..=999); the buttons dim at the ends.
* `tab_bar(items, selected, on_select)`: `items` are `(Icon, label)`; the selected tab sits in
  a bubble tinted with the accent.
* `toolbar()`: put any controls inside with `.child(..)`; under HyperGlass it is a glass capsule.
* `banner(icon, title, body)`: `.on_close(msg)` adds the close button.
* `tooltip(text)` is only the label: place it yourself (inline, or as an overlay anchored to a
  widget).
* Under HyperGlass the sidebar look is `list_view` (selected row is a solid accent pill), the
  segmented control is `tabs` (a glass capsule with a lens on the selected segment), text
  fields are glass wells, and menus use capsule hover rows.
