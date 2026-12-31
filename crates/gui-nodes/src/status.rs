//! What a node is doing right now, as the app tells the canvas to show it.

use crate::graph::NodeId;

/// The state of a node's computation. The app sets it with [`Canvas::set_status`]
/// (or all at once with [`Canvas::set_statuses`]); the canvas draws a mark on the node header and
/// colors the border of a failed or blocked node. It is not part of the graph: undo does not
/// touch it. The [`host::Scheduler`](crate::host::Scheduler) keeps one per node.
///
/// [`Canvas::set_status`]: crate::Canvas::set_status
/// [`Canvas::set_statuses`]: crate::Canvas::set_statuses
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// computed and up to date (nothing is drawn)
    Done,
    /// out of date and waiting to be asked for (a manual node whose input changed): a yellow dot
    Stale,
    /// waiting for its turn: an amber ring
    Pending,
    /// being computed; `Some(0..1)` draws a progress strip under the header
    Running(Option<f32>),
    /// the computation failed: a red dot and a red border; the message is for the app to show
    Failed(String),
    /// not computed because the node upstream failed or was cancelled: an orange ring and border
    Blocked(NodeId),
    /// the user cancelled it: a gray dot
    Cancelled,
}

impl Status {
    /// Whether the node's result is on its way (waiting or running).
    pub fn busy(&self) -> bool {
        matches!(self, Status::Pending | Status::Running(_))
    }
}
