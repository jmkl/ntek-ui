# Docking: split workspaces

`gui::dock` tiles a window into **areas** the way Blender does: split an area in two, drag the
border between them, give an area several **tabs**, fold it to its header, maximize it. The layout
is plain data that your app owns; the areas' contents are your own widgets.

```rust,ignore
use gui::dock::{dock, DockMsg, Workspace, Axis};

// state
ws: Workspace,

// setup: one area, then split it
let mut ws = Workspace::new(VIEWPORT);
let root = ws.areas()[0].id;
ws.split(root, Axis::Row, 0.75, PROPERTIES);        // new area on the right

// update
Msg::Dock(m) => self.ws.apply(&m),

// view
dock(&self.ws, Msg::Dock)
    .panel(VIEWPORT, "3D Viewport")                 // names for tabs and menus
    .panel(PROPERTIES, "Properties")
    .body(|panel, area| match panel {               // what each panel shows
        PROPERTIES => properties_view(),
        _ => viewport_view(),
    })
```

A **panel** is a number you choose (`PanelId`). The same panel may be open in several areas.
`body` is called with the panel and the area it is in, and returns any element: widgets, the node
editor (`div().size(full()).plug(editor.clone())`), a custom canvas. Their messages are your
own; only the dock's go through `Msg::Dock`.

## What the user can do

- **Drag a border** to resize (`DockMsg::Ratio`); a side never gets smaller than a header and
  about 48 px, and the ratio is kept between 3% and 97%.
- **Drag from a corner** (Blender's action zones; a small grip is drawn in each corner of an area):
  - *Inward* splits. The line follows the pointer, the half it sweeps over is tinted, and
    that half is the new area, on the corner's side. A drag of less than 8 px does nothing.
    Horizontal movement cuts vertically, vertical movement cuts horizontally.
  - *Outward*, across the border into the neighboring area, joins. The neighbor is dimmed with an
    arrow pointing into it: on release the area you dragged from takes its space and the
    neighbor is closed. Moving anywhere else (or back inside, under 8 px) and releasing does
    nothing.
  - Only an area's direct sibling can be joined (the two halves of one split), so the edges line
    up exactly. If the sibling is itself split into several areas, close or merge those first.
  - **Colors show who can join whom**: the two areas of a joinable pair share a tint (blue,
    amber, green, pink, violet, cyan in turn) on their headers and bodies. An area with no
    tint has no partner at the moment. `Workspace::sibling_pairs()` lists the pairs.
  - Messages: `CornerDown`, `CornerDrag`, `CornerUp`, `CornerCancel`; the logic is
    `Workspace::begin_corner`, `drag_corner`, `corner_intent`, `end_corner`, and the pure
    `corner_intent` function.
- **The three-bar button** in each header opens the area menu: Split Right, Split Down, Collapse,
  Maximize, Close Area, **Show** a panel here (Blender's editor-type switch), **New Tab** with a
  panel. A split area starts with the same panel as the one it came from.
- **Tabs** show when an area has more than one panel; click to switch, the × closes. Closing the
  last tab closes the area, except the last area of the window.
- A **folded** area keeps only its 28 px header; its sibling takes the space. A **maximized**
  area fills the window and the others are not built until it is restored.
- Entering an area with the pointer gives it the dock's focus (the accent border), see
  `Workspace::focus()`.

## Customizing the look

```rust,ignore
dock(&self.ws, Msg::Dock)
    .panel(CANVAS, "Canvas")
    .icon(CANVAS, icon_svg(include_str!("canvas.svg")))   // in front of the tab title
    .header_end(|panel, area| {                           // your own tools at the right end
        if panel == CANVAS { zoom_buttons() } else { div() }
    })
    .style(DockStyle {
        header: Some(rgb(0x1b1f27)),                      // None follows the theme
        focus: Some(rgb(0xf59e0b)),
        tint_pairs: false,                                // no colors for joinable areas
        ..DockStyle::default()
    })
```

- **Icons** are any `Icon` (an SVG through `icon_svg`). They are drawn as a mask in the tab's
  text color, so they follow `DockStyle::text` (active tab) and `DockStyle::muted` (inactive).
- **`DockStyle`** colors: `header`, `body` (also the active tab), `border`, `focus` (the focused
  area's outline and the split/join preview), `text`, `muted` (inactive tabs, menu button, corner
  grips). Each is optional and follows the theme when `None`.
- **Pair tints**: `tint_pairs` turns the joinable-pair colors on or off, `pair_colors` is the
  palette used in turn, `header_tint` / `body_tint` (0..1) set how strongly they show.
- **`header_end`** puts your element at the right end of every area's header, before the menu
  button. It is called with the panel the area shows, so the Canvas can have zoom buttons while
  the Layers list has none.
- Not customizable yet: the header height (`HEADER_H`, 28), the border thickness, the menu's
  contents (it is built from the panel names), the tab shape.

## Without the view

Everything the menu does is a method on `Workspace`: `split`, `close_area`, `set_ratio`,
`add_tab`, `close_tab`, `move_tab`, `set_panel`, `set_active`, `swap_areas`, `toggle_collapse`,
`toggle_maximize`, `find_panel`. `layout(w, h)` gives each area's rectangle with the same
arithmetic as the view, for tests or for placing things yourself.

## Saving the layout

```rust,ignore
let text = ws.snapshot();                 // "dock1 focus=2 max=- (H 0.75 (A 0 0 0 0) (A 1 0 0 2))"
let ws = Workspace::restore(&text)?;      // Err(SnapshotError) for anything malformed
```

Plain text, one line, versioned (`dock1`). Area ids are kept, split ids are renumbered. A focus
or maximized area that does not exist is dropped, never an error. Put it in your own settings
file; the library has no file format of its own.

## Limits

- Joining works only with the sibling area (see above); there is no gesture for swapping two
  areas, dragging a tab to another area (use `move_tab`) or floating areas.
- The pointer cursor over a corner is the plain pointer: `CursorIcon` has no crosshair.
- A header's first and last 12 px are reserved for the corner zones, so tabs start a little in.
- Collapse always folds the height (a folded area in a side-by-side split is a header strip).
- The dock's hover focus is not the keyboard focus of the widgets inside.

See `examples/dock`.
