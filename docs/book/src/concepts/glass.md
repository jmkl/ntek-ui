# Glass

A glass theme turns popups (menus, selects, dialogs, toasts) and the tab bar into blurred,
tinted, refracting panes over whatever is behind them: the window's own content or, with
`WindowOptions { desktop_glass: true, .. }`, the desktop.

```rust
theme::apply("glass");
```

Per element: `.glass()` (theme defaults) or `.glass_with(Glass { .. })`; `GlassParams` tunes blur,
tint, refraction, edge light and shadow; the gallery's Glass page has sliders for each. `backdrop_luma("name")` reports how
bright the picture behind a named glass element is, to choose light or dark text over it.

## Text that stays readable

Over a picture the right text color depends on what is behind the glass. Name the glass element
(so the renderer measures it) and give both colors:

```rust
div().glass().name("dock")
    .text_on_glass(rgb(0xffffff), rgb(0x0f172a))   // (over a dark backdrop, over a light one)
    .child(text("Dock"))
    .child(icon(home))
```

Every `text` and `icon` inside that sets no color of its own follows, and so do the built-in
widgets that color themselves from the theme: `label` / `heading` / `muted`, checkbox and radio
labels, ghost buttons, nav tabs and disclosure icons. Muted text keeps 65% of the chosen color
so it stays quieter; a disabled ghost button 40%. The switch happens around
a brightness of 0.5 with a small dead band (0.45 .. 0.55), so text doesn't flicker when the
picture sits near the middle. Unnamed glass counts as dark. A color you set yourself with
`.text_color(..)` always wins and ends the glass's say below it; solid and soft buttons keep
their fill and content color. `backdrop_luma("dock")` gives you the raw number (0 black .. 1 white) for
anything more elaborate.

## Try it in the gallery

The gallery's Glass page has a "Glass over the desktop" toggle (`window().set_desktop_glass(on)`).
Switched on, the window is left out of screen captures and a pane on the page frosts whatever
is behind the window; move the window over something colorful. The `hyperglass` example is the
same idea with the whole frameless window as the glass, and so is the gallery's Window page:
its Backdrop row switches between Opaque, Mica, Acrylic, Mica Alt and HyperGlass (the whole
window as glass over the desktop; the current choice is drawn solid). HyperGlass also switches to a translucent theme (`ThemeDef::translucent`, see Theming) so cards, panels, inputs and borders show the glass through them. The gallery's window is
composited by default; `GUI_TRANSPARENT=0` starts it plain. In your own app it is
`WindowOptions { transparent: true, .. }` (or `desktop_glass: true`).

For a whole glass look (window, materials, vibrancy, Regular/Clear variants, prominent
controls) see [HyperGlass](hyperglass.md).

## How the desktop is captured

Glass over the desktop needs a picture of what is behind your window. Two methods exist:

| | GDI (default) | Windows.Graphics.Capture |
|---|---|---|
| Works on | every Windows | Windows 10 1903+ |
| Cost | CPU copy of the whole virtual screen | GPU capture, one readback |
| Knows when nothing changed | no (compares bytes) | yes (frame events) |
| Extras | none | may draw a yellow border on Windows 10 (turned off where the OS allows, Windows 11) |

WGC is the default (the `wgc` cargo feature of `gui`, on by default). Force the old grab with
`GUI_CAPTURE=gdi`, or drop the extra `windows` dependency with
`gui = { default-features = false }`. If WGC can't start (old Windows, no GPU device), the
window quietly falls back to GDI and prints a line to stderr. While the screen is idle WGC
delivers no frames, so nothing is copied or compared; moving the window only moves the crop of
the last snapshot, so the blur never lags.

Measured on one machine: GDI about 40 ms per snapshot, WGC about 15 ms (paint 4-5 ms either way). To compare the two, run with
`GUI_TRACE=1`: the log shows `desktop capture: gdi` or `desktop capture: wgc` once, then
`desktop snapshot N ms` for each refresh. Both methods exclude your own window from the picture.

Status: the glass pipeline works on desktop snapshots; sliding lenses are on the roadmap.

A window created with `WindowOptions::transparent` is always cleared to transparent: paint your own root `bg(..)` unless a backdrop, desktop glass or HyperGlass is meant to show through (the gallery checks `window().backdrop()` and `hyper::active()`).

### A fully transparent window

`WindowOptions { transparent: true, .. }` gives a window with no color of its own: the renderer clears to transparent and nothing else is painted, so the desktop shows wherever your UI draws nothing. Add `div().size(full()).bg(color)` at the root for a colored window (or `.bg(color.with_alpha(0.8))` for a see-through tint). The gallery's Window page has a **Clear** button that removes its root background to show this.

A `transparent: true` window keeps DWM's client area extended over the whole window even with no backdrop (`Opaque`), otherwise DWM paints black where nothing is drawn; that was the black window seen after pressing Clear in the gallery.
