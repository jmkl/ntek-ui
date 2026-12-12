# Search, ring, well, nav bar, sheets, calendar

More of the Liquid Glass reference set. All take the glass look under [HyperGlass](../concepts/hyperglass.md) and a plain surface in other themes; see the gallery's Liquid Glass page ("More components").

```rust
w::search_field(&self.query, Msg::Query).placeholder("Search")  // capsule, magnifier, clear button
w::progress_ring(0.4).size(9.0).tone(Tone::Success)             // circular progress (1 % steps)
w::color_well(self.accent, Msg::Accent).palette([..])           // swatch that opens a color picker
w::nav_bar("Settings").back("Home", Msg::Back).action(w::button("Done", Msg::Done))
w::date_picker(self.date, Msg::Date).monday_first(true)         // month grid, `w::Date`
```

* `search_field` takes a `TextField` like `text_input`; the × shows while there is text and sends an empty field.
* `color_well` keeps its open/closed state itself (per call site); every change in the popover goes to your message.
* `date_picker` shows the month of `date`; the arrows move the shown month (remembered per call site) and a click on a day sends `Date::new(y, m, d)`. `w::days_in_month(y, m)` and `Date::weekday()` (0 = Sunday) are exported.

## Action sheet and sheet

Modal overlays that rise from the bottom of the window; open them with `overlay_if`:

```rust
root.overlay_if(self.confirm, || {
    w::action_sheet("Delete this photo?", Msg::Cancel)
        .item("Delete", Msg::Delete).destructive()
        .item("Archive", Msg::Archive)
        .into_overlay()
})
.overlay_if(self.sheet, || w::sheet(content, Msg::CloseSheet).full().into_overlay())
```

`action_sheet` is a list of choices with a separate Cancel row (a tap outside also sends the cancel message). `sheet` is a half-height panel with a grabber (`.full()` for nearly the whole window, `.width(px)` default 560); a tap outside or on the grabber sends the close message.
