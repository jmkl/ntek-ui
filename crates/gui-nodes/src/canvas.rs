//! The canvas state machine: selection, dragging, linking, undo. Pure state: it takes pointer
//! positions in the canvas' own pixel space and returns semantic [`Event`]s. Nothing here
//! draws or knows about the UI tree, so it is easy to test and to drive from elsewhere.

use std::collections::HashMap;
use std::rc::Rc;

use gui_core::{Color, Key, KeyEvent, Modifiers, MouseButton};

use crate::catalog::Catalog;
use crate::edit::{self, Edit, NumRef};
use crate::graph::{
    Clip, Compat, Dir, Field, FieldPointer, Graph, Link, LinkError, Node, NodeId, NodeSpec, Phase,
    Port, Role, same_or_any,
};
use crate::popup;
use crate::status::Status;
use crate::view::{self, HEADER, PORT_R, View};

/// Font size of field text, graph units (also the size the painter uses).
pub(crate) const FONT: f32 = 12.0;
/// Line height of a text area, graph units.
pub(crate) const LINE_H: f32 = 15.0;
/// Text inset inside a text field, graph units.
pub(crate) const TEXT_PAD: (f32, f32) = (5.0, 3.0);

/// Width of `s` at `size`: measured when the UI lends a measurer (inside events), otherwise
/// estimated.
pub(crate) fn text_width(s: &str, size: f32) -> f32 {
    gui_core::with_text_measure(|m| m.measure(s, size).0)
        .unwrap_or_else(|| s.chars().count() as f32 * size * 0.55)
}

/// How many undo steps are kept.
const UNDO_DEPTH: usize = 64;
/// A drag shorter than this (px) is a click.
const DRAG_SLOP: f32 = 3.0;

/// Something the user did, for the host app. New kinds are added over time, so match with a
/// wildcard arm.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Event {
    /// The selection changed (the new selection).
    Selected(Vec<NodeId>),
    /// Nodes were dragged to a new place (they are in the graph already).
    Moved(Vec<NodeId>),
    /// A link was made; `replaced` is the link it displaced from that input.
    Linked {
        /// the new link
        link: Link,
        /// the link that fed the same input before
        replaced: Option<Link>,
    },
    /// A link was removed by the user.
    Unlinked(Link),
    /// A link was dropped on a socket it cannot connect to.
    LinkRefused {
        /// the socket the drag started from
        from: Port,
        /// the socket it was dropped on
        to: Port,
        /// why not
        error: LinkError,
    },
    /// A link drag was released on empty canvas: the place to offer "add a node here".
    LinkDropped {
        /// the socket the drag started from
        from: Port,
        /// the drop point, graph units
        at: (f32, f32),
    },
    /// Nodes (and the links they had) were deleted.
    Removed {
        /// the deleted nodes
        nodes: Vec<NodeId>,
        /// the links that went with them
        links: Vec<Link>,
    },
    /// A value bar changed.
    Value {
        /// the node
        node: NodeId,
        /// which input
        index: u16,
        /// the new value
        value: f32,
    },
    /// A node header was double-clicked.
    Activated(NodeId),
    /// Undo or redo replaced the graph: re-read it.
    Replaced,
    /// Nodes were wrapped into a group (Ctrl+G).
    Grouped {
        /// the new group node
        group: NodeId,
        /// the nodes that moved inside it (their ids there are new)
        nodes: Vec<NodeId>,
    },
    /// Groups were dissolved (Ctrl+Alt+G).
    Ungrouped {
        /// the dissolved groups
        groups: Vec<NodeId>,
        /// the nodes that came out
        nodes: Vec<NodeId>,
    },
    /// The view went inside a group (Tab, or double-click on its header). The canvas now
    /// shows and edits the group's own graph; [`Canvas::path`] names where it is.
    Entered(NodeId),
    /// The view came back out of a group (Tab). Its sockets now follow the interface.
    Exited(NodeId),
    /// A custom field changed its data. `done` is false while the gesture is going on (a
    /// preview) and true on its last change (the pointer was released); read the data from the
    /// graph ([`crate::graph::CustomField::get`]).
    Custom {
        /// the node
        node: NodeId,
        /// which field
        index: u16,
        /// the gesture is over
        done: bool,
    },
    /// A button field was pressed.
    Button {
        /// the node
        node: NodeId,
        /// which field
        index: u16,
    },
    /// A drop-down choice was made.
    Choice {
        /// the node
        node: NodeId,
        /// which field
        index: u16,
        /// the chosen option
        selected: usize,
    },
    /// A color field changed (sent while the picker is dragged).
    Color {
        /// the node
        node: NodeId,
        /// which field
        index: u16,
        /// the new color
        color: Color,
    },
    /// A text field changed (sent on every edit).
    Text {
        /// the node
        node: NodeId,
        /// which field
        index: u16,
        /// the new text
        value: String,
    },
    /// A number field changed (sent while it is dragged).
    Number {
        /// the node
        node: NodeId,
        /// which field
        index: u16,
        /// the new value
        value: f32,
    },
    /// A check box was flipped.
    Toggled {
        /// the node
        node: NodeId,
        /// which field
        index: u16,
        /// the new state
        value: bool,
    },
    /// Nodes were muted or unmuted (`M`); read [`Node::muted`].
    Muted(Vec<NodeId>),
    /// Nodes were collapsed or expanded (the header arrow, or `H`); read [`Node::collapsed`].
    Collapsed(Vec<NodeId>),
    /// A node was resized.
    Resized(NodeId),
    /// Nodes were added: pasted, duplicated, or picked from the add menu (read `Node::kind`).
    Added(Vec<NodeId>),
    /// A reroute was put on a wire (Shift+click on it).
    RerouteAdded {
        /// the reroute
        node: NodeId,
        /// the wire it was put on, now two wires
        replaced: Link,
    },
}

/// What is under a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// nothing
    Empty,
    /// a socket
    Port(Port),
    /// a value bar
    Value(NodeId, u16),
    /// a node's header
    Header(NodeId),
    /// a node's body
    Body(NodeId),
    /// a wire
    Link(Link),
    /// a control inside a node
    Field(NodeId, u16),
    /// the resize grip
    Resize(NodeId),
    /// the collapse arrow in a header
    Chevron(NodeId),
}

/// A group the view is inside of: what the canvas set aside to show the group's own graph.
struct Frame {
    /// the graph the group is in, with the group node's inside taken out
    parent: Graph,
    node: NodeId,
    view: View,
    selection: Vec<NodeId>,
    undo: Vec<Graph>,
    redo: Vec<Graph>,
    /// the inside as it was on entering, to see whether it changed
    before: Graph,
}

/// A number as the canvas edits it.
struct Num {
    value: f32,
    min: f32,
    max: f32,
    int: bool,
}

/// The gesture in progress.
#[derive(Clone, Debug, Default)]
pub(crate) enum Drag {
    #[default]
    None,
    Pan {
        start: (f32, f32),
        pan: (f32, f32),
    },
    Move {
        start: (f32, f32),
        origins: Vec<(NodeId, (f32, f32))>,
    },
    Link {
        from: Port,
        at: (f32, f32),
        snap: Option<Port>,
    },
    Box {
        start: (f32, f32),
        at: (f32, f32),
        base: Vec<NodeId>,
    },
    Resize {
        node: NodeId,
        start: (f32, f32),
        width: f32,
        extra: f32,
    },
    /// dragging a number widget; if the pointer never moves, releasing starts typing
    Num {
        r: NumRef,
        start_x: f32,
        start_val: f32,
        bar_px: f32,
        moved: bool,
    },
    Button {
        node: NodeId,
        index: u16,
    },
    /// a gesture on a custom field; one undo step if it changed anything
    Custom {
        node: NodeId,
        index: u16,
        prev: Box<Graph>,
        changed: bool,
    },
    /// dragging inside the color picker: the saturation/value square or the hue strip
    Picker {
        hue_strip: bool,
    },
    /// dragging to select text in the field being edited
    TextSelect,
    /// a right press that opens the context menu if it does not move
    RightClick {
        start: (f32, f32),
    },
}

/// A command in the node context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Duplicate,
    Copy,
    Cut,
    Delete,
    Mute,
    Collapse,
    Group,
    Ungroup,
    Enter,
    Exit,
}

impl Act {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Act::Duplicate => "Duplicate    Shift+D",
            Act::Copy => "Copy    Ctrl+C",
            Act::Cut => "Cut    Ctrl+X",
            Act::Delete => "Delete    X",
            Act::Mute => "Mute    M",
            Act::Collapse => "Collapse    H",
            Act::Group => "Group    Ctrl+G",
            Act::Ungroup => "Ungroup    Ctrl+Alt+G",
            Act::Enter => "Enter Group    Tab",
            Act::Exit => "Exit Group    Tab",
        }
    }
}

/// The add menu laid out: what the painter and the input code share.
pub(crate) struct AddMenu {
    pub main: popup::R,
    pub rows: Vec<MenuRow>,
    pub sub: Option<(popup::R, Vec<usize>)>,
    pub query: String,
    pub hover: usize,
    pub sub_hover: Option<usize>,
    pub cats: Vec<String>,
}

/// A row of the add menu's main list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuRow {
    Category(usize),
    Kind(usize),
}

/// A popup over the canvas.
#[derive(Clone, Debug)]
pub(crate) enum Popup {
    Dropdown {
        node: NodeId,
        field: u16,
        anchor: (f32, f32),
        width: f32,
        hover: Option<usize>,
    },
    Color {
        node: NodeId,
        field: u16,
        anchor: (f32, f32),
        hsv: (f32, f32, f32),
    },
    /// the add-node menu with its search box
    Add {
        anchor: (f32, f32),
        /// where the node goes, graph units
        at: (f32, f32),
        query: String,
        hover: usize,
        cat: Option<usize>,
        sub_hover: Option<usize>,
        /// a wire dragged out and dropped on empty canvas: connect the new node to it
        link_from: Option<Port>,
    },
    /// the node context menu
    Actions {
        anchor: (f32, f32),
        items: Vec<Act>,
        hover: Option<usize>,
    },
}

/// The editor's state: the graph, the view onto it, the selection and the gesture in progress.
pub struct Canvas {
    graph: Graph,
    /// pan and zoom
    pub view: View,
    selection: Vec<NodeId>,
    pub(crate) drag: Drag,
    pub(crate) hover: Hit,
    undo: Vec<Graph>,
    redo: Vec<Graph>,
    snap: Option<Graph>,
    changed: bool,
    dirty: bool,
    compat: Rc<Compat>,
    pub(crate) size: (f32, f32),
    mouse: (f32, f32),
    clicks: u32,
    pub(crate) popup: Option<Popup>,
    pub(crate) edit: Option<Edit>,
    popup_changed: bool,
    late: Option<Event>,
    stack: Vec<Frame>,
    catalog: Rc<Catalog>,
    clip: Clip,
    menu_on_link_drop: bool,
    statuses: HashMap<NodeId, Status>,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas::new(Graph::new())
    }
}

impl Canvas {
    /// A canvas over `graph`, wires allowed between equal types (and [`SocketType::ANY`]).
    ///
    /// [`SocketType::ANY`]: crate::SocketType::ANY
    pub fn new(graph: Graph) -> Canvas {
        Canvas {
            graph,
            view: View::default(),
            selection: Vec::new(),
            drag: Drag::None,
            hover: Hit::Empty,
            undo: Vec::new(),
            redo: Vec::new(),
            snap: None,
            changed: false,
            dirty: true,
            compat: Rc::new(same_or_any),
            size: (800.0, 600.0),
            mouse: (0.0, 0.0),
            clicks: 1,
            popup: None,
            edit: None,
            popup_changed: false,
            late: None,
            stack: Vec::new(),
            catalog: Rc::new(Catalog::new()),
            clip: Clip::default(),
            menu_on_link_drop: true,
            statuses: HashMap::new(),
        }
    }

    // ---- the app's side ------------------------------------------------------------------

    /// The graph.
    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    /// The graph, for the app to edit directly (no undo step; see [`Canvas::checkpoint`]).
    pub fn graph_mut(&mut self) -> &mut Graph {
        self.dirty = true;
        &mut self.graph
    }

    /// Replace the whole graph and forget the undo history.
    pub fn set_graph(&mut self, graph: Graph) {
        self.stack.clear();
        self.graph = graph;
        self.selection.clear();
        self.undo.clear();
        self.redo.clear();
        self.drag = Drag::None;
        self.dirty = true;
    }

    /// Show what `node` is doing (see [`Status`]). `Status::Done` clears the mark.
    pub fn set_status(&mut self, node: NodeId, status: Status) {
        let changed = if status == Status::Done {
            self.statuses.remove(&node).is_some()
        } else {
            self.statuses.insert(node, status.clone()) != Some(status)
        };
        self.dirty |= changed;
    }

    /// Replace every node's status at once (e.g. `canvas.set_statuses(sched.statuses())`).
    /// Nodes not listed, and `Done` ones, show no mark. Only the root graph shows marks: inside
    /// a group (where node ids are the group's own) none are drawn.
    pub fn set_statuses(&mut self, all: impl IntoIterator<Item = (NodeId, Status)>) {
        let new: HashMap<NodeId, Status> = all
            .into_iter()
            .filter(|(_, s)| *s != Status::Done)
            .collect();
        if new != self.statuses {
            self.statuses = new;
            self.dirty = true;
        }
    }

    /// The status last set for a node.
    pub fn status(&self, node: NodeId) -> Option<&Status> {
        self.statuses.get(&node)
    }

    /// Which types may connect (default: equal, or either is `ANY`).
    pub fn set_compat(
        &mut self,
        f: impl Fn(crate::SocketType, crate::SocketType) -> bool + 'static,
    ) {
        self.compat = Rc::new(f);
    }

    /// The kinds of node the add menu offers (Shift+A, right-click on empty canvas, and a wire
    /// dropped on empty canvas). With an empty catalog those open nothing.
    pub fn set_catalog(&mut self, catalog: Catalog) {
        self.catalog = Rc::new(catalog);
    }

    /// The add menu's catalog.
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Whether dropping a wire on empty canvas opens the add menu (default: yes), and the new
    /// node connects to the wire.
    pub fn set_menu_on_link_drop(&mut self, on: bool) {
        self.menu_on_link_drop = on;
    }

    /// The scale popups are drawn at: the zoom, limited, so they keep their proportion with
    /// the nodes without getting unusably small or huge.
    pub(crate) fn ui_scale(&self) -> f32 {
        self.view.zoom.clamp(0.6, 2.2)
    }

    /// Add a node as one undo step.
    pub fn add_node(&mut self, spec: NodeSpec) -> NodeId {
        self.checkpoint();
        self.dirty = true;
        self.graph.add(spec)
    }

    /// Remember the graph as it is now as an undo step, before the app edits it with
    /// [`Canvas::graph_mut`].
    pub fn checkpoint(&mut self) {
        self.push_undo(self.graph.clone());
    }

    /// The selected nodes, in selection order.
    pub fn selection(&self) -> &[NodeId] {
        &self.selection
    }

    /// Select exactly these nodes (ids that are not in the graph are ignored).
    pub fn select(&mut self, ids: impl IntoIterator<Item = NodeId>) {
        self.selection = ids
            .into_iter()
            .filter(|i| self.graph.node(*i).is_some())
            .collect();
        self.dirty = true;
    }

    /// Whether the picture changed since the last call, so it needs painting again.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Ask for a repaint.
    pub fn touch(&mut self) {
        self.dirty = true;
    }

    /// The compatibility rule.
    pub fn compat(&self) -> &Compat {
        &*self.compat
    }

    /// Fit every node in the view (zoom is never raised above 1).
    pub fn frame_all(&mut self) {
        let Some((x0, y0, x1, y1)) = self.graph.bounds(view::node_h) else {
            self.view = View::default();
            self.dirty = true;
            return;
        };
        let margin = 40.0;
        let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        let z = ((self.size.0 - 2.0 * margin) / w)
            .min((self.size.1 - 2.0 * margin) / h)
            .clamp(view::ZOOM_MIN, 1.0);
        self.view.zoom = z;
        self.view.pan = (
            (self.size.0 - w * z) * 0.5 - x0 * z,
            (self.size.1 - h * z) * 0.5 - y0 * z,
        );
        self.dirty = true;
    }

    /// Step back one change; `Some(Event::Replaced)` if there was one.
    pub fn undo(&mut self) -> Option<Event> {
        let g = self.undo.pop()?;
        let cur = std::mem::replace(&mut self.graph, g);
        self.redo.push(cur);
        self.after_replace();
        Some(Event::Replaced)
    }

    /// Step forward again.
    pub fn redo(&mut self) -> Option<Event> {
        let g = self.redo.pop()?;
        let cur = std::mem::replace(&mut self.graph, g);
        self.undo.push(cur);
        self.after_replace();
        Some(Event::Replaced)
    }

    fn after_replace(&mut self) {
        self.edit = None;
        self.popup = None;
        self.selection.retain(|i| self.graph.node(*i).is_some());
        self.drag = Drag::None;
        self.snap = None;
        self.dirty = true;
    }

    fn push_undo(&mut self, g: Graph) {
        self.undo.push(g);
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    // ---- hit testing ---------------------------------------------------------------------

    /// What is at canvas point `p` (px).
    pub fn hit(&self, p: (f32, f32)) -> Hit {
        let z = self.view.zoom;
        let reach = ((PORT_R + 4.0) * z).max(8.0);
        for n in self.graph.nodes().rev() {
            if !n.reroute && !n.collapsed {
                for (dir, count) in [(Dir::In, n.inputs.len()), (Dir::Out, n.outputs.len())] {
                    for i in 0..count {
                        let port = Port {
                            node: n.id,
                            dir,
                            index: i as u16,
                        };
                        let s = self.view.to_screen(view::port_pos(n, port));
                        if (p.0 - s.0).hypot(p.1 - s.1) <= reach {
                            return Hit::Port(port);
                        }
                    }
                }
            }
            let (x, y) = self.view.to_screen(n.pos);
            let (w, h) = (n.width * z, view::node_h(n) * z);
            if p.0 < x || p.0 > x + w || p.1 < y || p.1 > y + h {
                continue;
            }
            if view::resizable(n) && p.0 > x + w - view::GRIP && p.1 > y + h - view::GRIP {
                return Hit::Resize(n.id);
            }
            if n.reroute {
                return Hit::Body(n.id);
            }
            if p.1 < y + HEADER * z {
                return if p.0 < x + 22.0 * z {
                    Hit::Chevron(n.id)
                } else {
                    Hit::Header(n.id)
                };
            }
            for (i, s) in n.inputs.iter().enumerate() {
                let port = Port {
                    node: n.id,
                    dir: Dir::In,
                    index: i as u16,
                };
                if s.value.is_some() && !self.graph.is_linked(port) {
                    let (bx, by, bw, bh) = view::value_bar(n, i);
                    let (sx, sy) = self.view.to_screen((bx, by));
                    if p.0 >= sx && p.0 <= sx + bw * z && p.1 >= sy && p.1 <= sy + bh * z {
                        return Hit::Value(n.id, i as u16);
                    }
                }
            }
            for i in 0..n.fields.len() {
                let (fx, fy, fw, fh) = view::field_rect(n, i);
                let (sx, sy) = self.view.to_screen((fx, fy));
                if p.0 >= sx && p.0 <= sx + fw * z && p.1 >= sy && p.1 <= sy + fh * z {
                    return Hit::Field(n.id, i as u16);
                }
            }
            return Hit::Body(n.id);
        }
        for l in self.graph.links() {
            if let Some(c) = self.wire(*l) {
                let pts = view::segments(&c);
                let mut prev = c[0];
                for k in 1..=pts {
                    let q = view::bezier_at(&c, k as f32 / pts as f32);
                    if view::dist_seg(p, prev, q) <= 6.0 {
                        return Hit::Link(*l);
                    }
                    prev = q;
                }
            }
        }
        Hit::Empty
    }

    /// A link's control points in canvas px. Several links into a multi-input fan out a little
    /// along it so they can be told apart.
    pub(crate) fn wire(&self, l: Link) -> Option<[(f32, f32); 4]> {
        let a = self.graph.node(l.from.node)?;
        let b = self.graph.node(l.to.node)?;
        let z = self.view.zoom;
        let from = self.view.to_screen(view::port_pos(a, l.from));
        let mut to = self.view.to_screen(view::port_pos(b, l.to));
        if self.graph.socket(l.to).is_some_and(|s| s.multi) {
            let all: Vec<Link> = self.graph.links_into(l.to).collect();
            if let Some(k) = all.iter().position(|x| *x == l) {
                to.1 += (k as f32 - (all.len() as f32 - 1.0) * 0.5) * 4.0 * z;
            }
        }
        Some(view::bezier(from, to, z))
    }

    fn is_selected(&self, id: NodeId) -> bool {
        self.selection.contains(&id)
    }

    fn set_selection(&mut self, sel: Vec<NodeId>) -> Option<Event> {
        self.dirty = true;
        if sel == self.selection {
            return None;
        }
        self.selection = sel;
        Some(Event::Selected(self.selection.clone()))
    }

    /// Make `id` the selection unless it already is part of it, and bring it to the front.
    fn focus_node(&mut self, id: NodeId) -> Option<Event> {
        self.graph.raise(id);
        if self.is_selected(id) {
            None
        } else {
            self.set_selection(vec![id])
        }
    }

    // ---- popups and text editing ---------------------------------------------------------

    /// Where the pointer is, canvas px.
    pub(crate) fn mouse_pos(&self) -> (f32, f32) {
        self.mouse
    }

    /// The left edge of a number widget, graph units.
    pub(crate) fn num_origin(&self, r: NumRef) -> Option<f32> {
        self.num_rect(r).map(|b| b.0)
    }

    /// The popup's boxes, if one is open.
    pub(crate) fn dropdown_box(&self) -> Option<(popup::R, usize)> {
        let Some(Popup::Dropdown {
            node,
            field,
            anchor,
            width,
            ..
        }) = &self.popup
        else {
            return None;
        };
        let n = self.graph.node(*node)?;
        let Field::Dropdown { options, .. } = n.fields.get(*field as usize)? else {
            return None;
        };
        Some((
            popup::dropdown_rect(
                *anchor,
                (*width, view::FIELD_H * self.view.zoom),
                options.len(),
                self.size,
                self.ui_scale(),
            ),
            options.len(),
        ))
    }

    pub(crate) fn color_box(&self) -> Option<popup::ColorLayout> {
        let Some(Popup::Color { anchor, .. }) = &self.popup else {
            return None;
        };
        Some(popup::color_layout(
            *anchor,
            view::FIELD_H * self.view.zoom,
            self.size,
            self.ui_scale(),
        ))
    }

    fn close_popup(&mut self) {
        if self.popup.take().is_some() {
            self.popup_changed = false;
            if matches!(self.drag, Drag::Picker { .. }) {
                self.drag = Drag::None;
            }
            self.dirty = true;
        }
    }

    fn field_anchor(&self, node: NodeId, i: u16) -> Option<((f32, f32), f32)> {
        let n = self.graph.node(node)?;
        let (fx, fy, fw, fh) = view::field_rect(n, i as usize);
        let (sx, sy) = self.view.to_screen((fx, fy + fh));
        Some(((sx, sy), fw * self.view.zoom))
    }

    fn open_popup(&mut self, node: NodeId, i: u16) {
        let Some((anchor, width)) = self.field_anchor(node, i) else {
            return;
        };
        let Some(n) = self.graph.node(node) else {
            return;
        };
        self.popup_changed = false;
        self.popup = match n.fields.get(i as usize) {
            Some(Field::Dropdown { .. }) => Some(Popup::Dropdown {
                node,
                field: i,
                anchor,
                width,
                hover: None,
            }),
            Some(Field::Color(c)) => Some(Popup::Color {
                node,
                field: i,
                anchor,
                hsv: popup::to_hsv(*c),
            }),
            _ => None,
        };
        self.dirty = true;
    }

    /// A press while a popup is open. Always consumed.
    fn popup_down(&mut self, p: (f32, f32)) -> Option<Event> {
        if matches!(self.popup, Some(Popup::Add { .. })) {
            return self.add_menu_down(p);
        }
        if matches!(self.popup, Some(Popup::Actions { .. })) {
            return self.actions_down(p);
        }
        if let Some((r, n)) = self.dropdown_box() {
            let Some(Popup::Dropdown { node, field, .. }) = self.popup.clone() else {
                return None;
            };
            let pick = popup::dropdown_at(r, n, p, self.ui_scale());
            self.close_popup();
            let sel = pick?;
            let prev = self.graph.clone();
            if let Some(Field::Dropdown { selected, .. }) = self
                .graph
                .node_mut(node)
                .and_then(|n| n.fields.get_mut(field as usize))
            {
                if *selected != sel {
                    *selected = sel;
                    self.push_undo(prev);
                    return Some(Event::Choice {
                        node,
                        index: field,
                        selected: sel,
                    });
                }
            }
            return None;
        }
        if let Some(l) = self.color_box() {
            if !popup::inside(l.panel, p) {
                self.close_popup();
                return None;
            }
            if let Some(i) = l.swatches.iter().position(|r| popup::inside(*r, p)) {
                let c = gui_core::rgb(popup::PRESETS[i]);
                if let Some(Popup::Color { hsv, .. }) = &mut self.popup {
                    *hsv = popup::to_hsv(c);
                }
                return self.apply_color(c);
            }
            if popup::inside(l.sv, p) {
                self.drag = Drag::Picker { hue_strip: false };
                return self.picker_drag(p);
            }
            if popup::inside(l.hue, p) {
                self.drag = Drag::Picker { hue_strip: true };
                return self.picker_drag(p);
            }
            self.dirty = true;
        }
        None
    }

    fn picker_drag(&mut self, p: (f32, f32)) -> Option<Event> {
        let l = self.color_box()?;
        let Drag::Picker { hue_strip } = self.drag else {
            return None;
        };
        let Some(Popup::Color { hsv, .. }) = &mut self.popup else {
            return None;
        };
        if hue_strip {
            hsv.0 = ((p.0 - l.hue.0) / l.hue.2).clamp(0.0, 1.0) * 360.0;
        } else {
            hsv.1 = ((p.0 - l.sv.0) / l.sv.2).clamp(0.0, 1.0);
            hsv.2 = 1.0 - ((p.1 - l.sv.1) / l.sv.3).clamp(0.0, 1.0);
        }
        let c = popup::hsv(hsv.0, hsv.1, hsv.2);
        self.apply_color(c)
    }

    fn apply_color(&mut self, c: Color) -> Option<Event> {
        let Some(Popup::Color { node, field, .. }) = self.popup else {
            return None;
        };
        let prev = self.graph.clone();
        let slot = self
            .graph
            .node_mut(node)
            .and_then(|n| n.fields.get_mut(field as usize))?;
        let Field::Color(cur) = slot else { return None };
        if *cur == c {
            return None;
        }
        *cur = c;
        if !self.popup_changed {
            self.popup_changed = true;
            self.push_undo(prev);
        }
        self.dirty = true;
        Some(Event::Color {
            node,
            index: field,
            color: c,
        })
    }

    /// Start editing text field `i` of `node`, the caret at graph point `at` (None: the end).
    fn begin_edit(&mut self, node: NodeId, i: u16, at: Option<(f32, f32)>) {
        self.commit_edit_late();
        let Some(n) = self.graph.node(node) else {
            return;
        };
        let Some(Field::Text {
            value, multiline, ..
        }) = n.fields.get(i as usize)
        else {
            return;
        };
        let before = value.clone();
        let (fx, fy, _, _) = view::field_rect(n, i as usize);
        let cursor = at
            .map(|g| self.caret_at((fx, fy), *multiline, value, g, (0.0, 0.0)))
            .unwrap_or_else(|| edit::len(value));
        self.edit = Some(Edit {
            node,
            field: i,
            num: None,
            buf: String::new(),
            hist: Vec::new(),
            redo: Vec::new(),
            last: 0,
            cursor,
            before,
            snap: self.graph.clone(),
            caret: (0.0, 0),
            scroll: (0.0, 0.0),
            anchor: None,
            sel: Vec::new(),
        });
        self.refresh_caret();
        self.dirty = true;
    }

    /// Start typing a number into its widget, everything selected.
    fn begin_num_edit(&mut self, r: NumRef) {
        self.commit_edit_late();
        let Some(m) = self.num(r) else { return };
        let (NumRef::Socket(node, field) | NumRef::Field(node, field)) = r;
        let buf = view::fmt_edit(m.value, m.int);
        self.edit = Some(Edit {
            node,
            field,
            num: Some(r),
            cursor: edit::len(&buf),
            before: buf.clone(),
            buf,
            hist: Vec::new(),
            redo: Vec::new(),
            last: 0,
            snap: self.graph.clone(),
            caret: (0.0, 0),
            scroll: (0.0, 0.0),
            anchor: Some(0),
            sel: Vec::new(),
        });
        self.refresh_caret();
        self.dirty = true;
    }

    /// The number behind a widget.
    fn num(&self, r: NumRef) -> Option<Num> {
        match r {
            NumRef::Socket(node, i) => {
                let s = self.graph.node(node)?.inputs.get(i as usize)?;
                Some(Num {
                    value: s.value?,
                    min: s.range.0,
                    max: s.range.1,
                    int: s.int,
                })
            }
            NumRef::Field(node, i) => match self.graph.node(node)?.fields.get(i as usize)? {
                Field::Number {
                    value,
                    min,
                    max,
                    int,
                    ..
                } => Some(Num {
                    value: *value,
                    min: *min,
                    max: *max,
                    int: *int,
                }),
                _ => None,
            },
        }
    }

    /// The widget's box, graph units.
    fn num_rect(&self, r: NumRef) -> Option<(f32, f32, f32, f32)> {
        match r {
            NumRef::Socket(node, i) => Some(view::value_bar(self.graph.node(node)?, i as usize)),
            NumRef::Field(node, i) => Some(view::field_rect(self.graph.node(node)?, i as usize)),
        }
    }

    /// Set a number (clamped to its range, rounded if it is an integer). The event if it
    /// changed.
    fn num_set(&mut self, r: NumRef, v: f32) -> Option<Event> {
        let m = self.num(r)?;
        let mut v = if m.max > m.min {
            v.clamp(m.min, m.max)
        } else {
            v
        };
        if m.int {
            v = v.round();
        }
        if v == m.value || !v.is_finite() {
            return None;
        }
        self.dirty = true;
        match r {
            NumRef::Socket(node, i) => {
                self.graph.node_mut(node)?.inputs.get_mut(i as usize)?.value = Some(v);
                Some(Event::Value {
                    node,
                    index: i,
                    value: v,
                })
            }
            NumRef::Field(node, i) => {
                let Field::Number { value, .. } =
                    self.graph.node_mut(node)?.fields.get_mut(i as usize)?
                else {
                    return None;
                };
                *value = v;
                Some(Event::Number {
                    node,
                    index: i,
                    value: v,
                })
            }
        }
    }

    /// A press on a number widget: the arrows step, the middle starts a drag (which becomes
    /// typing if the pointer never moves), a press while typing places the caret.
    fn press_num(
        &mut self,
        r: NumRef,
        p: (f32, f32),
        mods: Modifiers,
        clicks: u32,
    ) -> Option<Event> {
        if matches!(&self.edit, Some(e) if e.num == Some(r)) {
            self.click_edit(p, mods, clicks);
            return None;
        }
        let (bx, _, bw, _) = self.num_rect(r)?;
        let m = self.num(r)?;
        let x = self.view.to_graph(p).0 - bx;
        let sign = match view::num_zone(bw, x) {
            view::NumZone::Dec => -1.0,
            view::NumZone::Inc => 1.0,
            view::NumZone::Mid => {
                self.drag = Drag::Num {
                    r,
                    start_x: p.0,
                    start_val: m.value,
                    bar_px: (bw * self.view.zoom).max(1.0),
                    moved: false,
                };
                return None;
            }
        };
        let k = if mods.ctrl {
            10.0
        } else if mods.shift {
            0.1
        } else {
            1.0
        };
        let step = view::num_step(m.min, m.max, m.int) * k;
        let step = if m.int { step.max(1.0) } else { step };
        let ev = self.num_set(r, m.value + sign * step);
        // the snapshot from the press becomes the undo step when the button is released
        self.changed = ev.is_some();
        ev
    }

    /// The char index nearest graph point `g` in a text box whose top-left is `origin`.
    fn caret_at(
        &self,
        origin: (f32, f32),
        multiline: bool,
        value: &str,
        g: (f32, f32),
        scroll: (f32, f32),
    ) -> usize {
        let line = if multiline {
            (((g.1 - origin.1 - TEXT_PAD.1 + scroll.1) / LINE_H)
                .floor()
                .max(0.0)) as usize
        } else {
            0
        };
        let text = value.split('\n').nth(line).unwrap_or("");
        let want = g.0 - origin.0 - TEXT_PAD.0 + scroll.0;
        let mut col = 0;
        let mut prev = 0.0;
        for k in 1..=edit::len(text) {
            let w = text_width(&text.chars().take(k).collect::<String>(), FONT);
            if want < (prev + w) * 0.5 {
                break;
            }
            prev = w;
            col = k;
        }
        edit::index_of(value, line, col)
    }

    /// The box (graph units) and line mode of the text being edited.
    fn edit_geom(&self) -> Option<((f32, f32, f32, f32), bool)> {
        let e = self.edit.as_ref()?;
        let n = self.graph.node(e.node)?;
        match e.num {
            Some(r) => Some((self.num_rect(r)?, false)),
            None => match n.fields.get(e.field as usize)? {
                Field::Text { multiline, .. } => {
                    Some((view::field_rect(n, e.field as usize), *multiline))
                }
                _ => None,
            },
        }
    }

    /// The text being edited.
    fn edit_text(&self) -> Option<&str> {
        let e = self.edit.as_ref()?;
        if e.num.is_some() {
            return Some(&e.buf);
        }
        match self.graph.node(e.node)?.fields.get(e.field as usize)? {
            Field::Text { value, .. } => Some(value),
            _ => None,
        }
    }

    /// A press inside the text being edited: put the caret there (a double click selects the
    /// word, Shift extends the selection) and start a drag-select.
    fn click_edit(&mut self, p: (f32, f32), mods: Modifiers, clicks: u32) {
        let g = self.view.to_graph(p);
        let Some(((fx, fy, _, _), ml)) = self.edit_geom() else {
            return;
        };
        let Some(e) = &self.edit else { return };
        let Some(value) = self.edit_text() else {
            return;
        };
        let cur = self.caret_at((fx, fy), ml, value, g, e.scroll);
        let word = (clicks >= 2).then(|| edit::word_at(value, cur));
        if let Some(e) = &mut self.edit {
            let before = e.cursor;
            e.anchor = match (word, mods.shift) {
                (Some((a, _)), _) => Some(a),
                (None, true) => Some(e.anchor.unwrap_or(before)),
                (None, false) => Some(cur),
            };
            e.cursor = word.map_or(cur, |w| w.1);
        }
        self.refresh_caret();
        self.drag = Drag::TextSelect;
        self.snap = None;
    }

    /// Recompute where the caret is, the selection spans, and scroll to keep the caret in view.
    fn refresh_caret(&mut self) {
        let Some(e) = &self.edit else { return };
        let Some(((_, _, fw, fh), multiline)) = self.edit_geom() else {
            return;
        };
        let Some(value) = self.edit_text() else {
            return;
        };
        let (line, col) = edit::line_col(value, e.cursor);
        let text = value.split('\n').nth(line).unwrap_or("");
        let x = text_width(&text.chars().take(col).collect::<String>(), FONT);
        let inner_w = fw - 2.0 * TEXT_PAD.0;
        let sx = (x - inner_w + 2.0).max(0.0);
        let sy = if multiline {
            ((line as f32 + 1.0) * LINE_H - (fh - 2.0 * TEXT_PAD.1)).max(0.0)
        } else {
            0.0
        };
        let mut spans = Vec::new();
        if let Some((a, b)) = e.range() {
            let (la, ca) = edit::line_col(value, a);
            let (lb, cb) = edit::line_col(value, b);
            for (l, t) in value.split('\n').enumerate() {
                if l < la || l > lb {
                    continue;
                }
                let from = if l == la { ca } else { 0 };
                let to = if l == lb { cb } else { edit::len(t) };
                let w = |k: usize| text_width(&t.chars().take(k).collect::<String>(), FONT);
                // a selected line break shows as a little extra width
                let extra = if l < lb { 4.0 } else { 0.0 };
                spans.push((l, w(from), w(to) + extra));
            }
        }
        if let Some(e) = &mut self.edit {
            e.caret = (x, line);
            e.scroll = (sx, sy);
            e.sel = spans;
        }
    }

    fn edit_value(&mut self) -> Option<&mut String> {
        let e = self.edit.as_ref()?;
        if e.num.is_some() {
            return self.edit.as_mut().map(|e| &mut e.buf);
        }
        let (node, field) = (e.node, e.field);
        match self.graph.node_mut(node)?.fields.get_mut(field as usize)? {
            Field::Text { value, .. } => Some(value),
            _ => None,
        }
    }

    /// The `Text` event for the text field being edited (numbers report when committed).
    fn text_event(&self) -> Option<Event> {
        let e = self.edit.as_ref()?;
        if e.num.is_some() {
            return None;
        }
        match self.graph.node(e.node)?.fields.get(e.field as usize)? {
            Field::Text { value, .. } => Some(Event::Text {
                node: e.node,
                index: e.field,
                value: value.clone(),
            }),
            _ => None,
        }
    }

    /// Finish the edit, keeping what was typed (one undo step if it changed anything). A typed
    /// number gives its event here; text was reported as it was typed.
    pub fn commit_edit(&mut self) -> Option<Event> {
        let e = self.edit.take()?;
        self.dirty = true;
        if let Some(r) = e.num {
            let v = e
                .buf
                .trim()
                .replace(',', ".")
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite())?;
            let ev = self.num_set(r, v)?;
            self.push_undo(e.snap);
            return Some(ev);
        }
        let now = match self
            .graph
            .node(e.node)
            .and_then(|n| n.fields.get(e.field as usize))
        {
            Some(Field::Text { value, .. }) => value.clone(),
            _ => return None,
        };
        if now != e.before {
            self.push_undo(e.snap);
        }
        None
    }

    /// [`Canvas::commit_edit`] from a place that has no event to return: the event is held and
    /// goes out with the next one the plugin reports.
    fn commit_edit_late(&mut self) {
        if let Some(ev) = self.commit_edit() {
            self.late.get_or_insert(ev);
        }
    }

    /// An event the canvas could not return where it happened (see `commit_edit_late`).
    pub fn take_late(&mut self) -> Option<Event> {
        self.late.take()
    }

    fn cancel_edit(&mut self) -> Option<Event> {
        let e = self.edit.take()?;
        self.dirty = true;
        if e.num.is_some() {
            return None;
        }
        let (node, index, before) = (e.node, e.field, e.before.clone());
        if let Some(Field::Text { value, .. }) = self
            .graph
            .node_mut(node)
            .and_then(|n| n.fields.get_mut(index as usize))
        {
            if *value != before {
                *value = before.clone();
                return Some(Event::Text {
                    node,
                    index,
                    value: before,
                });
            }
        }
        None
    }

    /// Whether a text field or a number has the keyboard.
    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }

    /// A typed character (goes to the text field being edited, or the add menu's search box).
    pub fn char_input(&mut self, c: char) -> Option<Event> {
        if c.is_control() {
            return None;
        }
        if let Some(Popup::Add {
            query,
            hover,
            cat,
            sub_hover,
            ..
        }) = &mut self.popup
        {
            query.push(c);
            *hover = 0;
            *cat = None;
            *sub_hover = None;
            self.dirty = true;
            return None;
        }
        let e = self.edit.as_ref()?;
        // a number takes digits and the few signs a number is written with
        if e.num.is_some() && !(c.is_ascii_digit() || ".,-+eE".contains(c)) {
            return None;
        }
        let (mut cur, range) = (e.cursor, e.range());
        let text = self.edit_value()?.clone();
        if let Some(e) = &mut self.edit {
            // typing over a selection starts a step of its own; the letters after it join it
            e.remember(&text, cur, if range.is_some() { 0 } else { 1 });
            e.last = 1;
        }
        let v = self.edit_value()?;
        if let Some((a, b)) = range {
            edit::delete_range(v, a, b);
            cur = a;
        }
        edit::insert(v, &mut cur, c);
        self.finish_edit_step(cur)
    }

    fn finish_edit_step(&mut self, cursor: usize) -> Option<Event> {
        if let Some(e) = &mut self.edit {
            e.cursor = cursor;
            e.anchor = None;
        }
        self.refresh_caret();
        self.dirty = true;
        self.text_event()
    }

    /// The selected text of the field being edited.
    fn selected_text(&self) -> Option<String> {
        let (a, b) = self.edit.as_ref()?.range()?;
        Some(edit::slice(self.edit_text()?, a, b))
    }

    /// Drag-select: move the caret to graph point under canvas point `p`, keeping the anchor.
    fn text_select_to(&mut self, p: (f32, f32)) {
        let Some(((fx, fy, _, _), ml)) = self.edit_geom() else {
            return;
        };
        let Some(e) = &self.edit else { return };
        let Some(value) = self.edit_text() else {
            return;
        };
        let g = self.view.to_graph(p);
        let cur = self.caret_at((fx, fy), ml, value, g, e.scroll);
        if let Some(e) = &mut self.edit {
            e.anchor.get_or_insert(e.cursor);
            e.cursor = cur;
        }
        self.refresh_caret();
        self.dirty = true;
    }

    fn edit_key(&mut self, ke: &KeyEvent) -> Option<Event> {
        let (mut cur, multiline, range, anchor) = {
            let (_, ml) = self.edit_geom()?;
            let e = self.edit.as_ref()?;
            (e.cursor, ml, e.range(), e.anchor)
        };
        let text = match self.edit_value() {
            Some(v) => v.clone(),
            None => {
                self.edit = None;
                return None;
            }
        };
        let len = edit::len(&text);
        let (ctrl, shift) = (ke.mods.ctrl, ke.mods.shift);
        let mut new_anchor = None; // None: the selection is cleared
        let mut edited = false;
        // remember the text before an edit that changes it, so Ctrl+Z can bring it back
        macro_rules! remember {
            ($kind:expr) => {
                if let Some(e) = &mut self.edit {
                    e.remember(&text, cur, $kind);
                }
            };
        }
        match ke.key {
            Key::Escape => return self.cancel_edit(),
            Key::Enter if !multiline || ctrl => return self.commit_edit(),
            Key::Tab => return self.commit_edit(),
            Key::Char('y') if ctrl => {
                let step = self.edit.as_mut()?.redo(&text, cur);
                if let Some((t, c)) = step {
                    *self.edit_value()? = t;
                    cur = c;
                    edited = true;
                }
            }
            Key::Char('z') if ctrl && shift => {
                let step = self.edit.as_mut()?.redo(&text, cur);
                if let Some((t, c)) = step {
                    *self.edit_value()? = t;
                    cur = c;
                    edited = true;
                }
            }
            Key::Char('z') if ctrl => {
                let step = self.edit.as_mut()?.undo(&text, cur);
                if let Some((t, c)) = step {
                    *self.edit_value()? = t;
                    cur = c;
                    edited = true;
                }
            }
            Key::Char('a') if ctrl => {
                new_anchor = Some(0);
                cur = len;
            }
            Key::Char('c') | Key::Char('x') if ctrl => {
                if let Some(t) = self.selected_text() {
                    gui_core::set_clipboard_text(&t);
                    if ke.key == Key::Char('x') {
                        let (a, b) = range?;
                        remember!(0);
                        edit::delete_range(self.edit_value()?, a, b);
                        cur = a;
                        edited = true;
                    } else {
                        new_anchor = anchor;
                    }
                } else {
                    new_anchor = anchor;
                }
            }
            Key::Char('v') if ctrl => {
                let clip = gui_core::clipboard_text()?.replace('\r', "");
                let clip = if multiline {
                    clip
                } else {
                    clip.replace('\n', " ")
                };
                remember!(0);
                let v = self.edit_value()?;
                if let Some((a, b)) = range {
                    edit::delete_range(v, a, b);
                    cur = a;
                }
                edit::insert_str(v, &mut cur, &clip);
                edited = true;
            }
            Key::Enter => {
                remember!(0);
                let v = self.edit_value()?;
                if let Some((a, b)) = range {
                    edit::delete_range(v, a, b);
                    cur = a;
                }
                edit::insert(v, &mut cur, '\n');
                edited = true;
            }
            Key::Backspace | Key::Delete => {
                let backward = ke.key == Key::Backspace;
                if range.is_some() {
                    remember!(0);
                } else if (backward && cur > 0) || (!backward && cur < len) {
                    remember!(2);
                }
                let v = self.edit_value()?;
                if let Some((a, b)) = range {
                    edit::delete_range(v, a, b);
                    cur = a;
                    edited = true;
                } else if backward {
                    edited = edit::backspace(v, &mut cur);
                } else {
                    edited = edit::delete(v, cur);
                }
            }
            Key::Left | Key::Right | Key::Home | Key::End | Key::Up | Key::Down => {
                let moved = match ke.key {
                    // a plain arrow with a selection collapses it to that side
                    Key::Left if range.is_some() && !shift => range.map(|r| r.0)?,
                    Key::Right if range.is_some() && !shift => range.map(|r| r.1)?,
                    Key::Left => cur.saturating_sub(1),
                    Key::Right => (cur + 1).min(len),
                    Key::Home if ctrl => 0,
                    Key::End if ctrl => len,
                    Key::Home => edit::line_start(&text, cur),
                    Key::End => edit::line_end(&text, cur),
                    Key::Up if multiline => edit::vertical(&text, cur, false),
                    Key::Down if multiline => edit::vertical(&text, cur, true),
                    _ => return None,
                };
                if shift {
                    new_anchor = Some(anchor.unwrap_or(cur));
                }
                cur = moved;
                // moving the caret ends a run of typing: the next letter is a new undo step
                if let Some(e) = &mut self.edit {
                    e.last = 0;
                }
            }
            _ => return None,
        }
        if edited {
            new_anchor = None;
        }
        if let Some(e) = &mut self.edit {
            e.cursor = cur;
            e.anchor = new_anchor;
        }
        self.refresh_caret();
        self.dirty = true;
        if edited { self.text_event() } else { None }
    }

    // ---- pointer -------------------------------------------------------------------------

    /// Left button pressed at `p`.
    pub fn pointer_down(&mut self, p: (f32, f32), mods: Modifiers, clicks: u32) -> Option<Event> {
        self.mouse = p;
        self.clicks = clicks;
        self.dirty = true;
        if self.popup.is_some() {
            self.snap = None;
            return self.popup_down(p);
        }
        let hit = self.hit(p);
        // a press anywhere but the text being edited ends the edit; a typed number that changed
        // reports itself instead of whatever the press would have done
        if let Some(e) = &self.edit {
            let keep = match e.num {
                Some(NumRef::Socket(n, i)) => hit == Hit::Value(n, i),
                _ => hit == Hit::Field(e.node, e.field),
            };
            if !keep {
                if let Some(ev) = self.commit_edit() {
                    self.snap = None;
                    return Some(ev);
                }
            }
        }
        self.snap = Some(self.graph.clone());
        self.changed = false;
        match hit {
            Hit::Port(port) => {
                let multi = self.graph.socket(port).is_some_and(|s| s.multi);
                if port.dir == Dir::In && !multi {
                    if let Some(link) = self.graph.link_into(port) {
                        self.graph.unlink(link);
                        self.changed = true;
                        self.drag = Drag::Link {
                            from: link.from,
                            at: p,
                            snap: None,
                        };
                        return Some(Event::Unlinked(link));
                    }
                }
                self.drag = Drag::Link {
                    from: port,
                    at: p,
                    snap: None,
                };
                None
            }
            Hit::Value(node, index) => self.press_num(NumRef::Socket(node, index), p, mods, clicks),
            Hit::Resize(id) => {
                let ev = self.focus_node(id);
                let n = self.graph.node(id)?;
                self.drag = Drag::Resize {
                    node: id,
                    start: p,
                    width: n.width,
                    extra: n.extra_h,
                };
                ev
            }
            Hit::Chevron(id) => {
                self.snap = None;
                let _ = self.focus_node(id);
                self.checkpoint();
                if let Some(n) = self.graph.node_mut(id) {
                    n.collapsed = !n.collapsed;
                }
                Some(Event::Collapsed(vec![id]))
            }
            Hit::Field(node, i) => {
                if matches!(
                    self.graph.node(node)?.fields.get(i as usize)?,
                    Field::Number { .. }
                ) {
                    // number widgets never change the selection: their events must not be lost
                    return self.press_num(NumRef::Field(node, i), p, mods, clicks);
                }
                let ev = self.focus_node(node);
                match self.graph.node(node)?.fields.get(i as usize)? {
                    Field::Button { .. } => {
                        self.drag = Drag::Button { node, index: i };
                    }
                    Field::Dropdown { .. } | Field::Color(_) => self.open_popup(node, i),
                    Field::Number { .. } => return ev,
                    Field::Toggle { .. } => {
                        let prev = self.graph.clone();
                        let Some(Field::Toggle { value, .. }) = self
                            .graph
                            .node_mut(node)
                            .and_then(|n| n.fields.get_mut(i as usize))
                        else {
                            return ev;
                        };
                        *value = !*value;
                        let value = *value;
                        self.push_undo(prev);
                        self.snap = None;
                        return Some(Event::Toggled {
                            node,
                            index: i,
                            value,
                        });
                    }
                    Field::Text { .. } => {
                        let g = self.view.to_graph(p);
                        let already =
                            matches!(&self.edit, Some(e) if e.node == node && e.field == i);
                        if !already {
                            self.begin_edit(node, i, Some(g));
                        }
                        let mods = Modifiers {
                            shift: mods.shift && already,
                            ..mods
                        };
                        self.click_edit(p, mods, clicks);
                    }
                    Field::Image(_) => {
                        self.drag = self.move_drag(p);
                    }
                    Field::Custom(_) => {
                        self.drag = Drag::Custom {
                            node,
                            index: i,
                            prev: Box::new(self.graph.clone()),
                            changed: false,
                        };
                        let changed = self.custom_input(node, i, p, Phase::Down, mods, clicks);
                        if let Drag::Custom { changed: c, .. } = &mut self.drag {
                            *c = changed;
                        }
                        self.snap = None;
                        return if changed {
                            Some(Event::Custom {
                                node,
                                index: i,
                                done: false,
                            })
                        } else {
                            ev
                        };
                    }
                }
                self.snap = None;
                ev
            }
            Hit::Header(id) | Hit::Body(id) => {
                // Shift on a reroute pulls a wire out of it instead of selecting
                if mods.shift && self.graph.node(id).is_some_and(|n| n.reroute) {
                    self.drag = Drag::Link {
                        from: Port {
                            node: id,
                            dir: Dir::Out,
                            index: 0,
                        },
                        at: p,
                        snap: None,
                    };
                    return None;
                }
                let activated = clicks >= 2 && matches!(hit, Hit::Header(_));
                let sel = if mods.shift {
                    let mut s = self.selection.clone();
                    if let Some(i) = s.iter().position(|x| *x == id) {
                        s.remove(i);
                    } else {
                        s.push(id);
                    }
                    s
                } else if self.is_selected(id) {
                    self.selection.clone()
                } else {
                    vec![id]
                };
                let ev = self.set_selection(sel);
                self.graph.raise(id);
                if self.is_selected(id) {
                    self.drag = self.move_drag(p);
                }
                if activated {
                    self.snap = None;
                    if self
                        .graph
                        .node(id)
                        .is_some_and(|n| matches!(n.role, Role::Group(_)))
                    {
                        return self.enter(id);
                    }
                    return Some(Event::Activated(id));
                }
                ev
            }
            Hit::Link(link) if mods.ctrl => {
                self.graph.unlink(link);
                self.changed = true;
                self.finish();
                Some(Event::Unlinked(link))
            }
            Hit::Link(link) if mods.shift => {
                // a reroute on the wire, centered on the pointer, ready to be dragged
                let g = self.view.to_graph(p);
                let half = view::REROUTE * 0.5;
                let id = self.graph.insert_reroute(link, (g.0 - half, g.1 - half))?;
                self.selection = vec![id];
                self.changed = true;
                self.drag = self.move_drag(p);
                Some(Event::RerouteAdded {
                    node: id,
                    replaced: link,
                })
            }
            Hit::Link(_) | Hit::Empty => {
                if mods.shift {
                    self.drag = Drag::Box {
                        start: p,
                        at: p,
                        base: self.selection.clone(),
                    };
                    None
                } else {
                    self.drag = Drag::Pan {
                        start: p,
                        pan: self.view.pan,
                    };
                    self.set_selection(Vec::new())
                }
            }
        }
    }

    fn move_drag(&self, p: (f32, f32)) -> Drag {
        Drag::Move {
            start: p,
            origins: self
                .selection
                .iter()
                .filter_map(|i| self.graph.node(*i).map(|n| (*i, n.pos)))
                .collect(),
        }
    }

    /// The pointer moved with no button down.
    pub fn pointer_move(&mut self, p: (f32, f32)) {
        self.mouse = p;
        if matches!(self.popup, Some(Popup::Add { .. })) {
            self.add_menu_hover(p);
            return;
        }
        if matches!(self.popup, Some(Popup::Actions { .. })) {
            self.actions_hover(p);
            return;
        }
        if let Some((r, n)) = self.dropdown_box() {
            let h = popup::dropdown_at(r, n, p, self.ui_scale());
            if let Some(Popup::Dropdown { hover, .. }) = &mut self.popup {
                if *hover != h {
                    *hover = h;
                    self.dirty = true;
                }
            }
            return;
        }
        if self.popup.is_some() {
            return;
        }
        let h = self.hit(p);
        if h != self.hover {
            self.hover = h;
            self.dirty = true;
        }
    }

    /// The pointer moved with the left button down.
    pub fn pointer_drag(&mut self, p: (f32, f32), mods: Modifiers) -> Option<Event> {
        self.mouse = p;
        self.dirty = true;
        let z = self.view.zoom;
        match &mut self.drag {
            Drag::None | Drag::Button { .. } | Drag::RightClick { .. } => None,
            Drag::TextSelect => {
                self.text_select_to(p);
                None
            }
            Drag::Picker { .. } => self.picker_drag(p),
            Drag::Custom { node, index, .. } => {
                let (node, index) = (*node, *index);
                if self.custom_input(node, index, p, Phase::Drag, mods, 1) {
                    if let Drag::Custom { changed, .. } = &mut self.drag {
                        *changed = true;
                    }
                    return Some(Event::Custom {
                        node,
                        index,
                        done: false,
                    });
                }
                None
            }
            Drag::Pan { start, pan } => {
                self.view.pan = (pan.0 + p.0 - start.0, pan.1 + p.1 - start.1);
                None
            }
            Drag::Move { start, origins } => {
                let (dx, dy) = ((p.0 - start.0) / z, (p.1 - start.1) / z);
                if !self.changed && (p.0 - start.0).hypot(p.1 - start.1) < DRAG_SLOP {
                    return None;
                }
                self.changed = true;
                for (id, o) in origins.iter() {
                    if let Some(n) = self.graph.node_mut(*id) {
                        n.pos = (o.0 + dx, o.1 + dy);
                    }
                }
                None
            }
            Drag::Resize {
                node,
                start,
                width,
                extra,
            } => {
                if !self.changed && (p.0 - start.0).hypot(p.1 - start.1) < DRAG_SLOP {
                    return None;
                }
                self.changed = true;
                let (w, e) = (
                    (*width + (p.0 - start.0) / z).max(view::MIN_W),
                    (*extra + (p.1 - start.1) / z).max(0.0),
                );
                if let Some(n) = self.graph.node_mut(*node) {
                    n.width = w;
                    if n.fields.iter().any(|f| f.flexible()) {
                        n.extra_h = e;
                    }
                }
                None
            }
            Drag::Num {
                r,
                start_x,
                start_val,
                bar_px,
                moved,
            } => {
                let (r, start_x, start_val, bar_px) = (*r, *start_x, *start_val, *bar_px);
                // a click that wobbles is still a click
                if !*moved && (p.0 - start_x).abs() < 3.0 {
                    return None;
                }
                *moved = true;
                let m = self.num(r)?;
                let fine = if mods.shift { 0.1 } else { 1.0 };
                let per_px = if m.max > m.min {
                    (m.max - m.min) / bar_px
                } else {
                    view::num_step(m.min, m.max, m.int) * 0.1
                };
                let ev = self.num_set(r, start_val + (p.0 - start_x) * per_px * fine)?;
                self.changed = true;
                Some(ev)
            }
            Drag::Link { from, at, snap } => {
                *at = p;
                let from = *from;
                *snap = None;
                let target = self.drop_target(from, p);
                if let Drag::Link { snap, .. } = &mut self.drag {
                    *snap = target;
                }
                None
            }
            Drag::Box { start, at, base } => {
                *at = p;
                let (x0, x1) = (start.0.min(p.0), start.0.max(p.0));
                let (y0, y1) = (start.1.min(p.1), start.1.max(p.1));
                let mut sel = base.clone();
                for n in self.graph.nodes() {
                    let (sx, sy) = self.view.to_screen(n.pos);
                    let (w, h) = (n.width * z, view::node_h(n) * z);
                    if sx < x1 && sx + w > x0 && sy < y1 && sy + h > y0 && !sel.contains(&n.id) {
                        sel.push(n.id);
                    }
                }
                self.selection = sel;
                None
            }
        }
    }

    /// The port a link dragged from `from` would connect to if released at `p`: the socket
    /// under the pointer, or, over a node, its first socket that accepts the link.
    fn drop_target(&self, from: Port, p: (f32, f32)) -> Option<Port> {
        match self.hit(p) {
            Hit::Port(t) => self.graph.check(from, t, &*self.compat).ok().map(|_| t),
            Hit::Header(id)
            | Hit::Body(id)
            | Hit::Field(id, _)
            | Hit::Value(id, _)
            | Hit::Chevron(id) => {
                if id == from.node {
                    return None;
                }
                self.first_accepting(from, id)
            }
            _ => None,
        }
    }

    /// Hand a pointer event to the custom field `index` of `node`; whether its data changed.
    fn custom_input(
        &mut self,
        node: NodeId,
        index: u16,
        p: (f32, f32),
        phase: Phase,
        mods: Modifiers,
        clicks: u32,
    ) -> bool {
        let Some(n) = self.graph.node(node) else {
            return false;
        };
        let Some(Field::Custom(cf)) = n.fields.get(index as usize) else {
            return false;
        };
        let (fx, fy, fw, fh) = view::field_rect(n, index as usize);
        let g = self.view.to_graph(p);
        let ev = FieldPointer {
            phase,
            pos: (g.0 - fx, g.1 - fy),
            size: (fw, fh),
            zoom: self.view.zoom,
            mods,
            clicks,
        };
        let (widget, data) = (cf.widget.clone(), cf.data.clone());
        let Some(new) = widget.pointer(&data, &ev) else {
            return false;
        };
        if let Some(Field::Custom(cf)) = self
            .graph
            .node_mut(node)
            .and_then(|n| n.fields.get_mut(index as usize))
        {
            cf.data = new;
        }
        self.dirty = true;
        true
    }

    /// The left button was released at `p`.
    pub fn pointer_up(&mut self, p: (f32, f32)) -> Option<Event> {
        self.mouse = p;
        self.dirty = true;
        if let Drag::Custom { node, index, .. } = self.drag {
            let mods = Modifiers::default();
            let up = self.custom_input(node, index, p, Phase::Up, mods, 1);
            let Drag::Custom { prev, changed, .. } = std::mem::take(&mut self.drag) else {
                return None;
            };
            if changed || up {
                self.push_undo(*prev);
                return Some(Event::Custom {
                    node,
                    index,
                    done: true,
                });
            }
            return None;
        }
        let ev = match std::mem::take(&mut self.drag) {
            Drag::Move { .. } if self.changed => Some(Event::Moved(self.selection.clone())),
            Drag::Resize { node, .. } if self.changed => Some(Event::Resized(node)),
            Drag::Box { .. } => Some(Event::Selected(self.selection.clone())),
            Drag::Button { node, index } => {
                (self.hit(p) == Hit::Field(node, index)).then_some(Event::Button { node, index })
            }
            // the picker stays open; only the drag ends
            // a number pressed and released in place is typed into
            Drag::Num {
                r, moved: false, ..
            } => {
                self.begin_num_edit(r);
                None
            }
            Drag::Picker { .. } | Drag::TextSelect | Drag::RightClick { .. } | Drag::Num { .. } => {
                None
            }
            Drag::Link { from, .. } => match self.drop_target(from, p) {
                Some(to) => match self.link_ports(from, to) {
                    Ok((link, replaced)) => {
                        self.changed = true;
                        Some(Event::Linked { link, replaced })
                    }
                    Err(error) => {
                        self.cancel_inner();
                        Some(Event::LinkRefused { from, to, error })
                    }
                },
                None => match self.hit(p) {
                    Hit::Port(to) => {
                        // a socket it cannot connect to
                        let error = self
                            .graph
                            .check(from, to, &*self.compat)
                            .err()
                            .unwrap_or(LinkError::Missing);
                        self.cancel_inner();
                        Some(Event::LinkRefused { from, to, error })
                    }
                    _ => {
                        if self.menu_on_link_drop && !matches!(self.hit(p), Hit::Link(_)) {
                            self.open_add_menu(p, Some(from));
                        }
                        Some(Event::LinkDropped {
                            from,
                            at: self.view.to_graph(p),
                        })
                    }
                },
            },
            _ => None,
        };
        self.finish();
        ev
    }

    /// Abort the gesture in progress and put things back (Esc, lost capture).
    pub fn cancel(&mut self) {
        if let Drag::Custom { prev, changed, .. } = std::mem::take(&mut self.drag) {
            // a custom field's edits are put back, and the app told to re-read the graph
            if changed {
                self.graph = *prev;
                self.selection.retain(|i| self.graph.node(*i).is_some());
                self.late = Some(Event::Replaced);
            }
        }
        self.cancel_inner();
        self.drag = Drag::None;
        self.snap = None;
        self.dirty = true;
    }

    fn cancel_inner(&mut self) {
        if let Some(g) = self.snap.take() {
            self.graph = g;
            self.changed = false;
            // the selection may name nodes that no longer exist
            self.selection.retain(|i| self.graph.node(*i).is_some());
        }
    }

    /// End of a gesture: keep it as an undo step if it changed the graph.
    fn finish(&mut self) {
        if let Some(before) = self.snap.take() {
            if self.changed {
                self.push_undo(before);
            }
        }
        self.changed = false;
    }

    /// Whether a gesture is in progress.
    pub fn dragging(&self) -> bool {
        !matches!(self.drag, Drag::None)
    }

    // ---- wheel and keys ------------------------------------------------------------------

    /// Wheel over the canvas: zoom around the pointer (Shift: pan up/down, Ctrl: left/right).
    pub fn wheel(&mut self, dx: f32, dy: f32, mods: Modifiers) {
        self.close_popup();
        if mods.shift {
            self.view.pan.1 += dy * 40.0;
        } else if mods.ctrl {
            self.view.pan.0 += dy * 40.0;
        } else {
            self.view.pan.0 += dx * 40.0;
            if dy != 0.0 {
                self.view.zoom_at(self.mouse, 1.1f32.powf(dy));
            }
        }
        self.dirty = true;
    }

    /// A key. The canvas has its own keyboard realm: the app's hotkeys do not run while it has
    /// focus.
    ///
    /// | key | action |
    /// |---|---|
    /// | Shift+A | add menu at the pointer |
    /// | X, Delete | delete the selection |
    /// | Shift+D | duplicate |
    /// | Ctrl+C, Ctrl+X, Ctrl+V | copy, cut, paste at the pointer |
    /// | M, H | mute, collapse the selection |
    /// | Ctrl+A | select all |
    /// | Ctrl+Z, Ctrl+Y, Ctrl+Shift+Z | undo, redo |
    /// | Home | frame all |
    /// | Esc | close a menu, cancel a drag, clear the selection |
    ///
    /// While a text field is being edited the keys edit it (arrows, Shift+arrows to select,
    /// Ctrl+A/C/X/V), and while the add menu is open they drive its search.
    pub fn key_down(&mut self, ke: &KeyEvent) -> Option<Event> {
        if self.edit.is_some() {
            return self.edit_key(ke);
        }
        if matches!(self.popup, Some(Popup::Add { .. })) {
            return self.add_menu_key(ke);
        }
        let (ctrl, shift) = (ke.mods.ctrl, ke.mods.shift);
        match ke.key {
            Key::Escape => {
                if self.popup.is_some() {
                    self.close_popup();
                    None
                } else if self.dragging() {
                    self.cancel();
                    None
                } else {
                    self.set_selection(Vec::new())
                }
            }
            _ if self.popup.is_some() => None,
            Key::Delete if !self.dragging() => self.remove_selected(),
            Key::Char('x') if !ctrl && !self.dragging() => self.remove_selected(),
            Key::Home => {
                self.frame_all();
                None
            }
            Key::Char('m') if !ctrl && !self.dragging() => self.toggle_mute(),
            Key::Char('h') if !ctrl && !self.dragging() => self.toggle_collapse(),
            Key::Char('a') if shift && !ctrl => {
                self.open_add_menu(self.mouse, None);
                None
            }
            Key::Char('d') if shift && !ctrl && !self.dragging() => self.duplicate(),
            Key::Char('g') if ctrl && ke.mods.alt && !self.dragging() => self.ungroup_selection(),
            Key::Char('g') if ctrl && !self.dragging() => self.group_selection(),
            Key::Tab if !self.dragging() => self.toggle_group_edit(),
            Key::Char('c') if ctrl => {
                self.copy();
                None
            }
            Key::Char('x') if ctrl && !self.dragging() => {
                self.copy();
                self.remove_selected()
            }
            Key::Char('v') if ctrl && !self.dragging() => self.paste(),
            Key::Char('a') if ctrl => {
                let all = self.graph.nodes().map(|n| n.id).collect();
                self.set_selection(all)
            }
            Key::Char('z') if ctrl && shift => self.redo(),
            Key::Char('z') if ctrl => self.undo(),
            Key::Char('y') if ctrl => self.redo(),
            _ => None,
        }
    }

    // ---- groups --------------------------------------------------------------------------

    /// The selected nodes that may be deleted, copied and duplicated: all but a group's own
    /// Group Input and Group Output.
    fn editable_selection(&self) -> Vec<NodeId> {
        self.selection
            .iter()
            .copied()
            .filter(|i| self.graph.node(*i).is_some_and(|n| !n.role.is_interface()))
            .collect()
    }

    /// The selected group nodes.
    fn selected_groups(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.selection.iter().copied().filter(|i| {
            self.graph
                .node(*i)
                .is_some_and(|n| matches!(n.role, Role::Group(_)))
        })
    }

    /// Wrap the selected nodes into a group (one undo step): the links that cross the
    /// selection's border become the group's sockets.
    pub fn group_selection(&mut self) -> Option<Event> {
        let ids = self.editable_selection();
        if ids.is_empty() {
            return None;
        }
        self.checkpoint();
        match self.graph.group(&ids) {
            Some(group) => {
                self.selection = vec![group];
                self.dirty = true;
                Some(Event::Grouped { group, nodes: ids })
            }
            None => {
                // nothing changed: do not leave an empty undo step
                self.undo.pop();
                None
            }
        }
    }

    /// Dissolve the selected groups (one undo step); their nodes are selected afterwards.
    pub fn ungroup_selection(&mut self) -> Option<Event> {
        let groups: Vec<NodeId> = self.selected_groups().collect();
        if groups.is_empty() {
            return None;
        }
        self.checkpoint();
        let mut nodes = Vec::new();
        for g in &groups {
            nodes.extend(self.graph.ungroup(*g).unwrap_or_default());
        }
        self.selection = nodes.clone();
        self.dirty = true;
        Some(Event::Ungrouped { groups, nodes })
    }

    /// Tab: go inside the selected group, or, with none selected, back out of the one the view
    /// is in.
    pub fn toggle_group_edit(&mut self) -> Option<Event> {
        let group = self.selected_groups().next();
        match group {
            Some(g) => self.enter(g),
            None => self.exit(),
        }
    }

    /// Show the inside of group node `id`. Its graph becomes the canvas' graph (with undo
    /// history of its own) until [`Canvas::exit`].
    pub fn enter(&mut self, id: NodeId) -> Option<Event> {
        let inner = match &mut self.graph.node_mut(id)?.role {
            Role::Group(g) => std::mem::take(&mut **g),
            _ => return None,
        };
        self.commit_edit_late();
        self.popup = None;
        self.drag = Drag::None;
        self.snap = None;
        self.changed = false;
        let parent = std::mem::replace(&mut self.graph, inner);
        self.stack.push(Frame {
            parent,
            node: id,
            view: self.view,
            selection: std::mem::take(&mut self.selection),
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            before: self.graph.clone(),
        });
        self.frame_all();
        self.dirty = true;
        Some(Event::Entered(id))
    }

    /// Leave the group the view is inside. The group node's sockets are brought in line with
    /// the interface, and if the inside changed, that is one undo step of the outer graph.
    pub fn exit(&mut self) -> Option<Event> {
        let f = self.stack.pop()?;
        self.commit_edit_late();
        self.popup = None;
        self.drag = Drag::None;
        self.snap = None;
        self.changed = false;
        let inner = std::mem::replace(&mut self.graph, f.parent);
        let changed = inner != f.before;
        let mut prev = self.graph.clone();
        if let Some(n) = prev.node_mut(f.node) {
            n.role = Role::Group(Box::new(f.before));
        }
        if let Some(n) = self.graph.node_mut(f.node) {
            n.role = Role::Group(Box::new(inner));
        }
        self.graph.sync_group(f.node);
        self.undo = f.undo;
        self.redo = f.redo;
        if changed {
            self.push_undo(prev);
        }
        self.view = f.view;
        self.selection = f.selection;
        self.selection.retain(|i| self.graph.node(*i).is_some());
        self.dirty = true;
        Some(Event::Exited(f.node))
    }

    /// How many groups deep the view is (0: the top graph).
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// The group nodes entered to get here, outermost first. [`Canvas::graph`] is the graph
    /// inside the last one.
    pub fn path(&self) -> Vec<NodeId> {
        self.stack.iter().map(|f| f.node).collect()
    }

    /// The titles of the groups entered, outermost first.
    pub fn path_titles(&self) -> Vec<String> {
        self.stack
            .iter()
            .map(|f| {
                f.parent
                    .node(f.node)
                    .map_or_else(String::new, |n| n.title.clone())
            })
            .collect()
    }

    /// The whole graph from the top, with the group being edited put back in place (a copy
    /// when the view is inside a group; the graph itself otherwise).
    pub fn root(&self) -> Graph {
        let mut cur = self.graph.clone();
        for f in self.stack.iter().rev() {
            let mut p = f.parent.clone();
            if let Some(n) = p.node_mut(f.node) {
                n.role = Role::Group(Box::new(cur));
            }
            p.sync_group(f.node);
            cur = p;
        }
        cur
    }

    /// Run `f` on the whole graph from the top (see [`Canvas::root`]).
    pub fn with_root<R>(&self, f: impl FnOnce(&Graph) -> R) -> R {
        if self.stack.is_empty() {
            f(&self.graph)
        } else {
            f(&self.root())
        }
    }

    /// Link two ports, making a real interface socket first if one end is the empty socket at
    /// the end of a group's Group Input or Group Output.
    fn link_ports(&mut self, a: Port, b: Port) -> Result<(Link, Option<Link>), LinkError> {
        let link = self.graph.check(a, b, &*self.compat)?;
        let (mut from, mut to) = (link.from, link.to);
        let sock = |g: &Graph, p: Port| g.socket(p).map(|s| (s.name.clone(), s.ty, s.virt));
        let (Some(f), Some(t)) = (sock(&self.graph, from), sock(&self.graph, to)) else {
            return Err(LinkError::Missing);
        };
        match (f.2, t.2) {
            (true, true) => return Err(LinkError::Incompatible),
            (true, false) => {
                from.index = self
                    .graph
                    .add_interface_socket(from.node, &t.0, t.1)
                    .ok_or(LinkError::Missing)?;
            }
            (false, true) => {
                to.index = self
                    .graph
                    .add_interface_socket(to.node, &f.0, f.1)
                    .ok_or(LinkError::Missing)?;
            }
            _ => {}
        }
        self.graph.link(from, to, &*self.compat)
    }

    /// Mute the selected nodes, or unmute them if they all are already (one undo step).
    pub fn toggle_mute(&mut self) -> Option<Event> {
        let ids: Vec<NodeId> = self
            .selection
            .iter()
            .copied()
            .filter(|i| {
                self.graph
                    .node(*i)
                    .is_some_and(|n| !n.reroute && !n.role.is_interface())
            })
            .collect();
        if ids.is_empty() {
            return None;
        }
        let all = ids
            .iter()
            .all(|i| self.graph.node(*i).is_some_and(|n| n.muted));
        self.checkpoint();
        for i in &ids {
            if let Some(n) = self.graph.node_mut(*i) {
                n.muted = !all;
            }
        }
        self.dirty = true;
        Some(Event::Muted(ids))
    }

    /// Collapse the selected nodes, or expand them if they all are already (one undo step).
    pub fn toggle_collapse(&mut self) -> Option<Event> {
        let ids: Vec<NodeId> = self
            .selection
            .iter()
            .copied()
            .filter(|i| self.graph.node(*i).is_some_and(|n| !n.reroute))
            .collect();
        if ids.is_empty() {
            return None;
        }
        let all = ids
            .iter()
            .all(|i| self.graph.node(*i).is_some_and(|n| n.collapsed));
        self.checkpoint();
        for i in &ids {
            if let Some(n) = self.graph.node_mut(*i) {
                n.collapsed = !all;
            }
        }
        self.dirty = true;
        Some(Event::Collapsed(ids))
    }

    /// Delete the selected nodes and their links as one undo step.
    pub fn remove_selected(&mut self) -> Option<Event> {
        let nodes = self.editable_selection();
        if nodes.is_empty() {
            return None;
        }
        self.checkpoint();
        self.selection.retain(|i| !nodes.contains(i));
        let mut links = Vec::new();
        for id in &nodes {
            links.extend(self.graph.remove(*id));
        }
        self.dirty = true;
        Some(Event::Removed { nodes, links })
    }

    // ---- add menu, context menu, clipboard -----------------------------------------------

    /// The add menu laid out for the current state.
    pub(crate) fn add_menu(&self) -> Option<AddMenu> {
        let Some(Popup::Add {
            anchor,
            query,
            hover,
            cat,
            sub_hover,
            ..
        }) = &self.popup
        else {
            return None;
        };
        let s = self.ui_scale();
        let cats = self.catalog.categories();
        let rows: Vec<MenuRow> = if query.trim().is_empty() {
            (0..cats.len()).map(MenuRow::Category).collect()
        } else {
            self.catalog
                .search(query)
                .into_iter()
                .take(popup::MENU_ROWS)
                .map(MenuRow::Kind)
                .collect()
        };
        let main = popup::menu_main(*anchor, rows.len(), self.size, s);
        let sub = cat.and_then(|c| {
            let kinds = self.catalog.in_category(cats.get(c)?);
            let i = rows.iter().position(|r| *r == MenuRow::Category(c))?;
            let rect =
                popup::menu_sub(main, popup::menu_row(main, i, s), kinds.len(), self.size, s);
            Some((rect, kinds))
        });
        Some(AddMenu {
            main,
            hover: (*hover).min(rows.len().saturating_sub(1)),
            rows,
            sub,
            query: query.clone(),
            sub_hover: *sub_hover,
            cats,
        })
    }

    /// Open the add menu with its top-left at canvas point `p`; the node goes there. With
    /// `link_from`, the new node connects to that socket. Nothing opens without a catalog.
    pub fn open_add_menu(&mut self, p: (f32, f32), link_from: Option<Port>) {
        if self.catalog.entries().is_empty() {
            return;
        }
        self.commit_edit_late();
        self.popup = Some(Popup::Add {
            anchor: p,
            at: self.view.to_graph(p),
            query: String::new(),
            hover: 0,
            cat: None,
            sub_hover: None,
            link_from,
        });
        self.dirty = true;
    }

    fn add_menu_hover(&mut self, p: (f32, f32)) {
        let Some(m) = self.add_menu() else { return };
        let s = self.ui_scale();
        let mut new: Option<(usize, Option<usize>, Option<usize>)> = None;
        if let Some((rect, kinds)) = &m.sub {
            if let Some(j) = popup::sub_row_at(*rect, kinds.len(), p, s) {
                new = Some((m.hover, m.sub_hover.map(|_| j).or(Some(j)), None));
            }
        }
        if new.is_none() {
            if let Some(i) = popup::menu_row_at(m.main, m.rows.len(), p, s) {
                new = Some((i, None, Some(i)));
            }
        }
        let Some((hover, sub_hover, row)) = new else {
            return;
        };
        if let Some(Popup::Add {
            hover: h,
            sub_hover: sh,
            cat,
            ..
        }) = &mut self.popup
        {
            if let Some(i) = row {
                *h = i;
                *sh = None;
                *cat = match m.rows[i] {
                    MenuRow::Category(c) => Some(c),
                    MenuRow::Kind(_) => None,
                };
            } else {
                *sh = sub_hover;
                *h = hover;
            }
            self.dirty = true;
        }
    }

    fn add_menu_down(&mut self, p: (f32, f32)) -> Option<Event> {
        let m = self.add_menu()?;
        let s = self.ui_scale();
        if let Some((rect, kinds)) = &m.sub {
            if let Some(j) = popup::sub_row_at(*rect, kinds.len(), p, s) {
                return self.add_kind(kinds[j]);
            }
        }
        if let Some(i) = popup::menu_row_at(m.main, m.rows.len(), p, s) {
            return match m.rows[i] {
                MenuRow::Kind(k) => self.add_kind(k),
                MenuRow::Category(c) => {
                    if let Some(Popup::Add { hover, cat, .. }) = &mut self.popup {
                        *hover = i;
                        *cat = Some(c);
                    }
                    self.dirty = true;
                    None
                }
            };
        }
        let in_sub = m.sub.as_ref().is_some_and(|(r, _)| popup::inside(*r, p));
        if !popup::inside(m.main, p) && !in_sub {
            self.close_popup();
        }
        None
    }

    fn add_menu_key(&mut self, ke: &KeyEvent) -> Option<Event> {
        let m = self.add_menu()?;
        let Some(Popup::Add {
            query,
            hover,
            cat,
            sub_hover,
            ..
        }) = &mut self.popup
        else {
            return None;
        };
        self.dirty = true;
        let n = m.rows.len();
        let open_cat = |cat: &mut Option<usize>, row: Option<&MenuRow>| {
            *cat = match row {
                Some(MenuRow::Category(c)) => Some(*c),
                _ => None,
            };
        };
        match ke.key {
            Key::Escape => self.close_popup(),
            Key::Backspace => {
                query.pop();
                *hover = 0;
                *cat = None;
                *sub_hover = None;
            }
            Key::Down | Key::Up => {
                let down = ke.key == Key::Down;
                if let (Some(j), Some((_, kinds))) = (*sub_hover, &m.sub) {
                    let k = kinds.len().max(1);
                    *sub_hover = Some(if down { (j + 1) % k } else { (j + k - 1) % k });
                } else if n > 0 {
                    *hover = if down {
                        (m.hover + 1) % n
                    } else {
                        (m.hover + n - 1) % n
                    };
                    open_cat(cat, m.rows.get(*hover));
                }
            }
            Key::Right => {
                if let Some(MenuRow::Category(c)) = m.rows.get(m.hover) {
                    *cat = Some(*c);
                    *sub_hover = Some(0);
                }
            }
            Key::Left => {
                *sub_hover = None;
                *cat = None;
            }
            Key::Enter | Key::Tab => {
                if let (Some(j), Some((_, kinds))) = (m.sub_hover, &m.sub) {
                    let k = *kinds.get(j)?;
                    return self.add_kind(k);
                }
                match m.rows.get(m.hover) {
                    Some(MenuRow::Kind(k)) => {
                        let k = *k;
                        return self.add_kind(k);
                    }
                    Some(MenuRow::Category(c)) => {
                        *cat = Some(*c);
                        *sub_hover = Some(0);
                    }
                    None => {}
                }
            }
            _ => {}
        }
        None
    }

    /// Add a node of catalog kind `idx` where the menu was opened.
    fn add_kind(&mut self, idx: usize) -> Option<Event> {
        let Some(Popup::Add { at, link_from, .. }) = self.popup.take() else {
            return None;
        };
        let spec = self.catalog.build(idx)?.at(at.0, at.1);
        self.checkpoint();
        let id = self.graph.add(spec);
        self.selection = vec![id];
        if let Some(from) = link_from {
            if let Some(to) = self.first_accepting(from, id) {
                let _ = self.link_ports(from, to);
            }
        }
        self.dirty = true;
        Some(Event::Added(vec![id]))
    }

    /// The first socket of node `id` that a link dragged from `from` can end at: a free one
    /// first, then any that would replace a link.
    fn first_accepting(&self, from: Port, id: NodeId) -> Option<Port> {
        let n = self.graph.node(id)?;
        let (dir, count) = match from.dir {
            Dir::Out => (Dir::In, n.inputs.len()),
            Dir::In => (Dir::Out, n.outputs.len()),
        };
        let ports = (0..count).map(|i| Port {
            node: id,
            dir,
            index: i as u16,
        });
        let ok = |t: &Port| self.graph.check(from, *t, &*self.compat).is_ok();
        ports
            .clone()
            .find(|t| ok(t) && !self.graph.is_linked(*t))
            .or_else(|| ports.into_iter().find(ok))
    }

    /// The context menu's box and items.
    pub(crate) fn actions_box(&self) -> Option<(popup::R, Vec<Act>)> {
        let Some(Popup::Actions { anchor, items, .. }) = &self.popup else {
            return None;
        };
        let s = self.ui_scale();
        Some((
            popup::dropdown_rect(*anchor, (170.0 * s, 0.0), items.len(), self.size, s),
            items.clone(),
        ))
    }

    fn actions_hover(&mut self, p: (f32, f32)) {
        let Some((r, items)) = self.actions_box() else {
            return;
        };
        let h = popup::dropdown_at(r, items.len(), p, self.ui_scale());
        if let Some(Popup::Actions { hover, .. }) = &mut self.popup {
            if *hover != h {
                *hover = h;
                self.dirty = true;
            }
        }
    }

    fn actions_down(&mut self, p: (f32, f32)) -> Option<Event> {
        let (r, items) = self.actions_box()?;
        let pick = popup::dropdown_at(r, items.len(), p, self.ui_scale());
        self.close_popup();
        self.perform(*items.get(pick?)?)
    }

    fn perform(&mut self, act: Act) -> Option<Event> {
        match act {
            Act::Duplicate => self.duplicate(),
            Act::Copy => {
                self.copy();
                None
            }
            Act::Cut => {
                self.copy();
                self.remove_selected()
            }
            Act::Delete => self.remove_selected(),
            Act::Mute => self.toggle_mute(),
            Act::Collapse => self.toggle_collapse(),
            Act::Group => self.group_selection(),
            Act::Ungroup => self.ungroup_selection(),
            Act::Enter | Act::Exit => self.toggle_group_edit(),
        }
    }

    /// Copy the selected nodes (and the links among them) to the editor's clipboard.
    pub fn copy(&mut self) {
        let ids = self.editable_selection();
        if !ids.is_empty() {
            self.clip = self.graph.extract(&ids);
        }
    }

    /// Paste the clipboard with its top-left corner at the pointer, as one undo step.
    pub fn paste(&mut self) -> Option<Event> {
        if self.clip.is_empty() {
            return None;
        }
        let at = self.view.to_graph(self.mouse);
        let o = self.clip.origin();
        self.checkpoint();
        let ids = self.graph.insert(&self.clip, (at.0 - o.0, at.1 - o.1));
        self.selection = ids.clone();
        self.dirty = true;
        Some(Event::Added(ids))
    }

    /// Duplicate the selected nodes a little down and right, and select the copies.
    pub fn duplicate(&mut self) -> Option<Event> {
        let ids = self.editable_selection();
        if ids.is_empty() {
            return None;
        }
        let clip = self.graph.extract(&ids);
        self.checkpoint();
        let ids = self.graph.insert(&clip, (24.0, 24.0));
        self.selection = ids.clone();
        self.dirty = true;
        Some(Event::Added(ids))
    }

    /// A middle or right button was pressed. Middle drags the view; right opens a menu on
    /// release (the add menu on empty canvas, node actions on a node).
    pub fn aux_down(&mut self, button: MouseButton, p: (f32, f32)) {
        self.mouse = p;
        self.dirty = true;
        if self.dragging() {
            return;
        }
        self.close_popup();
        self.commit_edit_late();
        match button {
            MouseButton::Middle => {
                self.drag = Drag::Pan {
                    start: p,
                    pan: self.view.pan,
                }
            }
            MouseButton::Right => self.drag = Drag::RightClick { start: p },
            MouseButton::Left => {}
        }
    }

    /// The pointer moved with a middle or right button down.
    pub fn aux_drag(&mut self, p: (f32, f32)) {
        self.mouse = p;
        if let Drag::Pan { start, pan } = &self.drag {
            self.view.pan = (pan.0 + p.0 - start.0, pan.1 + p.1 - start.1);
            self.dirty = true;
        }
    }

    /// A middle or right button was released.
    pub fn aux_up(&mut self, p: (f32, f32)) {
        self.mouse = p;
        match std::mem::take(&mut self.drag) {
            Drag::RightClick { start } if (p.0 - start.0).hypot(p.1 - start.1) < 5.0 => {
                self.context_menu(p)
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn context_menu(&mut self, p: (f32, f32)) {
        match self.hit(p) {
            Hit::Header(id)
            | Hit::Body(id)
            | Hit::Field(id, _)
            | Hit::Value(id, _)
            | Hit::Chevron(id)
            | Hit::Resize(id) => {
                let _ = self.focus_node(id);
                let mut items = vec![
                    Act::Duplicate,
                    Act::Copy,
                    Act::Cut,
                    Act::Delete,
                    Act::Mute,
                    Act::Collapse,
                    Act::Group,
                ];
                if self.selected_groups().next().is_some() {
                    items.push(Act::Ungroup);
                    items.push(Act::Enter);
                }
                if !self.stack.is_empty() {
                    items.push(Act::Exit);
                }
                self.popup = Some(Popup::Actions {
                    anchor: p,
                    items,
                    hover: None,
                });
            }
            _ => self.open_add_menu(p, None),
        }
    }

    /// The node under the graph point, topmost first (for the app's "add node here" menus).
    pub fn node_at(&self, graph_pt: (f32, f32)) -> Option<&Node> {
        self.graph.nodes().rev().find(|n| {
            graph_pt.0 >= n.pos.0
                && graph_pt.0 <= n.pos.0 + n.width
                && graph_pt.1 >= n.pos.1
                && graph_pt.1 <= n.pos.1 + view::node_h(n)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use crate::graph::{Socket, SocketType};
    use crate::popup;

    const F: SocketType = SocketType(1);
    const V: SocketType = SocketType(2);
    const NONE: Modifiers = Modifiers {
        shift: false,
        ctrl: false,
        alt: false,
    };
    const SHIFT: Modifiers = Modifiers {
        shift: true,
        ctrl: false,
        alt: false,
    };

    fn two() -> (Canvas, NodeId, NodeId) {
        let mut c = Canvas::default();
        let a = c.graph_mut().add(
            NodeSpec::new("A")
                .at(0.0, 0.0)
                .width(120.0)
                .output(Socket::new("out", F)),
        );
        let b = c.graph_mut().add(
            NodeSpec::new("B")
                .at(300.0, 0.0)
                .width(120.0)
                .input(Socket::new("x", F).value(0.5, (0.0, 1.0)))
                .input(Socket::new("v", V)),
        );
        (c, a, b)
    }

    fn out_pt(c: &Canvas, n: NodeId) -> (f32, f32) {
        let node = c.graph().node(n).unwrap();
        c.view.to_screen(view::port_pos(
            node,
            Port {
                node: n,
                dir: Dir::Out,
                index: 0,
            },
        ))
    }

    fn in_pt(c: &Canvas, n: NodeId, i: u16) -> (f32, f32) {
        let node = c.graph().node(n).unwrap();
        c.view.to_screen(view::port_pos(
            node,
            Port {
                node: n,
                dir: Dir::In,
                index: i,
            },
        ))
    }

    #[test]
    fn drag_from_output_to_input_links() {
        let (mut c, a, b) = two();
        let (o, i) = (out_pt(&c, a), in_pt(&c, b, 0));
        assert_eq!(c.pointer_down(o, NONE, 1), None);
        c.pointer_drag((200.0, 40.0), NONE);
        let ev = c.pointer_up(i);
        assert!(matches!(ev, Some(Event::Linked { replaced: None, .. })));
        assert_eq!(c.graph().links().len(), 1);
        assert!(matches!(c.undo(), Some(Event::Replaced)));
        assert!(c.graph().links().is_empty());
        c.redo();
        assert_eq!(c.graph().links().len(), 1);
    }

    #[test]
    fn incompatible_drop_is_refused_and_nothing_changes() {
        let (mut c, a, b) = two();
        c.pointer_down(out_pt(&c, a), NONE, 1);
        let ev = c.pointer_up(in_pt(&c, b, 1));
        assert!(matches!(
            ev,
            Some(Event::LinkRefused {
                error: LinkError::Incompatible,
                ..
            })
        ));
        assert!(c.graph().links().is_empty());
        assert!(c.undo().is_none());
    }

    #[test]
    fn dropping_on_empty_reports_the_place() {
        let (mut c, a, _) = two();
        c.pointer_down(out_pt(&c, a), NONE, 1);
        c.pointer_drag((200.0, 300.0), NONE);
        let ev = c.pointer_up((200.0, 300.0));
        assert!(matches!(
            ev,
            Some(Event::LinkDropped {
                at: (200.0, 300.0),
                ..
            })
        ));
    }

    #[test]
    fn grabbing_a_linked_input_detaches_and_esc_restores() {
        let (mut c, a, b) = two();
        c.pointer_down(out_pt(&c, a), NONE, 1);
        c.pointer_up(in_pt(&c, b, 0));
        let ev = c.pointer_down(in_pt(&c, b, 0), NONE, 1);
        assert!(matches!(ev, Some(Event::Unlinked(_))));
        assert!(c.graph().links().is_empty());
        c.cancel();
        assert_eq!(c.graph().links().len(), 1);
    }

    #[test]
    fn moving_a_node_is_one_undo_step() {
        let (mut c, a, _) = two();
        // the header of A
        assert_eq!(c.hit((50.0, 10.0)), Hit::Header(a));
        let ev = c.pointer_down((50.0, 10.0), NONE, 1);
        assert_eq!(ev, Some(Event::Selected(vec![a])));
        c.pointer_drag((70.0, 40.0), NONE);
        c.pointer_drag((90.0, 60.0), NONE);
        assert_eq!(c.pointer_up((90.0, 60.0)), Some(Event::Moved(vec![a])));
        assert_eq!(c.graph().node(a).unwrap().pos, (40.0, 50.0));
        c.undo();
        assert_eq!(c.graph().node(a).unwrap().pos, (0.0, 0.0));
    }

    #[test]
    fn a_click_without_movement_changes_nothing() {
        let (mut c, a, _) = two();
        c.pointer_down((50.0, 10.0), NONE, 1);
        assert_eq!(c.pointer_up((50.0, 10.0)), None);
        assert!(c.undo().is_none());
        assert_eq!(c.selection(), &[a]);
    }

    #[test]
    fn value_bar_drags_and_clamps() {
        let (mut c, _, b) = two();
        let n = c.graph().node(b).unwrap();
        let (bx, by, bw, bh) = view::value_bar(n, 0);
        let start = (bx + bw * 0.5, by + bh * 0.5);
        assert_eq!(c.hit(start), Hit::Value(b, 0));
        c.pointer_down(start, NONE, 1);
        let ev = c.pointer_drag((start.0 + bw * 0.25, start.1), NONE);
        match ev {
            Some(Event::Value { value, .. }) => assert!((value - 0.75).abs() < 1e-4),
            e => panic!("{e:?}"),
        }
        c.pointer_drag((start.0 + 10_000.0, start.1), NONE);
        assert_eq!(c.graph().node(b).unwrap().inputs[0].value, Some(1.0));
        c.pointer_up(start);
        c.undo();
        assert_eq!(c.graph().node(b).unwrap().inputs[0].value, Some(0.5));
    }

    fn bar_pt(c: &Canvas, node: NodeId, i: usize, frac: f32) -> (f32, f32) {
        let (bx, by, bw, bh) = view::value_bar(c.graph().node(node).unwrap(), i);
        (bx + bw * frac, by + bh * 0.5)
    }

    fn val(c: &Canvas, node: NodeId) -> f32 {
        c.graph().node(node).unwrap().inputs[0].value.unwrap()
    }

    #[test]
    fn inputs_sit_below_the_outputs() {
        let mut c = Canvas::default();
        let n = c.graph_mut().add(
            NodeSpec::new("N")
                .output(Socket::new("o1", F))
                .output(Socket::new("o2", F))
                .input(Socket::new("i1", F))
                .input(Socket::new("i2", F)),
        );
        let n = c.graph().node(n).unwrap();
        let y = |dir, index| {
            view::port_pos(
                n,
                Port {
                    node: n.id,
                    dir,
                    index,
                },
            )
            .1
        };
        assert_eq!(view::rows(n), 4);
        assert!(y(Dir::Out, 0) < y(Dir::Out, 1));
        assert!(y(Dir::Out, 1) < y(Dir::In, 0));
        assert!(y(Dir::In, 0) < y(Dir::In, 1));
        assert_eq!(y(Dir::In, 1) - y(Dir::In, 0), view::ROW);
    }

    #[test]
    fn arrows_step_by_the_range_and_a_click_is_one_undo_step() {
        let (mut c, _, b) = two();
        let ev = c.pointer_down(bar_pt(&c, b, 0, 0.02), NONE, 1);
        assert!(matches!(ev, Some(Event::Value { value, .. }) if (value - 0.49).abs() < 1e-4));
        c.pointer_up(bar_pt(&c, b, 0, 0.02));
        c.pointer_down(bar_pt(&c, b, 0, 0.98), SHIFT, 1);
        c.pointer_up(bar_pt(&c, b, 0, 0.98));
        // shift is a tenth of a step
        assert!((val(&c, b) - 0.491).abs() < 1e-4);
        c.undo();
        assert!((val(&c, b) - 0.49).abs() < 1e-4);
        c.undo();
        assert_eq!(val(&c, b), 0.5);
    }

    #[test]
    fn clicking_a_number_types_it_and_enter_commits() {
        let (mut c, _, b) = two();
        let p = bar_pt(&c, b, 0, 0.5);
        c.pointer_down(p, NONE, 1);
        assert_eq!(c.pointer_up(p), None);
        assert!(c.editing());
        // everything is selected: typing replaces it; letters other than digits are ignored
        type_text(&mut c, "0x.25");
        let ev = key(&mut c, Key::Enter);
        assert_eq!(
            ev,
            Some(Event::Value {
                node: b,
                index: 0,
                value: 0.25
            })
        );
        assert!(!c.editing());
        assert_eq!(val(&c, b), 0.25);
        c.undo();
        assert_eq!(val(&c, b), 0.5);
    }

    #[test]
    fn a_typed_number_is_clamped_esc_and_nonsense_keep_the_old_value() {
        let (mut c, _, b) = two();
        let p = bar_pt(&c, b, 0, 0.5);
        for text in ["7", "-"] {
            c.pointer_down(p, NONE, 1);
            c.pointer_up(p);
            type_text(&mut c, text);
            key(&mut c, Key::Enter);
            if text == "7" {
                assert_eq!(val(&c, b), 1.0);
            }
        }
        // "-" is not a number
        assert_eq!(val(&c, b), 1.0);
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        type_text(&mut c, "0.1");
        assert_eq!(key(&mut c, Key::Escape), None);
        assert_eq!(val(&c, b), 1.0);
    }

    #[test]
    fn a_click_elsewhere_commits_a_typed_number_and_reports_it() {
        let (mut c, _, b) = two();
        let p = bar_pt(&c, b, 0, 0.5);
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        type_text(&mut c, "0.6");
        let ev = c.pointer_down((-50.0, 500.0), NONE, 1);
        assert!(matches!(ev, Some(Event::Value { value, .. }) if (value - 0.6).abs() < 1e-5));
        assert!(!c.editing());
    }

    #[test]
    fn integer_sockets_round_and_step_by_one() {
        let mut c = Canvas::default();
        let n = c.graph_mut().add(
            NodeSpec::new("I")
                .width(160.0)
                .input(Socket::new("n", F).value(3.0, (0.0, 10.0)).int()),
        );
        let p = bar_pt(&c, n, 0, 0.98);
        let ev = c.pointer_down(p, NONE, 1);
        assert!(matches!(ev, Some(Event::Value { value, .. }) if value == 4.0));
        c.pointer_up(p);
        let q = bar_pt(&c, n, 0, 0.5);
        c.pointer_down(q, NONE, 1);
        c.pointer_drag((q.0 + 7.0, q.1), NONE);
        assert_eq!(val(&c, n).fract(), 0.0);
        c.pointer_up(q);
    }

    #[test]
    fn ctrl_z_inside_a_text_field_undoes_typing_by_word_and_ctrl_y_redoes() {
        let (mut c, id) = fields();
        let p = field_pt(&c, id, 0);
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        let txt = |c: &Canvas| match &c.graph().node(id).unwrap().fields[0] {
            Field::Text { value, .. } => value.clone(),
            _ => unreachable!(),
        };
        ctrl(&mut c, 'a');
        type_text(&mut c, "hello world");
        assert_eq!(txt(&c), "hello world");
        let z = |c: &mut Canvas, shift| {
            c.key_down(&KeyEvent {
                key: Key::Char('z'),
                mods: Modifiers { shift, ..CTRL },
                repeat: false,
            })
        };
        // one run of typing is one step
        assert_eq!(
            z(&mut c, false),
            Some(Event::Text {
                node: id,
                index: 0,
                value: "ab".into()
            })
        );
        assert!(c.editing());
        ctrl(&mut c, 'y');
        assert_eq!(txt(&c), "hello world");
        // moving the caret ends the run
        key(&mut c, Key::Home);
        c.char_input('X');
        assert_eq!(txt(&c), "Xhello world");
        z(&mut c, false);
        assert_eq!(txt(&c), "hello world");
        z(&mut c, false);
        assert_eq!(txt(&c), "ab");
        z(&mut c, true);
        assert_eq!(txt(&c), "hello world");
        // nothing left to undo or redo: the text stays
        z(&mut c, false);
        z(&mut c, false);
        assert_eq!(txt(&c), "ab");
    }

    #[test]
    fn shift_drag_box_selects_and_empty_click_clears() {
        let (mut c, a, b) = two();
        c.pointer_down((-50.0, -50.0), SHIFT, 1);
        c.pointer_drag((450.0, 200.0), SHIFT);
        let ev = c.pointer_up((450.0, 200.0));
        assert!(matches!(ev, Some(Event::Selected(s)) if s.len() == 2));
        assert!(c.selection().contains(&a) && c.selection().contains(&b));
        let ev = c.pointer_down((-50.0, 500.0), NONE, 1);
        assert_eq!(ev, Some(Event::Selected(vec![])));
    }

    #[test]
    fn empty_drag_pans_and_wheel_zooms_at_the_cursor() {
        let (mut c, _, _) = two();
        c.pointer_down((10.0, 400.0), NONE, 1);
        c.pointer_drag((30.0, 420.0), NONE);
        c.pointer_up((30.0, 420.0));
        assert_eq!(c.view.pan, (20.0, 20.0));
        c.pointer_move((100.0, 100.0));
        let g = c.view.to_graph((100.0, 100.0));
        c.wheel(0.0, 2.0, NONE);
        let g2 = c.view.to_graph((100.0, 100.0));
        assert!(c.view.zoom > 1.0);
        assert!((g.0 - g2.0).abs() < 1e-3 && (g.1 - g2.1).abs() < 1e-3);
    }

    #[test]
    fn delete_removes_selection_with_its_links_and_undoes() {
        let (mut c, a, b) = two();
        c.pointer_down(out_pt(&c, a), NONE, 1);
        c.pointer_up(in_pt(&c, b, 0));
        c.select([a]);
        let ev = c.key_down(&KeyEvent {
            key: Key::Delete,
            mods: NONE,
            repeat: false,
        });
        assert!(
            matches!(ev, Some(Event::Removed { ref nodes, ref links }) if nodes == &[a] && links.len() == 1)
        );
        assert_eq!(c.graph().len(), 1);
        c.undo();
        assert_eq!(c.graph().len(), 2);
        assert_eq!(c.graph().links().len(), 1);
    }

    #[test]
    fn hovering_a_wire_is_found() {
        let (mut c, a, b) = two();
        c.pointer_down(out_pt(&c, a), NONE, 1);
        c.pointer_up(in_pt(&c, b, 0));
        let (o, i) = (out_pt(&c, a), in_pt(&c, b, 0));
        let mid = ((o.0 + i.0) * 0.5, (o.1 + i.1) * 0.5);
        assert!(matches!(c.hit(mid), Hit::Link(_)));
    }

    #[test]
    fn frame_all_fits_the_nodes() {
        let (mut c, _, _) = two();
        c.size = (400.0, 300.0);
        c.frame_all();
        let (x, _) = c.view.to_screen((420.0, 0.0));
        assert!(x <= 400.0 && c.view.zoom < 1.0);
    }

    const CTRL: Modifiers = Modifiers {
        shift: false,
        ctrl: true,
        alt: false,
    };

    fn key(c: &mut Canvas, k: Key) -> Option<Event> {
        c.key_down(&KeyEvent {
            key: k,
            mods: NONE,
            repeat: false,
        })
    }

    fn center(r: (f32, f32, f32, f32)) -> (f32, f32) {
        (r.0 + r.2 * 0.5, r.1 + r.3 * 0.5)
    }

    /// One node at the origin with every kind of field.
    fn fields() -> (Canvas, NodeId) {
        let mut c = Canvas::default();
        c.size = (800.0, 600.0);
        let id = c.graph_mut().add(
            NodeSpec::new("F")
                .at(100.0, 100.0)
                .width(200.0)
                .input(Socket::new("in", F))
                .field(Field::text("ab"))
                .field(Field::button("Go"))
                .field(Field::dropdown(["one", "two", "three"], 0))
                .field(Field::Color(gui_core::rgb(0xff0000)))
                .field(Field::text_area("x\ny")),
        );
        (c, id)
    }

    fn field_pt(c: &Canvas, id: NodeId, i: usize) -> (f32, f32) {
        center(view::field_rect(c.graph().node(id).unwrap(), i))
    }

    /// A slider drawn and handled by the app: its data is the value 0..1.
    struct Bar;

    impl crate::graph::CustomWidget for Bar {
        fn paint(
            &self,
            data: &dyn std::any::Any,
            r: gui_core::Rect,
            _zoom: f32,
            out: &mut Vec<gui_core::DrawCmd>,
        ) {
            let v = *data.downcast_ref::<f32>().unwrap();
            out.push(gui_core::DrawCmd::Rect {
                rect: gui_core::Rect { w: r.w * v, ..r },
                color: gui_core::Color::WHITE,
                radius: gui_core::Corners::ZERO,
                border_width: 0.0,
                border_color: gui_core::Color::TRANSPARENT,
            });
        }

        fn pointer(
            &self,
            data: &Rc<dyn std::any::Any>,
            ev: &crate::graph::FieldPointer,
        ) -> Option<Rc<dyn std::any::Any>> {
            if ev.phase == Phase::Up {
                return None;
            }
            let v = (ev.pos.0 / ev.size.0).clamp(0.0, 1.0);
            (data.downcast_ref::<f32>() != Some(&v)).then(|| Rc::new(v) as Rc<dyn std::any::Any>)
        }
    }

    fn custom() -> (Canvas, NodeId) {
        let mut c = Canvas::default();
        c.size = (800.0, 600.0);
        let id = c.graph_mut().add(
            NodeSpec::new("C")
                .at(100.0, 100.0)
                .width(200.0)
                .field(Field::custom(Bar, 0.0f32, 30.0)),
        );
        (c, id)
    }

    fn bar_value(c: &Canvas, id: NodeId) -> f32 {
        match &c.graph().node(id).unwrap().fields[0] {
            Field::Custom(cf) => *cf.get::<f32>().unwrap(),
            _ => panic!(),
        }
    }

    #[test]
    fn a_custom_field_gets_the_pointer_in_field_units_and_one_undo_step() {
        let (mut c, id) = custom();
        let (x, y, w, h) = view::field_rect(c.graph().node(id).unwrap(), 0);
        assert_eq!(h, 30.0);
        let mid = (x + w * 0.5, y + h * 0.5);
        let ev = c.pointer_down(mid, NONE, 1);
        assert_eq!(
            ev,
            Some(Event::Custom {
                node: id,
                index: 0,
                done: false
            })
        );
        assert!((bar_value(&c, id) - 0.5).abs() < 1e-3);
        let e = c.pointer_drag((x + w * 0.9, mid.1), NONE);
        assert_eq!(
            e,
            Some(Event::Custom {
                node: id,
                index: 0,
                done: false
            })
        );
        // the pointer may leave the field; the widget clamps
        c.pointer_drag((x + w * 3.0, mid.1), NONE);
        assert_eq!(bar_value(&c, id), 1.0);
        let up = c.pointer_up((x + w * 3.0, mid.1));
        assert_eq!(
            up,
            Some(Event::Custom {
                node: id,
                index: 0,
                done: true
            })
        );
        // the whole gesture is one undo step
        c.undo();
        assert_eq!(bar_value(&c, id), 0.0);
        c.redo();
        assert_eq!(bar_value(&c, id), 1.0);
    }

    #[test]
    fn escape_puts_a_custom_field_back() {
        let (mut c, id) = custom();
        let (x, y, w, h) = view::field_rect(c.graph().node(id).unwrap(), 0);
        c.pointer_down((x + w * 0.5, y + h * 0.5), NONE, 1);
        c.pointer_drag((x + w * 0.8, y + h * 0.5), NONE);
        c.cancel();
        assert_eq!(bar_value(&c, id), 0.0);
        assert_eq!(c.take_late(), Some(Event::Replaced));
        assert!(!c.dragging());
    }

    #[test]
    fn a_custom_field_stretches_and_paints_inside_its_box() {
        let mut c = Canvas::default();
        let id = c.graph_mut().add(
            NodeSpec::new("C")
                .width(200.0)
                .extra_height(20.0)
                .field(Field::custom(Bar, 0.5f32, 30.0).stretch()),
        );
        let n = c.graph().node(id).unwrap();
        assert_eq!(view::field_h(n, 0), 50.0);
        let mut out = Vec::new();
        crate::paint::paint(
            &c,
            &crate::paint::Style::themed(),
            gui_core::Rect {
                x: 0.0,
                y: 0.0,
                w: 800.0,
                h: 600.0,
            },
            &mut out,
        );
        // the widget's rect is half the field's width
        assert!(out.iter().any(|d| matches!(d, gui_core::DrawCmd::Rect { rect, color, .. }
            if *color == gui_core::Color::WHITE && (rect.w - (200.0 - 2.0 * view::PAD) * 0.5).abs() < 0.5)));
    }

    #[test]
    fn statuses_mark_nodes_and_only_the_root_shows_them() {
        let (mut c, a, _) = two();
        c.take_dirty();
        c.set_status(a, Status::Failed("x".into()));
        assert!(c.take_dirty());
        c.set_status(a, Status::Failed("x".into()));
        assert!(!c.take_dirty(), "the same status changes nothing");
        let draw = |c: &Canvas| {
            let mut out = Vec::new();
            crate::paint::paint(
                c,
                &crate::paint::Style::themed(),
                gui_core::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 800.0,
                    h: 600.0,
                },
                &mut out,
            );
            out.iter()
                .filter(|d| {
                    matches!(d, gui_core::DrawCmd::Rect { border_color, .. }
                    if border_color.r > 0.9 && border_color.g < 0.3 && border_color.b < 0.3)
                })
                .count()
        };
        assert!(draw(&c) >= 2, "a red dot and a red border");
        c.set_statuses([(a, Status::Done)]);
        assert_eq!(c.status(a), None, "Done clears the mark");
        assert_eq!(draw(&c), 0);
        c.set_statuses([(a, Status::Running(Some(0.5)))]);
        assert_eq!(c.status(a), Some(&Status::Running(Some(0.5))));
    }

    #[test]
    fn m_mutes_and_unmutes_the_selection_with_undo() {
        let (mut c, a, b) = two();
        c.select([a, b]);
        assert_eq!(key(&mut c, Key::Char('m')), Some(Event::Muted(vec![a, b])));
        assert!(c.graph().node(a).unwrap().muted && c.graph().node(b).unwrap().muted);
        key(&mut c, Key::Char('m'));
        assert!(!c.graph().node(a).unwrap().muted);
        c.undo();
        assert!(c.graph().node(a).unwrap().muted);
    }

    #[test]
    fn the_arrow_and_h_collapse_a_node() {
        let (mut c, a, _) = two();
        let before = view::node_h(c.graph().node(a).unwrap());
        // the arrow is at the header's left
        assert_eq!(c.hit((10.0, 10.0)), Hit::Chevron(a));
        assert_eq!(
            c.pointer_down((10.0, 10.0), NONE, 1),
            Some(Event::Collapsed(vec![a]))
        );
        c.pointer_up((10.0, 10.0));
        let n = c.graph().node(a).unwrap();
        assert!(n.collapsed && view::node_h(n) == view::HEADER && view::node_h(n) < before);
        // sockets gather on the header
        let p = view::port_pos(
            n,
            Port {
                node: a,
                dir: Dir::Out,
                index: 0,
            },
        );
        assert_eq!(p.1, view::HEADER * 0.5);
        c.select([a]);
        key(&mut c, Key::Char('h'));
        assert!(!c.graph().node(a).unwrap().collapsed);
    }

    #[test]
    fn a_multi_input_keeps_every_link() {
        let mut c = Canvas::default();
        let mk = |c: &mut Canvas, x: f32| {
            c.graph_mut()
                .add(NodeSpec::new("S").at(x, 0.0).output(Socket::new("o", F)))
        };
        let (a, b) = (mk(&mut c, 0.0), mk(&mut c, 0.0));
        let j = c.graph_mut().add(
            NodeSpec::new("Join")
                .at(300.0, 0.0)
                .input(Socket::new("in", F).multi()),
        );
        let to = Port {
            node: j,
            dir: Dir::In,
            index: 0,
        };
        for n in [a, b] {
            let from = Port {
                node: n,
                dir: Dir::Out,
                index: 0,
            };
            let (l, replaced) = c.graph_mut().link(from, to, &same_or_any).unwrap();
            assert_eq!((l.to, replaced), (to, None));
        }
        assert_eq!(c.graph().links_into(to).count(), 2);
        // grabbing a multi-input does not tear a link off
        let p = in_pt(&c, j, 0);
        assert_eq!(c.pointer_down(p, NONE, 1), None);
        c.cancel();
        assert_eq!(c.graph().links_into(to).count(), 2);
        // the wires fan out instead of landing on one point
        let ls: Vec<Link> = c.graph().links_into(to).collect();
        let (w0, w1) = (c.wire(ls[0]).unwrap(), c.wire(ls[1]).unwrap());
        assert!(w0[3].1 != w1[3].1);
    }

    #[test]
    fn shift_click_on_a_wire_adds_a_reroute_that_undoes() {
        let (mut c, a, b) = two();
        c.pointer_down(out_pt(&c, a), NONE, 1);
        c.pointer_up(in_pt(&c, b, 0));
        let (o, i) = (out_pt(&c, a), in_pt(&c, b, 0));
        let mid = ((o.0 + i.0) * 0.5, (o.1 + i.1) * 0.5);
        let ev = c.pointer_down(mid, SHIFT, 1);
        let Some(Event::RerouteAdded { node, .. }) = ev else {
            panic!("{ev:?}")
        };
        c.pointer_up(mid);
        assert!(c.graph().node(node).unwrap().reroute);
        assert_eq!(c.graph().links().len(), 2);
        assert_eq!(c.graph().len(), 3);
        // the wire still runs from A to B, through the dot
        assert!(
            c.graph()
                .links()
                .iter()
                .any(|l| l.from.node == a && l.to.node == node)
        );
        assert!(
            c.graph()
                .links()
                .iter()
                .any(|l| l.from.node == node && l.to.node == b)
        );
        c.undo();
        assert_eq!((c.graph().len(), c.graph().links().len()), (2, 1));
    }

    #[test]
    fn resizing_changes_width_and_only_stretches_flexible_nodes() {
        let (mut c, id) = fields();
        let n = c.graph().node(id).unwrap();
        let (x, y) = (n.pos.0 + n.width - 3.0, n.pos.1 + view::node_h(n) - 3.0);
        assert_eq!(c.hit((x, y)), Hit::Resize(id));
        let h0 = view::node_h(n);
        c.pointer_down((x, y), NONE, 1);
        c.pointer_drag((x + 60.0, y + 40.0), NONE);
        assert_eq!(c.pointer_up((x + 60.0, y + 40.0)), Some(Event::Resized(id)));
        let n = c.graph().node(id).unwrap();
        assert_eq!(n.width, 260.0);
        assert_eq!(n.extra_h, 40.0);
        assert_eq!(view::node_h(n), h0 + 40.0);
        // never narrower than the minimum
        let (x, y) = (n.pos.0 + n.width - 3.0, n.pos.1 + view::node_h(n) - 3.0);
        c.pointer_down((x, y), NONE, 1);
        c.pointer_drag((x - 1000.0, y), NONE);
        c.pointer_up((x - 1000.0, y));
        assert_eq!(c.graph().node(id).unwrap().width, view::MIN_W);
        // a node with no stretching field keeps its height
        let (mut c, _, b) = two();
        let n = c.graph().node(b).unwrap();
        let (x, y) = (n.pos.0 + n.width - 3.0, n.pos.1 + view::node_h(n) - 3.0);
        c.pointer_down((x, y), NONE, 1);
        c.pointer_drag((x + 30.0, y + 80.0), NONE);
        c.pointer_up((x + 30.0, y + 80.0));
        assert_eq!(c.graph().node(b).unwrap().extra_h, 0.0);
    }

    #[test]
    fn a_button_fires_on_release_over_it() {
        let (mut c, id) = fields();
        let p = field_pt(&c, id, 1);
        c.pointer_down(p, NONE, 1);
        assert_eq!(c.pointer_up(p), Some(Event::Button { node: id, index: 1 }));
        c.pointer_down(p, NONE, 1);
        assert_eq!(c.pointer_up((0.0, 0.0)), None);
    }

    #[test]
    fn a_dropdown_opens_picks_and_undoes() {
        let (mut c, id) = fields();
        let p = field_pt(&c, id, 2);
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        let (r, n) = c.dropdown_box().expect("open");
        assert_eq!(n, 3);
        let item = center(popup::dropdown_item(r, 2, c.ui_scale()));
        assert_eq!(
            c.pointer_down(item, NONE, 1),
            Some(Event::Choice {
                node: id,
                index: 2,
                selected: 2
            })
        );
        assert!(c.dropdown_box().is_none());
        let sel = |c: &Canvas| match &c.graph().node(id).unwrap().fields[2] {
            Field::Dropdown { selected, .. } => *selected,
            _ => unreachable!(),
        };
        assert_eq!(sel(&c), 2);
        c.undo();
        assert_eq!(sel(&c), 0);
        // clicking away closes it without a choice
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        assert_eq!(c.pointer_down((700.0, 500.0), NONE, 1), None);
        assert!(c.popup.is_none());
    }

    #[test]
    fn the_color_picker_changes_the_field_as_one_undo_step() {
        let (mut c, id) = fields();
        let p = field_pt(&c, id, 3);
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        let l = c.color_box().expect("open");
        // a preset swatch (the green one)
        let sw = center(l.swatches[5]);
        let ev = c.pointer_down(sw, NONE, 1);
        c.pointer_up(sw);
        let Some(Event::Color { color, .. }) = ev else {
            panic!("{ev:?}")
        };
        assert_eq!(color, gui_core::rgb(popup::PRESETS[5]));
        // dragging the square keeps the hue and changes value
        let sv = l.sv;
        c.pointer_down((sv.0 + sv.2 * 0.5, sv.1 + 1.0), NONE, 1);
        let ev = c.pointer_drag((sv.0 + sv.2 * 0.5, sv.1 + sv.3 * 0.5), NONE);
        assert!(matches!(ev, Some(Event::Color { .. })));
        c.pointer_up((sv.0 + sv.2 * 0.5, sv.1 + sv.3 * 0.5));
        assert!(c.popup.is_some(), "the picker stays open for more");
        c.pointer_down((790.0, 590.0), NONE, 1);
        assert!(c.popup.is_none());
        c.undo();
        let col = |c: &Canvas| match &c.graph().node(id).unwrap().fields[3] {
            Field::Color(x) => *x,
            _ => unreachable!(),
        };
        assert_eq!(col(&c), gui_core::rgb(0xff0000));
    }

    #[test]
    fn typing_into_a_text_field_edits_commits_and_undoes() {
        let (mut c, id) = fields();
        let p = field_pt(&c, id, 0);
        c.pointer_down((p.0 + 500.0, p.1), NONE, 1);
        c.pointer_up(p);
        // far to the right of the text is outside the node: that was a miss, press properly
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        assert!(c.editing());
        assert_eq!(
            c.char_input('c'),
            Some(Event::Text {
                node: id,
                index: 0,
                value: "abc".into()
            })
        );
        assert_eq!(
            key(&mut c, Key::Backspace),
            Some(Event::Text {
                node: id,
                index: 0,
                value: "ab".into()
            })
        );
        c.char_input('!');
        key(&mut c, Key::Enter);
        assert!(!c.editing());
        let txt = |c: &Canvas| match &c.graph().node(id).unwrap().fields[0] {
            Field::Text { value, .. } => value.clone(),
            _ => unreachable!(),
        };
        assert_eq!(txt(&c), "ab!");
        c.undo();
        assert_eq!(txt(&c), "ab");
    }

    #[test]
    fn esc_cancels_a_text_edit_and_keys_do_not_leak_while_editing() {
        let (mut c, id) = fields();
        let p = field_pt(&c, id, 0);
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        c.char_input('z');
        c.select([id]);
        // M types nothing special while editing and must not mute
        key(&mut c, Key::Char('m'));
        assert!(!c.graph().node(id).unwrap().muted);
        let ev = key(&mut c, Key::Escape);
        assert!(matches!(ev, Some(Event::Text { ref value, .. }) if value == "ab"));
        assert!(!c.editing());
        assert!(c.undo().is_none());
    }

    #[test]
    fn a_text_area_takes_enter_and_moves_between_lines() {
        let (mut c, id) = fields();
        let p = field_pt(&c, id, 4);
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        key(&mut c, Key::Enter);
        assert!(c.editing(), "Enter adds a line in a text area");
        c.char_input('q');
        let v = match &c.graph().node(id).unwrap().fields[4] {
            Field::Text { value, .. } => value.clone(),
            _ => unreachable!(),
        };
        assert!(v.contains('\n') && v.contains('q'));
        let ev = c.key_down(&KeyEvent {
            key: Key::Enter,
            mods: CTRL,
            repeat: false,
        });
        assert_eq!(ev, None);
        assert!(!c.editing(), "Ctrl+Enter commits");
    }

    #[test]
    fn dropping_a_link_on_a_node_body_picks_its_first_free_matching_socket() {
        let (mut c, a, b) = two();
        c.pointer_down(out_pt(&c, a), NONE, 1);
        // B's body, away from its sockets
        let n = c.graph().node(b).unwrap();
        let body = (n.pos.0 + n.width * 0.5, n.pos.1 + view::HEADER + 3.0);
        c.pointer_drag(body, NONE);
        let ev = c.pointer_up(body);
        let Some(Event::Linked { link, .. }) = ev else {
            panic!("{ev:?}")
        };
        assert_eq!((link.to.node, link.to.index), (b, 0));
    }

    fn shifted(c: &mut Canvas, k: char) -> Option<Event> {
        c.key_down(&KeyEvent {
            key: Key::Char(k),
            mods: SHIFT,
            repeat: false,
        })
    }

    fn ctrl(c: &mut Canvas, k: char) -> Option<Event> {
        c.key_down(&KeyEvent {
            key: Key::Char(k),
            mods: CTRL,
            repeat: false,
        })
    }

    fn catalog() -> Catalog {
        Catalog::new()
            .add("Math", "Add", || {
                NodeSpec::new("Add")
                    .input(Socket::new("a", F))
                    .output(Socket::new("o", F))
            })
            .add("Math", "Multiply", || {
                NodeSpec::new("Multiply").output(Socket::new("o", F))
            })
            .add("Input", "Float", || {
                NodeSpec::new("Float").output(Socket::new("v", F))
            })
    }

    fn type_text(c: &mut Canvas, t: &str) {
        for ch in t.chars() {
            c.char_input(ch);
        }
    }

    #[test]
    fn middle_drag_pans_and_right_click_opens_menus() {
        let (mut c, a, _) = two();
        c.size = (800.0, 600.0);
        c.set_catalog(catalog());
        c.aux_down(MouseButton::Middle, (10.0, 400.0));
        c.aux_drag((40.0, 430.0));
        c.aux_up((40.0, 430.0));
        assert_eq!(c.view.pan, (30.0, 30.0));
        assert!(c.popup.is_none());
        // right click on empty canvas: the add menu, at the pointer
        c.aux_down(MouseButton::Right, (300.0, 300.0));
        c.aux_up((300.0, 300.0));
        assert!(c.add_menu().is_some());
        c.cancel();
        c.popup = None;
        // right click on a node: its actions, and the node is selected
        let p = (
            c.view.to_screen((50.0, 10.0)).0,
            c.view.to_screen((50.0, 10.0)).1,
        );
        c.aux_down(MouseButton::Right, p);
        c.aux_up(p);
        assert!(c.actions_box().is_some());
        assert_eq!(c.selection(), &[a]);
        // a right drag is not a click
        c.popup = None;
        c.aux_down(MouseButton::Right, (300.0, 300.0));
        c.aux_up((340.0, 300.0));
        assert!(c.popup.is_none());
    }

    #[test]
    fn shift_a_searches_and_adds_at_the_pointer() {
        let (mut c, _, _) = two();
        c.size = (800.0, 600.0);
        c.set_catalog(catalog());
        c.pointer_move((200.0, 250.0));
        shifted(&mut c, 'a');
        let m = c.add_menu().expect("open");
        // categories first
        assert_eq!(m.cats, ["Math", "Input"]);
        assert_eq!(m.rows.len(), 2);
        type_text(&mut c, "mul");
        let m = c.add_menu().unwrap();
        assert_eq!(m.rows.len(), 1);
        let ev = key(&mut c, Key::Enter);
        let Some(Event::Added(ids)) = ev else {
            panic!("{ev:?}")
        };
        assert_eq!(c.graph().node(ids[0]).unwrap().title, "Multiply");
        assert_eq!(c.graph().node(ids[0]).unwrap().pos, (200.0, 250.0));
        assert_eq!(c.selection(), &ids[..]);
        assert!(c.popup.is_none());
        c.undo();
        assert_eq!(c.graph().len(), 2);
    }

    #[test]
    fn the_menu_opens_categories_by_mouse_and_keys() {
        let (mut c, _, _) = two();
        c.size = (800.0, 600.0);
        c.set_catalog(catalog());
        c.pointer_move((100.0, 100.0));
        shifted(&mut c, 'a');
        // hover the Math row: its submenu opens, then click Add in it
        let m = c.add_menu().unwrap();
        let s = c.ui_scale();
        let row = center(popup::menu_row(m.main, 0, s));
        c.pointer_move(row);
        let m = c.add_menu().unwrap();
        let (sr, kinds) = m.sub.expect("submenu");
        assert_eq!(kinds.len(), 2);
        let item = center(popup::sub_row(sr, 0, s));
        c.pointer_move(item);
        let ev = c.pointer_down(item, NONE, 1);
        let Some(Event::Added(ids)) = ev else {
            panic!("{ev:?}")
        };
        assert_eq!(c.graph().node(ids[0]).unwrap().title, "Add");
        // keyboard: Down to Input, Right into it, Enter picks Float
        shifted(&mut c, 'a');
        key(&mut c, Key::Down);
        key(&mut c, Key::Right);
        let ev = key(&mut c, Key::Enter);
        let Some(Event::Added(ids)) = ev else {
            panic!("{ev:?}")
        };
        assert_eq!(c.graph().node(ids[0]).unwrap().title, "Float");
        // Esc closes without adding
        shifted(&mut c, 'a');
        key(&mut c, Key::Escape);
        assert!(c.popup.is_none());
    }

    #[test]
    fn a_wire_dropped_on_empty_canvas_opens_the_menu_and_connects_the_new_node() {
        let (mut c, a, _) = two();
        c.size = (800.0, 600.0);
        c.set_catalog(catalog());
        c.pointer_down(out_pt(&c, a), NONE, 1);
        c.pointer_drag((200.0, 400.0), NONE);
        let ev = c.pointer_up((200.0, 400.0));
        assert!(matches!(ev, Some(Event::LinkDropped { .. })));
        type_text(&mut c, "add");
        let ev = key(&mut c, Key::Enter);
        let Some(Event::Added(ids)) = ev else {
            panic!("{ev:?}")
        };
        let l = c.graph().links().last().copied().expect("connected");
        assert_eq!((l.from.node, l.to.node), (a, ids[0]));
    }

    #[test]
    fn copy_paste_duplicate_and_x() {
        let (mut c, a, b) = two();
        c.size = (800.0, 600.0);
        c.pointer_down(out_pt(&c, a), NONE, 1);
        c.pointer_up(in_pt(&c, b, 0));
        c.select([a, b]);
        // duplicate keeps the link between the copies and selects them
        let ev = shifted(&mut c, 'd');
        let Some(Event::Added(ids)) = ev else {
            panic!("{ev:?}")
        };
        assert_eq!(
            (ids.len(), c.graph().len(), c.graph().links().len()),
            (2, 4, 2)
        );
        assert_eq!(c.selection(), &ids[..]);
        assert_eq!(c.graph().node(ids[0]).unwrap().pos, (24.0, 24.0));
        // copy, then paste at the pointer
        c.select([a]);
        ctrl(&mut c, 'c');
        c.pointer_move((500.0, 300.0));
        let ev = ctrl(&mut c, 'v');
        let Some(Event::Added(p)) = ev else {
            panic!("{ev:?}")
        };
        assert_eq!(c.graph().node(p[0]).unwrap().pos, (500.0, 300.0));
        // pasting twice makes two more
        ctrl(&mut c, 'v');
        assert_eq!(c.graph().len(), 6);
        // X deletes the selection; cut removes it and keeps it for pasting
        let ev = key(&mut c, Key::Char('x'));
        assert!(matches!(ev, Some(Event::Removed { .. })));
        c.select([a]);
        ctrl(&mut c, 'x');
        assert!(c.graph().node(a).is_none());
        let n = c.graph().len();
        ctrl(&mut c, 'v');
        assert_eq!(c.graph().len(), n + 1);
    }

    struct Mem(std::cell::RefCell<Option<String>>);
    impl gui_core::Clipboard for Mem {
        fn get(&self) -> Option<String> {
            self.0.borrow().clone()
        }
        fn set(&self, text: &str) {
            *self.0.borrow_mut() = Some(text.to_owned());
        }
    }

    #[test]
    fn text_selection_with_keys_replace_copy_and_paste() {
        gui_core::set_clipboard(Box::new(Mem(Default::default())));
        let (mut c, id) = fields();
        let p = field_pt(&c, id, 0);
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        let txt = |c: &Canvas| match &c.graph().node(id).unwrap().fields[0] {
            Field::Text { value, .. } => value.clone(),
            _ => unreachable!(),
        };
        // Ctrl+A selects everything; typing replaces it
        ctrl(&mut c, 'a');
        assert_eq!(c.selected_text().as_deref(), Some("ab"));
        c.char_input('z');
        assert_eq!(txt(&c), "z");
        // Shift+Left extends from the caret; Backspace deletes the selection
        type_text(&mut c, "yx");
        c.key_down(&KeyEvent {
            key: Key::Left,
            mods: SHIFT,
            repeat: false,
        });
        c.key_down(&KeyEvent {
            key: Key::Left,
            mods: SHIFT,
            repeat: false,
        });
        assert_eq!(c.selected_text().as_deref(), Some("yx"));
        key(&mut c, Key::Backspace);
        assert_eq!(txt(&c), "z");
        // a plain arrow collapses a selection to its edge
        ctrl(&mut c, 'a');
        key(&mut c, Key::Left);
        assert!(c.selected_text().is_none());
        assert_eq!(c.edit.as_ref().unwrap().cursor, 0);
        // Ctrl+X puts the selection on the clipboard and removes it
        ctrl(&mut c, 'a');
        ctrl(&mut c, 'x');
        assert_eq!(txt(&c), "");
        assert_eq!(gui_core::clipboard_text().as_deref(), Some("z"));
        // Ctrl+V pastes it back
        ctrl(&mut c, 'v');
        assert_eq!(txt(&c), "z");
    }

    #[test]
    fn dragging_and_double_clicking_select_text() {
        let (mut c, id) = fields();
        let r = view::field_rect(c.graph().node(id).unwrap(), 0);
        let (y, left) = (r.1 + r.3 * 0.5, r.0 + 5.0);
        c.pointer_down((left + 1.0, y), NONE, 1);
        c.pointer_drag((r.0 + r.2 - 1.0, y), NONE);
        c.pointer_up((r.0 + r.2 - 1.0, y));
        assert_eq!(c.selected_text().as_deref(), Some("ab"));
        assert!(
            !c.edit.as_ref().unwrap().sel.is_empty(),
            "spans are ready to paint"
        );
        // a double click selects the word
        c.pointer_down((left + 1.0, y), NONE, 2);
        c.pointer_up((left + 1.0, y));
        assert_eq!(c.selected_text().as_deref(), Some("ab"));
    }

    #[test]
    fn popups_follow_the_zoom() {
        let (mut c, id) = fields();
        let p = field_pt(&c, id, 3);
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        let w1 = c.color_box().unwrap().panel.2;
        c.popup = None;
        c.view.zoom = 2.0;
        let p = c.view.to_screen(field_pt(&c, id, 3));
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        let w2 = c.color_box().unwrap().panel.2;
        assert!((w2 / w1 - 2.0).abs() < 1e-4);
    }

    #[test]
    fn number_fields_drag_clamp_round_and_toggles_flip() {
        let mut c = Canvas::default();
        let id = c.graph_mut().add(
            NodeSpec::new("N")
                .at(0.0, 0.0)
                .width(200.0)
                .field(Field::number("x", 0.0, 0.0, 10.0))
                .field(Field::integer("n", 2, 0, 10))
                .field(Field::toggle("on", false)),
        );
        let val = |c: &Canvas, i: usize| match &c.graph().node(id).unwrap().fields[i] {
            Field::Number { value, .. } => *value,
            _ => unreachable!(),
        };
        let r = view::field_rect(c.graph().node(id).unwrap(), 0);
        let p = center(r);
        c.pointer_down(p, NONE, 1);
        let ev = c.pointer_drag((p.0 + r.2 * 0.5, p.1), NONE);
        assert!(matches!(ev, Some(Event::Number { value, .. }) if (value - 5.0).abs() < 1e-3));
        c.pointer_drag((p.0 + 10_000.0, p.1), NONE);
        assert_eq!(val(&c, 0), 10.0);
        c.pointer_up(p);
        c.undo();
        assert_eq!(val(&c, 0), 0.0);
        // an integer field only takes whole values
        let p = field_pt(&c, id, 1);
        c.pointer_down(p, NONE, 1);
        c.pointer_drag((p.0 + 13.0, p.1), NONE);
        c.pointer_up(p);
        assert_eq!(val(&c, 1).fract(), 0.0);
        // the check box flips on press, as one undo step
        let p = field_pt(&c, id, 2);
        let ev = c.pointer_down(p, NONE, 1);
        assert!(matches!(ev, Some(Event::Toggled { value: true, .. })));
        c.pointer_up(p);
        c.undo();
        assert!(matches!(
            c.graph().node(id).unwrap().fields[2],
            Field::Toggle { value: false, .. }
        ));
    }

    /// A -> B -> C, B selected.
    fn chain() -> (Canvas, NodeId, NodeId, NodeId) {
        let mut c = Canvas::default();
        c.size = (800.0, 600.0);
        let g = c.graph_mut();
        let a = g.add(NodeSpec::new("A").output(Socket::new("out", F)));
        let b = g.add(
            NodeSpec::new("B")
                .at(200.0, 0.0)
                .input(Socket::new("in", F))
                .output(Socket::new("res", F)),
        );
        let n = g.add(
            NodeSpec::new("C")
                .at(400.0, 0.0)
                .input(Socket::new("in", F)),
        );
        let p = |node, dir, index| Port { node, dir, index };
        g.link(p(a, Dir::Out, 0), p(b, Dir::In, 0), &same_or_any)
            .unwrap();
        g.link(p(b, Dir::Out, 0), p(n, Dir::In, 0), &same_or_any)
            .unwrap();
        c.select([b]);
        (c, a, b, n)
    }

    #[test]
    fn ctrl_g_groups_the_selection_and_undo_brings_it_back() {
        let (mut c, _, b, _) = chain();
        let ev = ctrl(&mut c, 'g');
        let Some(Event::Grouped { group, nodes }) = ev else {
            panic!("{ev:?}")
        };
        assert_eq!(nodes, vec![b]);
        assert_eq!(c.selection(), &[group]);
        assert!(c.graph().node(b).is_none());
        assert_eq!(c.graph().node(group).unwrap().inputs.len(), 1);
        c.undo();
        assert!(c.graph().node(b).is_some() && c.graph().node(group).is_none());
        assert_eq!(c.graph().links().len(), 2);
    }

    #[test]
    fn ctrl_alt_g_ungroups() {
        let (mut c, _, _, _) = chain();
        ctrl(&mut c, 'g');
        let ev = c.key_down(&KeyEvent {
            key: Key::Char('g'),
            mods: Modifiers { alt: true, ..CTRL },
            repeat: false,
        });
        assert!(matches!(ev, Some(Event::Ungrouped { .. })));
        assert_eq!(c.graph().len(), 3);
        assert_eq!(c.graph().links().len(), 2);
    }

    #[test]
    fn tab_enters_and_leaves_a_group_and_the_group_follows_its_inside() {
        let (mut c, a, b, n) = chain();
        ctrl(&mut c, 'g');
        let group = c.selection()[0];
        let ev = key(&mut c, Key::Tab);
        assert_eq!(ev, Some(Event::Entered(group)));
        assert_eq!((c.depth(), c.path()), (1, vec![group]));
        assert_eq!(c.path_titles(), vec!["Group".to_string()]);
        // inside: B and the two interface nodes
        assert_eq!(c.graph().len(), 3);
        // the whole graph from the top still has the group in place
        assert_eq!(c.with_root(|g| g.len()), 3);
        assert!(c.with_root(|g| g.node(a).is_some() && g.node(n).is_some()));
        // link B's second... add a new input through the empty socket of Group Input
        let (gi, _) = c.graph().group_io().unwrap();
        let x = c
            .graph_mut()
            .add(NodeSpec::new("X").input(Socket::new("extra", F)));
        let from = Port {
            node: gi,
            dir: Dir::Out,
            index: 1,
        };
        assert!(c.graph().socket(from).unwrap().virt);
        let to = Port {
            node: x,
            dir: Dir::In,
            index: 0,
        };
        c.link_ports(from, to).unwrap();
        assert_eq!(c.graph().socket(from).unwrap().name, "extra");
        assert!(c.graph().node(gi).unwrap().outputs.last().unwrap().virt);
        // leaving updates the group's sockets and is one undo step out there
        let ev = key(&mut c, Key::Tab);
        assert_eq!(ev, Some(Event::Exited(group)));
        assert_eq!(c.depth(), 0);
        assert_eq!(c.graph().node(group).unwrap().inputs.len(), 2);
        assert_eq!(c.graph().node(group).unwrap().inputs[1].name, "extra");
        c.undo();
        assert_eq!(c.graph().node(group).unwrap().inputs.len(), 1);
        let _ = b;
    }

    #[test]
    fn a_group_interface_node_cannot_be_deleted_or_muted() {
        let (mut c, _, _, _) = chain();
        ctrl(&mut c, 'g');
        key(&mut c, Key::Tab);
        let (gi, go) = c.graph().group_io().unwrap();
        c.select([gi, go]);
        assert_eq!(key(&mut c, Key::Char('x')), None);
        assert_eq!(key(&mut c, Key::Char('m')), None);
        assert!(c.graph().node(gi).is_some() && c.graph().node(go).is_some());
    }

    #[test]
    fn double_clicking_a_group_header_enters_it() {
        let (mut c, _, _, _) = chain();
        ctrl(&mut c, 'g');
        let g = c.selection()[0];
        let n = c.graph().node(g).unwrap();
        let p = c
            .view
            .to_screen((n.pos.0 + n.width * 0.5, n.pos.1 + view::HEADER * 0.5));
        c.pointer_down(p, NONE, 1);
        c.pointer_up(p);
        assert_eq!(c.pointer_down(p, NONE, 2), Some(Event::Entered(g)));
    }
}
