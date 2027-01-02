//! An image viewport in the style of Photoshop's canvas: pan, zoom, fit and 1:1, a checkerboard
//! under the canvas, and a transform gizmo on the selection (eight scale handles, a rotate
//! handle, move; Shift, Alt and snapping like the image editors have them). Shift-click builds
//! a multi-selection; the gizmo then covers all of it and transforms it as one group.
//!
//! # What it does and does not do
//!
//! The viewport draws **one composited image** that the host gives it
//! ([`Viewport::set_image`]) and lays the gizmo over it. It does not composite layers itself:
//! blending, masks and rotated resampling are the host's job (on its own GPU path), and
//! the draw list has no rotated image anyway. The viewport only needs to know where each
//! layer *is* ([`LayerBox`]), so it can pick, select and transform them.
//!
//! A drag reports in two steps so undo stays sane: [`Event::Transforming`] while the pointer
//! moves (recomposite a cheap preview), then one [`Event::Committed`] on release (make the
//! undo step, recomposite exactly).
//!
//! ```ignore
//! let view = ImageView::<Msg>::new(1920.0, 1080.0).on_event(|e| Some(Msg::Canvas(e.clone())));
//! view.with(|v| {
//!     v.set_layers(vec![LayerBox::new(1, Xform::from_rect(100.0, 80.0, 640.0, 360.0))]);
//!     v.set_image(Some(composite));
//! });
//! // in `view`:
//! div().grow(1.0).plug(view.clone())
//! ```
//!
//! The zoom toolbar is ordinary widgets calling [`ImageView::with`]: `fit()`, `actual_size()`,
//! `zoom_by(1.25)`, and a label from [`Event::Zoomed`].
//!
//! # Controls
//!
//! | Input | Does |
//! |---|---|
//! | wheel | zoom about the pointer (Shift: pan sideways, Ctrl: pan up/down) |
//! | middle-drag, or left-drag on empty canvas | pan |
//! | click a layer | select it (the topmost visible one under the pointer) |
//! | shift-click a layer | toggle it in/out of a multi-selection |
//! | drag the body | move (Shift: one axis, Ctrl: no snapping); a selected layer drags the whole selection |
//! | drag a corner or edge | scale (the ratio is kept by default; Shift inverts; Alt: about the center) |
//! | drag the round handle | rotate (Shift: 15° steps) |
//! | arrows | nudge the selection 1 px (Shift: 10 px) |
//! | Esc | cancel the drag |
//! | `0` / Home, `1`, `+`, `-` | fit, 100 %, zoom in, zoom out |
//!
//! Limits: the pointer cursor does not change over handles (`CursorIcon` has no diagonal
//! arrows yet).

#![warn(missing_docs)]

mod geom;
mod view;

pub use geom::{
    GRAB, Gesture, Handle, MIN_SIZE, Mods, P, ROTATE_OFFSET, SCALE_HANDLES, View, Xform, ZOOM_MAX,
    ZOOM_MIN, handle_pos, hit, snap_delta, snap_move,
};
pub use view::{Event, Gizmo, ImageView, LayerBox, Viewport};
