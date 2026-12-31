//! Blender-style workspaces: a window tiled into areas that you split, resize, tab and close.
//!
//! The layout is plain data ([`Workspace`]) that the app owns, like any other state. The view
//! ([`dock`]) draws it with the app's own widgets as area bodies and reports what the user did
//! as [`DockMsg`]s, which the app feeds back with [`Workspace::apply`]:
//!
//! ```ignore
//! // state
//! ws: Workspace,
//! // update
//! Msg::Dock(m) => self.ws.apply(&m),
//! // view
//! dock(&self.ws, Msg::Dock)
//!     .panel(PROPS, "Properties")
//!     .panel(NODES, "Node Editor")
//!     .body(|panel, _area| match panel { PROPS => props(), _ => nodes() })
//!     .into()
//! ```
//!
//! [`Workspace::snapshot`] and [`Workspace::restore`] save the layout as text.

#![warn(missing_docs)]

mod model;
mod view;

pub use model::{
    Area, AreaId, Axis, BORDER, Corner, CornerDrag, DEAD_ZONE, HEADER_H, Intent, MIN_RATIO, Node,
    PanelId, Rect, SnapshotError, Split, Workspace, corner_intent,
};
pub use view::{Dock, DockMsg, DockStyle, dock};
