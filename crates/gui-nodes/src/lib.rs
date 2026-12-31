//! A node editor in the style of Blender's geometry nodes: boxes with typed sockets, wires
//! between them, pan and zoom, selection, undo.
//!
//! It is a **plugin** for an element, not a widget that rebuilds with the app's view:
//!
//! ```ignore
//! use gui::prelude::*;
//! use gui::nodes::{NodeEditor, Event};
//!
//! // in the state:  editor: NodeEditor<Msg>
//! let editor = NodeEditor::new(graph).on_event(|e| match e {
//!     Event::Linked { link, .. } => Some(Msg::Linked(*link)),
//!     _ => None,
//! });
//! // in view:
//! div().size(full()).plug(editor.clone())
//! ```
//!
//! The editor keeps its own state, handles pointer, wheel and keys itself and repaints
//! without running the app's `update`/`view`. The app hears only semantic [`Event`]s through
//! the callback, and can read or change the graph any time with [`NodeEditor::with`].
//!
//! Nodes can carry [`Field`]s (text, button, drop-down, color, image, number, toggle, or a
//! [`CustomWidget`] of the app's own), be reroutes, muted,
//! collapsed and resized, and inputs can be [`Socket::multi`].
//!
//! The add menu (Shift+A, right-click) comes from a [`Catalog`]; the optional [`flow`] layer adds
//! typed values, a registry of node definitions, an evaluator and standard nodes.
//!
//! - [`graph`]: the data (nodes, sockets, links) and the rules of a valid graph.
//! - [`Canvas`]: the interaction state machine; plain data in, [`Event`]s out.
//! - [`paint`]: the drawing, culled to what is visible.

#![warn(missing_docs)]

pub mod canvas;
pub mod catalog;
pub(crate) mod edit;
pub mod flow;
pub mod graph;
pub mod host;
pub mod paint;
pub mod plugin;
pub mod popup;
mod status;
pub mod view;

pub use canvas::{Canvas, Event, Hit};
pub use catalog::Catalog;
pub use graph::{
    Clip, Compat, CustomField, CustomWidget, Cycle, Dir, Field, FieldPointer, Graph, Link,
    LinkError, Node, NodeId, NodeSpec, Phase, Port, Role, Socket, SocketType, same_or_any,
};
pub use paint::Style;
pub use plugin::NodeEditor;
pub use status::Status;
pub use view::View;
