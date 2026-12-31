# Image viewport: a Photoshop-style canvas

`gui::viewport` is the big canvas of an image editor: pan, zoom, fit and 1:1, a checkerboard
under the canvas, and a **transform gizmo** on the selected layer (eight scale handles, a rotate
handle, move). It is a plugin like the node editor, so pointer, wheel and key events never go
through `update` and `view` while the user works: only the events you ask for become messages.

```rust,ignore
use gui::viewport::{Event, ImageView, LayerBox, Xform};

// state
view: ImageView<Msg>,

// setup
let view = ImageView::new(1920.0, 1080.0).on_event(|e| Some(Msg::Canvas(*e)));
view.with(|v| {
    v.set_layers(vec![LayerBox::new(1, Xform::from_rect(100.0, 80.0, 640.0, 360.0))]);
    v.set_image(Some(composite));
});

// view
div().grow(1.0).h(full()).plug(self.view.clone())
```

## The host composites

The viewport draws **one image that you give it** (stretched over the canvas, so a reduced-size
preview works) and the gizmo over it. Blending, masks and rotated resampling are yours: they
belong on your own GPU path, and the draw list has no rotated image to do it with anyway. The
viewport only needs to know where each layer *is*: a [`LayerBox`] with an [`Xform`] (center,
size, rotation in image pixels), a `locked` flag and a `visible` flag. The last layer is on top
and is picked first.

## Two-step events

A drag must not flood the undo stack, so it reports twice:

| Event | When | You |
|---|---|---|
| `Transforming { id, xf }` | the pointer moves (and when Esc puts the layer back) | store `xf`, recomposite a cheap preview |
| `Committed { id, before, after }` | the pointer is released, or an arrow-key nudge | push one undo step, recomposite exactly |
| `Select(Option<id>)` | a click on a layer or on empty canvas | mirror it in your layer list |
| `Zoomed(z)` | wheel, fit, 1:1, ... | refresh the "100 %" label |

A click that does not move produces no `Committed`. To undo, put the `before` back with
`set_xform` (it sends no event) or `set_layers`.

## Controls

| Input | Does |
|---|---|
| wheel | zoom about the pointer; Shift pans sideways, Ctrl up/down |
| middle-drag, or left-drag on empty canvas | pan |
| click a layer | select the topmost visible one under the pointer |
| drag the body | move; Shift locks an axis, Ctrl turns snapping off |
| drag a corner or edge | scale; the ratio is kept by default, Shift inverts that, Alt scales about the center |
| drag the round handle | rotate; Shift snaps to 15° |
| arrows | nudge 1 px, Shift 10 px |
| Esc | cancel the drag |
| `0` / Home, `1`, `+`, `-` | fit, 100 %, zoom in, zoom out |

Moving an unrotated layer snaps its edges and center to the canvas edges and center (6 screen
px). Switch it off with `snap = false`; `keep_ratio = false` makes plain scaling free.

## The toolbar and inspector are yours

Zoom buttons are ordinary widgets calling `view.with(|v| v.fit())`, `actual_size()`,
`zoom_by(1.25)`, `zoom_to(2.0)`. The inspector's position, size and rotation fields read
`v.xform(id)` and write `v.set_xform(id, xf)` (then send your own `Committed` equivalent).
`to_image` and `to_screen` convert between viewport and image pixels, for overlays of your own.

## Limits

- No rotated image in the draw list, so layers are composited by the host (see above).
- The pointer cursor does not change over handles: `CursorIcon` has no diagonal arrows yet.
- One selected layer at a time; no multi-selection transform.

The `viewport` example is a complete host: a small CPU compositor with rotation, a layer list,
a zoom toolbar and undo from `Committed`.
