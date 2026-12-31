//! The graph: nodes with typed sockets and the links between them. Plain data, no UI, no
//! drawing: it enforces the rules of a valid graph (one link into an input, compatible types,
//! no cycles) so the canvas and the app can both edit it without checking.

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use gui_core::{Color, DrawCmd, Image, Modifiers, Rect, rgb};

/// Identity of a node. Never reused within one graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

/// What flows through a socket. The numbers mean whatever the app decides (float, vector,
/// geometry, ...); the canvas only compares them (see [`Compat`]) and colors the dot by them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SocketType(pub u16);

impl SocketType {
    /// Connects to every other type.
    pub const ANY: SocketType = SocketType(u16::MAX);
}

/// Which side of a node a socket is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    /// left side: receives one link at most
    In,
    /// right side: any number of links leave it
    Out,
}

/// One socket of one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Port {
    /// the node
    pub node: NodeId,
    /// input or output
    pub dir: Dir,
    /// position among the node's inputs (or outputs), from 0
    pub index: u16,
}

/// A connection from an output to an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Link {
    /// the output port the data leaves from
    pub from: Port,
    /// the input port it arrives at
    pub to: Port,
}

/// A socket's definition.
#[derive(Clone, Debug, PartialEq)]
pub struct Socket {
    /// label
    pub name: String,
    /// type
    pub ty: SocketType,
    /// an input with `Some(v)` and no link shows an editable value bar (a default value)
    pub value: Option<f32>,
    /// the value bar's range
    pub range: (f32, f32),
    /// an input that takes any number of links (Join Geometry style) instead of one
    pub multi: bool,
    /// the value bar holds whole numbers: it steps by 1 and shows no decimals
    pub int: bool,
    /// the empty socket at the end of a group's interface node: linking to it makes a real
    /// socket and a new empty one (see [`Role`])
    pub virt: bool,
}

impl Socket {
    /// A socket with no value bar.
    pub fn new(name: impl Into<String>, ty: SocketType) -> Socket {
        Socket {
            name: name.into(),
            ty,
            value: None,
            range: (0.0, 1.0),
            multi: false,
            int: false,
            virt: false,
        }
    }

    /// The empty socket that ends a group's interface node.
    pub(crate) fn virtual_socket() -> Socket {
        Socket {
            virt: true,
            ..Socket::new("", SocketType::ANY)
        }
    }

    /// Make the value bar whole-number.
    pub fn int(mut self) -> Socket {
        self.int = true;
        self
    }

    /// Let this input take any number of links. Has no effect on outputs, which always do.
    pub fn multi(mut self) -> Socket {
        self.multi = true;
        self
    }

    /// Give an input a default value shown as an editable bar over `range`.
    pub fn value(mut self, v: f32, range: (f32, f32)) -> Socket {
        self.value = Some(v);
        self.range = range;
        self
    }
}

/// The phase of a pointer gesture on a [`Field::Custom`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// the button went down inside the field
    Down,
    /// the pointer moved with the button held (it may be outside the field)
    Drag,
    /// the button was released
    Up,
}

/// Pointer input for a [`CustomWidget`]. Positions are in **graph units** with the origin at the
/// field's top-left corner, so they do not change with the zoom: `(0, 0)` to `size`.
#[derive(Clone, Copy, Debug)]
pub struct FieldPointer {
    /// down, drag or up
    pub phase: Phase,
    /// the pointer, graph units from the field's top-left (negative or beyond `size` while a
    /// drag leaves the field)
    pub pos: (f32, f32),
    /// the field's size, graph units
    pub size: (f32, f32),
    /// the canvas zoom (px per graph unit), e.g. to size a grab radius in px
    pub zoom: f32,
    /// modifier keys
    pub mods: Modifiers,
    /// 1 for a click, 2 for a double click, ...
    pub clicks: u32,
}

/// The behavior of a [`Field::Custom`]: how it looks and how it reacts to the pointer. It holds
/// no state of its own: the state is the field's `data`, which the canvas keeps in the graph so
/// that undo, copy and paste treat it like any other field.
pub trait CustomWidget {
    /// Draw the field. `r` is its box in the same pixels as the draw commands (already scaled by
    /// the zoom, already clipped to the box); `zoom` is px per graph unit, for line widths and
    /// handles. `data` is what [`CustomWidget::pointer`] last returned (or the initial value).
    fn paint(&self, data: &dyn Any, r: Rect, zoom: f32, out: &mut Vec<DrawCmd>);

    /// Pointer input. Return the new data to store (an edit), or `None` for no change. The
    /// canvas keeps the pointer captured from `Down` until `Up`, and makes one undo step for the
    /// whole gesture.
    fn pointer(&self, data: &Rc<dyn Any>, ev: &FieldPointer) -> Option<Rc<dyn Any>> {
        let _ = (data, ev);
        None
    }
}

/// A [`Field::Custom`]: a widget the app draws and handles itself inside a node.
#[derive(Clone)]
pub struct CustomField {
    /// how it looks and reacts
    pub widget: Rc<dyn CustomWidget>,
    /// its value (replaced, never mutated, so undo snapshots stay intact)
    pub data: Rc<dyn Any>,
    /// natural height, graph units
    pub height: f32,
    /// grows when the node is resized taller
    pub flexible: bool,
}

impl std::fmt::Debug for CustomField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CustomField({} high)", self.height)
    }
}

impl CustomField {
    /// The data as a `T`.
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.data.downcast_ref()
    }
}

/// A control inside a node's body, below the socket rows. The canvas draws it and handles the
/// mouse; the app hears about it through [`Event`](crate::Event)s and reads the value back from
/// the graph.
#[derive(Clone, Debug)]
pub enum Field {
    /// A text box: click to edit. `multiline` makes it a text area (Enter adds a line, and it
    /// grows when the node is resized).
    Text {
        /// the text
        value: String,
        /// shown dimmed while empty
        hint: String,
        /// text area instead of a single line
        multiline: bool,
    },
    /// A push button.
    Button {
        /// caption
        label: String,
    },
    /// A drop-down list: click to open.
    Dropdown {
        /// the choices
        options: Vec<String>,
        /// the chosen one (an index into `options`)
        selected: usize,
    },
    /// A color swatch: click to open a picker.
    Color(Color),
    /// A picture, scaled to fit the box (it grows when the node is resized).
    Image(Image),
    /// A number with a range: drag sideways to change it (Shift for fine steps).
    Number {
        /// caption
        label: String,
        /// the value
        value: f32,
        /// lowest value
        min: f32,
        /// highest value
        max: f32,
        /// whole numbers only
        int: bool,
    },
    /// A check box: click to flip.
    Toggle {
        /// caption
        label: String,
        /// on or off
        value: bool,
    },
    /// A widget of the app's own (a curve, a gradient, a knob): see [`CustomWidget`].
    Custom(CustomField),
}

impl PartialEq for Field {
    fn eq(&self, o: &Field) -> bool {
        match (self, o) {
            (
                Field::Text {
                    value: a,
                    hint: h,
                    multiline: m,
                },
                Field::Text {
                    value: b,
                    hint: i,
                    multiline: n,
                },
            ) => a == b && h == i && m == n,
            (Field::Button { label: a }, Field::Button { label: b }) => a == b,
            (
                Field::Dropdown {
                    options: a,
                    selected: s,
                },
                Field::Dropdown {
                    options: b,
                    selected: t,
                },
            ) => a == b && s == t,
            (Field::Color(a), Field::Color(b)) => a == b,
            (Field::Image(a), Field::Image(b)) => a.id == b.id,
            (
                Field::Number {
                    label: l,
                    value: a,
                    min: m,
                    max: x,
                    int: i,
                },
                Field::Number {
                    label: l2,
                    value: b,
                    min: m2,
                    max: x2,
                    int: i2,
                },
            ) => l == l2 && a == b && m == m2 && x == x2 && i == i2,
            (
                Field::Toggle { label: l, value: a },
                Field::Toggle {
                    label: l2,
                    value: b,
                },
            ) => l == l2 && a == b,
            (Field::Custom(a), Field::Custom(b)) => {
                Rc::ptr_eq(&a.data, &b.data) && a.height == b.height && a.flexible == b.flexible
            }
            _ => false,
        }
    }
}

impl Field {
    /// A widget of the app's own, `height` graph units tall, holding `data`. The app reads the
    /// data back with [`CustomField::get`] (or `NodeCtx::custom`).
    pub fn custom<T: 'static>(widget: impl CustomWidget + 'static, data: T, height: f32) -> Field {
        Field::Custom(CustomField {
            widget: Rc::new(widget),
            data: Rc::new(data),
            height: height.max(8.0),
            flexible: false,
        })
    }

    /// Let a [`Field::Custom`] grow when the node is resized taller (other fields: no effect).
    pub fn stretch(mut self) -> Field {
        if let Field::Custom(c) = &mut self {
            c.flexible = true;
        }
        self
    }

    /// A single-line text box.
    pub fn text(value: impl Into<String>) -> Field {
        Field::Text {
            value: value.into(),
            hint: String::new(),
            multiline: false,
        }
    }

    /// A text area.
    pub fn text_area(value: impl Into<String>) -> Field {
        Field::Text {
            value: value.into(),
            hint: String::new(),
            multiline: true,
        }
    }

    /// A button.
    pub fn button(label: impl Into<String>) -> Field {
        Field::Button {
            label: label.into(),
        }
    }

    /// A drop-down list with `selected` chosen.
    pub fn dropdown<S: Into<String>>(
        options: impl IntoIterator<Item = S>,
        selected: usize,
    ) -> Field {
        Field::Dropdown {
            options: options.into_iter().map(Into::into).collect(),
            selected,
        }
    }

    /// A float with a range.
    pub fn number(label: impl Into<String>, value: f32, min: f32, max: f32) -> Field {
        Field::Number {
            label: label.into(),
            value: value.clamp(min, max),
            min,
            max,
            int: false,
        }
    }

    /// A whole number with a range.
    pub fn integer(label: impl Into<String>, value: i64, min: i64, max: i64) -> Field {
        Field::Number {
            label: label.into(),
            value: value.clamp(min, max) as f32,
            min: min as f32,
            max: max as f32,
            int: true,
        }
    }

    /// A check box.
    pub fn toggle(label: impl Into<String>, value: bool) -> Field {
        Field::Toggle {
            label: label.into(),
            value,
        }
    }

    /// Whether it stretches when the node is resized taller.
    pub fn flexible(&self) -> bool {
        matches!(
            self,
            Field::Image(_)
                | Field::Text {
                    multiline: true,
                    ..
                }
        ) || matches!(self, Field::Custom(c) if c.flexible)
    }
}

/// Nodes copied out of a graph with [`Graph::extract`]: their data and the links among them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    nodes: Vec<Node>,
    links: Vec<Link>,
}

impl Clip {
    /// Whether nothing was copied.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Number of nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// The top-left corner of the copied nodes' bounding box, graph units.
    pub fn origin(&self) -> (f32, f32) {
        self.nodes.iter().fold((f32::MAX, f32::MAX), |a, n| {
            (a.0.min(n.pos.0), a.1.min(n.pos.1))
        })
    }
}

/// What a node is to the group machinery. Most nodes are `Normal`: the canvas does not care
/// what they mean. A group holds a graph of its own; the two interface nodes inside it
/// stand for the group's own inputs and outputs.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Role {
    /// an ordinary node
    #[default]
    Normal,
    /// a group: its sockets are the interface of the graph inside
    Group(Box<Graph>),
    /// inside a group: the group's inputs, as outputs of this node
    GroupInput,
    /// inside a group: the group's outputs, as inputs of this node
    GroupOutput,
}

impl Role {
    /// Whether this is one of the two interface nodes of a group.
    pub fn is_interface(&self) -> bool {
        matches!(self, Role::GroupInput | Role::GroupOutput)
    }
}

/// A node: a titled box with inputs on the left and outputs on the right.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// identity, given by the graph
    pub id: NodeId,
    /// what the app does with it (an index into its table of node kinds, say); the canvas
    /// never looks at it
    pub kind: u32,
    /// header text
    pub title: String,
    /// top-left corner, graph units
    pub pos: (f32, f32),
    /// width, graph units
    pub width: f32,
    /// header color (`None`: the style's)
    pub color: Option<Color>,
    /// the inputs, top to bottom
    pub inputs: Vec<Socket>,
    /// the outputs, top to bottom
    pub outputs: Vec<Socket>,
    /// controls under the socket rows
    pub fields: Vec<Field>,
    /// extra height from resizing, graph units; shared by the stretching fields
    pub extra_h: f32,
    /// muted: drawn dimmed; what it means (pass the input through, skip it) is the app's
    pub muted: bool,
    /// folded to its header
    pub collapsed: bool,
    /// a reroute: a bare dot that a wire passes through ([`NodeSpec::reroute`])
    pub reroute: bool,
    /// group or group interface (see [`Role`])
    pub role: Role,
}

/// A node before the graph gives it an id: `NodeSpec::new("Add").input(..).output(..)`.
#[derive(Clone, Debug)]
pub struct NodeSpec(Node);

impl NodeSpec {
    /// A node with a title and nothing else.
    pub fn new(title: impl Into<String>) -> NodeSpec {
        NodeSpec(Node {
            id: NodeId(0),
            kind: 0,
            title: title.into(),
            pos: (0.0, 0.0),
            width: 160.0,
            color: None,
            inputs: Vec::new(),
            outputs: Vec::new(),
            fields: Vec::new(),
            extra_h: 0.0,
            muted: false,
            collapsed: false,
            reroute: false,
            role: Role::Normal,
        })
    }

    /// A reroute for wires of type `ty`: no title, one input and one output, drawn as a dot.
    pub fn reroute(ty: SocketType) -> NodeSpec {
        let mut s = NodeSpec::new("");
        s.0.reroute = true;
        s.0.width = crate::view::REROUTE;
        s.0.inputs.push(Socket::new("", ty));
        s.0.outputs.push(Socket::new("", ty));
        s
    }

    /// Add a control under the socket rows.
    pub fn field(mut self, f: Field) -> Self {
        self.0.fields.push(f);
        self
    }

    /// Start muted.
    pub fn muted(mut self, m: bool) -> Self {
        self.0.muted = m;
        self
    }

    /// Start collapsed.
    pub fn collapsed(mut self, c: bool) -> Self {
        self.0.collapsed = c;
        self
    }

    /// Extra height beyond the minimum, for stretching fields.
    pub fn extra_height(mut self, h: f32) -> Self {
        self.0.extra_h = h.max(0.0);
        self
    }
    /// Set [`Node::role`].
    pub(crate) fn role(mut self, r: Role) -> Self {
        self.0.role = r;
        self
    }
    /// Set [`Node::kind`].
    pub fn kind(mut self, kind: u32) -> Self {
        self.0.kind = kind;
        self
    }
    /// Where it is placed.
    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.0.pos = (x, y);
        self
    }
    /// Its width.
    pub fn width(mut self, w: f32) -> Self {
        self.0.width = w;
        self
    }
    /// Its header color.
    pub fn color(mut self, c: Color) -> Self {
        self.0.color = Some(c);
        self
    }
    /// Add an input socket.
    pub fn input(mut self, s: Socket) -> Self {
        self.0.inputs.push(s);
        self
    }
    /// Add an output socket.
    pub fn output(mut self, s: Socket) -> Self {
        self.0.outputs.push(s);
        self
    }
}

/// Why a link was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// a port does not exist
    Missing,
    /// the link must go from an output to an input
    WrongDirection,
    /// both ends are on the same node
    SameNode,
    /// the socket types do not connect (see [`Compat`])
    Incompatible,
    /// the link would close a loop
    Cycle,
}

/// The graph contains a loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cycle;

/// Whether an output of the first type may feed an input of the second.
pub type Compat = dyn Fn(SocketType, SocketType) -> bool;

/// The default rule: equal types, or either side [`SocketType::ANY`].
pub fn same_or_any(a: SocketType, b: SocketType) -> bool {
    a == b || a == SocketType::ANY || b == SocketType::ANY
}

/// Nodes and links.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    nodes: HashMap<NodeId, Node>,
    /// bottom to top: the paint order, and the reverse of the hit order
    order: Vec<NodeId>,
    links: Vec<Link>,
    next: u32,
}

impl Graph {
    /// An empty graph.
    pub fn new() -> Graph {
        Graph::default()
    }

    /// Add a node; returns its id.
    pub fn add(&mut self, spec: NodeSpec) -> NodeId {
        let id = NodeId(self.next);
        self.next += 1;
        let mut n = spec.0;
        n.id = id;
        self.nodes.insert(id, n);
        self.order.push(id);
        id
    }

    /// The node with this id.
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// The node with this id, to change it (position, title, sockets). Removing a socket that
    /// has links is the caller's job: use [`Graph::unlink`] first.
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(&id)
    }

    /// Number of nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// No nodes.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The nodes from bottom to top (the paint order).
    pub fn nodes(&self) -> impl DoubleEndedIterator<Item = &Node> + '_ {
        self.order.iter().filter_map(|id| self.nodes.get(id))
    }

    /// All links.
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// Remove a node and every link that touches it; returns the links that went with it.
    pub fn remove(&mut self, id: NodeId) -> Vec<Link> {
        if self.nodes.remove(&id).is_none() {
            return Vec::new();
        }
        self.order.retain(|n| *n != id);
        let (gone, kept) = self
            .links
            .drain(..)
            .partition(|l| l.from.node == id || l.to.node == id);
        self.links = kept;
        gone
    }

    /// Bring a node to the top (painted last, hit first).
    pub fn raise(&mut self, id: NodeId) {
        if let Some(i) = self.order.iter().position(|n| *n == id) {
            let n = self.order.remove(i);
            self.order.push(n);
        }
    }

    /// The socket a port names.
    pub fn socket(&self, p: Port) -> Option<&Socket> {
        let n = self.nodes.get(&p.node)?;
        match p.dir {
            Dir::In => n.inputs.get(p.index as usize),
            Dir::Out => n.outputs.get(p.index as usize),
        }
    }

    /// The link arriving at input `to`, if any.
    pub fn link_into(&self, to: Port) -> Option<Link> {
        self.links.iter().copied().find(|l| l.to == to)
    }

    /// Every link arriving at input `to` (more than one only on a [`Socket::multi`] input).
    pub fn links_into(&self, to: Port) -> impl Iterator<Item = Link> + '_ {
        self.links.iter().copied().filter(move |l| l.to == to)
    }

    /// Whether anything is linked to this port.
    pub fn is_linked(&self, p: Port) -> bool {
        self.links.iter().any(|l| l.from == p || l.to == p)
    }

    /// Whether `from` can reach `target` by following links forward.
    fn reaches(&self, from: NodeId, target: NodeId) -> bool {
        let mut seen = vec![from];
        let mut stack = vec![from];
        while let Some(n) = stack.pop() {
            if n == target {
                return true;
            }
            for l in self.links.iter().filter(|l| l.from.node == n) {
                if !seen.contains(&l.to.node) {
                    seen.push(l.to.node);
                    stack.push(l.to.node);
                }
            }
        }
        false
    }

    /// Check a link without adding it. `a` and `b` may come in either order (the drag starts
    /// from whichever socket was grabbed): the output side feeds the input side.
    pub fn check(&self, a: Port, b: Port, compat: &Compat) -> Result<Link, LinkError> {
        let (from, to) = match (a.dir, b.dir) {
            (Dir::Out, Dir::In) => (a, b),
            (Dir::In, Dir::Out) => (b, a),
            _ => return Err(LinkError::WrongDirection),
        };
        let (Some(fs), Some(ts)) = (self.socket(from), self.socket(to)) else {
            return Err(LinkError::Missing);
        };
        if from.node == to.node {
            return Err(LinkError::SameNode);
        }
        if !compat(fs.ty, ts.ty) {
            return Err(LinkError::Incompatible);
        }
        if self.reaches(to.node, from.node) {
            return Err(LinkError::Cycle);
        }
        Ok(Link { from, to })
    }

    /// Add a link (see [`Graph::check`]). An input takes one link: an existing one into the
    /// same input is replaced and returned.
    pub fn link(
        &mut self,
        a: Port,
        b: Port,
        compat: &Compat,
    ) -> Result<(Link, Option<Link>), LinkError> {
        let link = self.check(a, b, compat)?;
        if self.links.contains(&link) {
            return Ok((link, None));
        }
        // a multi-input keeps what it has; any other input takes one link
        let multi = self.socket(link.to).is_some_and(|s| s.multi);
        let replaced = if multi { None } else { self.link_into(link.to) };
        if let Some(r) = replaced {
            if r == link {
                return Ok((link, None));
            }
            self.links.retain(|l| *l != r);
        }
        self.links.push(link);
        Ok((link, replaced))
    }

    /// Put a reroute on `link` at `at` (the dot's top-left, graph units): the link becomes
    /// `from -> reroute -> to`. The reroute takes the type of the link's source.
    pub fn insert_reroute(&mut self, link: Link, at: (f32, f32)) -> Option<NodeId> {
        let ty = self.socket(link.from)?.ty;
        if !self.unlink(link) {
            return None;
        }
        let id = self.add(NodeSpec::reroute(ty).at(at.0, at.1));
        self.links.push(Link {
            from: link.from,
            to: Port {
                node: id,
                dir: Dir::In,
                index: 0,
            },
        });
        self.links.push(Link {
            from: Port {
                node: id,
                dir: Dir::Out,
                index: 0,
            },
            to: link.to,
        });
        Some(id)
    }

    /// Copy nodes and the links among them (links to nodes outside `ids` are left out).
    pub fn extract(&self, ids: &[NodeId]) -> Clip {
        // keep paint order so a paste stacks the same way
        let nodes: Vec<Node> = self
            .order
            .iter()
            .filter(|i| ids.contains(i))
            .filter_map(|i| self.nodes.get(i).cloned())
            .collect();
        let has = |p: &Port| nodes.iter().any(|n| n.id == p.node);
        let links = self
            .links
            .iter()
            .filter(|l| has(&l.from) && has(&l.to))
            .copied()
            .collect();
        Clip { nodes, links }
    }

    /// Add a copy of `clip`, every node moved by `offset`, with new ids and the links among
    /// them. Returns the new ids in the clip's order.
    pub fn insert(&mut self, clip: &Clip, offset: (f32, f32)) -> Vec<NodeId> {
        let mut map: Vec<(NodeId, NodeId)> = Vec::new();
        for n in &clip.nodes {
            let mut n = n.clone();
            n.pos = (n.pos.0 + offset.0, n.pos.1 + offset.1);
            let old = n.id;
            map.push((old, self.add(NodeSpec(n))));
        }
        let new = |id: NodeId| map.iter().find(|(o, _)| *o == id).map(|(_, n)| *n);
        for l in &clip.links {
            if let (Some(a), Some(b)) = (new(l.from.node), new(l.to.node)) {
                self.links.push(Link {
                    from: Port { node: a, ..l.from },
                    to: Port { node: b, ..l.to },
                });
            }
        }
        map.into_iter().map(|(_, n)| n).collect()
    }

    /// Remove a link; whether it existed.
    pub fn unlink(&mut self, link: Link) -> bool {
        let n = self.links.len();
        self.links.retain(|l| *l != link);
        self.links.len() != n
    }

    /// The nodes in an order where every node comes after the nodes that feed it: the order to
    /// evaluate them in.
    pub fn topo_order(&self) -> Result<Vec<NodeId>, Cycle> {
        let mut indeg: HashMap<NodeId, usize> = self.nodes.keys().map(|k| (*k, 0)).collect();
        for l in &self.links {
            *indeg.entry(l.to.node).or_insert(0) += 1;
        }
        // visit in paint order so the result is stable
        let mut ready: Vec<NodeId> = self
            .order
            .iter()
            .copied()
            .filter(|n| indeg[n] == 0)
            .collect();
        ready.reverse();
        let mut out = Vec::with_capacity(self.nodes.len());
        while let Some(n) = ready.pop() {
            out.push(n);
            for l in self.links.iter().filter(|l| l.from.node == n) {
                let d = indeg.get_mut(&l.to.node).expect("linked node exists");
                *d -= 1;
                if *d == 0 {
                    ready.push(l.to.node);
                }
            }
        }
        if out.len() == self.nodes.len() {
            Ok(out)
        } else {
            Err(Cycle)
        }
    }

    // ---- groups --------------------------------------------------------------------------

    /// Add an empty group: a node whose graph holds a Group Input and a Group Output, each with
    /// only its empty socket. Its own sockets appear as links are made inside (see
    /// [`Graph::sync_group`]).
    pub fn add_group(&mut self, title: impl Into<String>, at: (f32, f32)) -> NodeId {
        let mut inner = Graph::new();
        inner.add(
            NodeSpec::new("Group Input")
                .at(-260.0, 0.0)
                .width(130.0)
                .color(rgb(0x2f5d50))
                .role(Role::GroupInput)
                .output(Socket::virtual_socket()),
        );
        inner.add(
            NodeSpec::new("Group Output")
                .at(260.0, 0.0)
                .width(130.0)
                .color(rgb(0x2f5d50))
                .role(Role::GroupOutput)
                .input(Socket::virtual_socket()),
        );
        self.add(
            NodeSpec::new(title)
                .at(at.0, at.1)
                .color(rgb(0x2f5d50))
                .role(Role::Group(Box::new(inner))),
        )
    }

    /// The Group Input and Group Output nodes of this graph, if it is the inside of a group.
    pub fn group_io(&self) -> Option<(NodeId, NodeId)> {
        let find = |want: Role| {
            self.order
                .iter()
                .copied()
                .find(|i| self.nodes.get(i).is_some_and(|n| n.role == want))
        };
        Some((find(Role::GroupInput)?, find(Role::GroupOutput)?))
    }

    /// Turn the empty socket at the end of interface node `io` into a real one called `name`
    /// (made unique among its sockets) and add a new empty one after it. Returns the new
    /// socket's index.
    pub fn add_interface_socket(&mut self, io: NodeId, name: &str, ty: SocketType) -> Option<u16> {
        let n = self.nodes.get_mut(&io)?;
        let socks = match n.role {
            Role::GroupInput => &mut n.outputs,
            Role::GroupOutput => &mut n.inputs,
            _ => return None,
        };
        if !socks.last()?.virt {
            return None;
        }
        let base = if name.is_empty() { "Value" } else { name };
        let mut unique = base.to_string();
        let mut k = 0;
        while socks.iter().any(|s| s.name == unique) {
            k += 1;
            unique = format!("{base}.{k:03}");
        }
        let at = socks.len() - 1;
        socks[at] = Socket::new(unique, ty);
        socks.push(Socket::virtual_socket());
        Some(at as u16)
    }

    /// Rebuild group `id`'s own sockets from the interface inside it. Sockets are only ever
    /// added (and renamed), so links to the group keep their places.
    pub fn sync_group(&mut self, id: NodeId) {
        let Some(n) = self.nodes.get(&id) else { return };
        let Role::Group(inner) = &n.role else { return };
        let Some((i, o)) = inner.group_io() else {
            return;
        };
        let real = |s: &&Socket| !s.virt;
        let ins: Vec<(String, SocketType)> = inner.nodes[&i]
            .outputs
            .iter()
            .filter(real)
            .map(|s| (s.name.clone(), s.ty))
            .collect();
        let outs: Vec<(String, SocketType)> = inner.nodes[&o]
            .inputs
            .iter()
            .filter(real)
            .map(|s| (s.name.clone(), s.ty))
            .collect();
        let n = self.nodes.get_mut(&id).expect("checked above");
        let fit = |socks: &mut Vec<Socket>, want: &[(String, SocketType)]| {
            for (k, (name, ty)) in want.iter().enumerate() {
                match socks.get_mut(k) {
                    Some(s) => s.name = name.clone(),
                    None => socks.push(Socket::new(name.clone(), *ty)),
                }
            }
            socks.len().min(want.len())
        };
        let (ni, no) = (fit(&mut n.inputs, &ins), fit(&mut n.outputs, &outs));
        n.inputs.truncate(ni);
        n.outputs.truncate(no);
        // links to sockets that no longer exist go
        self.links.retain(|l| {
            let ok = |p: &Port| {
                if p.node != id {
                    return true;
                }
                match p.dir {
                    Dir::In => (p.index as usize) < ni,
                    Dir::Out => (p.index as usize) < no,
                }
            };
            ok(&l.from) && ok(&l.to)
        });
    }

    /// Wrap `ids` into a new group node. Every link that crosses the selection's border
    /// becomes a socket of the group: one input per distinct source outside, one output per
    /// distinct source inside; links among the nodes stay inside. Returns the group's id.
    /// Group interface nodes cannot be grouped.
    pub fn group(&mut self, ids: &[NodeId]) -> Option<NodeId> {
        let sel: Vec<NodeId> = self
            .order
            .iter()
            .copied()
            .filter(|i| ids.contains(i))
            .filter(|i| self.nodes.get(i).is_some_and(|n| !n.role.is_interface()))
            .collect();
        if sel.is_empty() {
            return None;
        }
        let inside = |p: &Port| sel.contains(&p.node);
        let mut in_srcs: Vec<Port> = Vec::new();
        let mut out_srcs: Vec<Port> = Vec::new();
        for l in &self.links {
            match (inside(&l.from), inside(&l.to)) {
                (false, true) if !in_srcs.contains(&l.from) => in_srcs.push(l.from),
                (true, false) if !out_srcs.contains(&l.from) => out_srcs.push(l.from),
                _ => {}
            }
        }
        let crossing_in: Vec<Link> = self
            .links
            .iter()
            .copied()
            .filter(|l| !inside(&l.from) && inside(&l.to))
            .collect();
        let crossing_out: Vec<Link> = self
            .links
            .iter()
            .copied()
            .filter(|l| inside(&l.from) && !inside(&l.to))
            .collect();
        let clip = self.extract(&sel);
        let (x0, y0) = clip.origin();
        let right = clip
            .nodes
            .iter()
            .map(|n| n.pos.0 + n.width)
            .fold(x0, f32::max);
        let gid = self.add_group("Group", (x0, y0));
        let Some(Node {
            role: Role::Group(inner),
            ..
        }) = self.nodes.get_mut(&gid)
        else {
            return None;
        };
        let mut inner_g = std::mem::take(&mut **inner);
        let new_ids = inner_g.insert(&clip, (0.0, 0.0));
        let map = |old: NodeId| {
            clip.nodes
                .iter()
                .position(|n| n.id == old)
                .map(|k| new_ids[k])
        };
        let (gi, go) = inner_g.group_io().expect("add_group made them");
        if let Some(n) = inner_g.nodes.get_mut(&gi) {
            n.pos = (x0 - 220.0, y0);
        }
        if let Some(n) = inner_g.nodes.get_mut(&go) {
            n.pos = (right + 80.0, y0);
        }
        for (k, src) in in_srcs.iter().enumerate() {
            let (name, ty) = self
                .socket(*src)
                .map(|s| (s.name.clone(), s.ty))
                .unwrap_or_else(|| (String::new(), SocketType::ANY));
            inner_g.add_interface_socket(gi, &name, ty);
            for l in crossing_in.iter().filter(|l| l.from == *src) {
                if let Some(t) = map(l.to.node) {
                    inner_g.links.push(Link {
                        from: Port {
                            node: gi,
                            dir: Dir::Out,
                            index: k as u16,
                        },
                        to: Port { node: t, ..l.to },
                    });
                }
            }
        }
        // the inside sockets' names and types: read from the copies, not the originals
        for (j, src) in out_srcs.iter().enumerate() {
            let Some(f) = map(src.node) else { continue };
            let (name, ty) = inner_g
                .socket(Port { node: f, ..*src })
                .map(|s| (s.name.clone(), s.ty))
                .unwrap_or_else(|| (String::new(), SocketType::ANY));
            inner_g.add_interface_socket(go, &name, ty);
            inner_g.links.push(Link {
                from: Port { node: f, ..*src },
                to: Port {
                    node: go,
                    dir: Dir::In,
                    index: j as u16,
                },
            });
        }
        if let Some(Node {
            role: Role::Group(slot),
            ..
        }) = self.nodes.get_mut(&gid)
        {
            **slot = inner_g;
        }
        self.sync_group(gid);
        for id in &sel {
            self.remove(*id);
        }
        for (k, src) in in_srcs.iter().enumerate() {
            self.links.push(Link {
                from: *src,
                to: Port {
                    node: gid,
                    dir: Dir::In,
                    index: k as u16,
                },
            });
        }
        for l in crossing_out {
            let j = out_srcs.iter().position(|s| *s == l.from)?;
            self.links.push(Link {
                from: Port {
                    node: gid,
                    dir: Dir::Out,
                    index: j as u16,
                },
                to: l.to,
            });
        }
        Some(gid)
    }

    /// Dissolve group `id`: its inner nodes come out into this graph, and the links that
    /// went through the group's sockets are joined up again. Returns the new nodes.
    pub fn ungroup(&mut self, id: NodeId) -> Option<Vec<NodeId>> {
        let Role::Group(inner) = &self.nodes.get(&id)?.role else {
            return None;
        };
        let inner = (**inner).clone();
        let (gi, go) = inner.group_io()?;
        let normal: Vec<NodeId> = inner
            .order
            .iter()
            .copied()
            .filter(|i| *i != gi && *i != go)
            .collect();
        let clip = inner.extract(&normal);
        let at = self.nodes.get(&id)?.pos;
        let o = clip.origin();
        let new_ids = self.insert(&clip, (at.0 - o.0, at.1 - o.1));
        let map = |old: NodeId| {
            clip.nodes
                .iter()
                .position(|n| n.id == old)
                .map(|k| new_ids[k])
        };
        let into: Vec<Link> = self
            .links
            .iter()
            .copied()
            .filter(|l| l.to.node == id)
            .collect();
        let from: Vec<Link> = self
            .links
            .iter()
            .copied()
            .filter(|l| l.from.node == id)
            .collect();
        let mut add = Vec::new();
        for l in &into {
            for il in inner.links.iter().filter(|il| {
                il.from
                    == Port {
                        node: gi,
                        dir: Dir::Out,
                        index: l.to.index,
                    }
            }) {
                if let Some(t) = map(il.to.node) {
                    add.push(Link {
                        from: l.from,
                        to: Port { node: t, ..il.to },
                    });
                }
            }
        }
        for l in &from {
            for il in inner.links.iter().filter(|il| {
                il.to
                    == Port {
                        node: go,
                        dir: Dir::In,
                        index: l.from.index,
                    }
            }) {
                if il.from.node == gi {
                    // an input wired straight to an output: the outside joins up
                    for m in into.iter().filter(|m| m.to.index == il.from.index) {
                        add.push(Link {
                            from: m.from,
                            to: l.to,
                        });
                    }
                } else if let Some(f) = map(il.from.node) {
                    add.push(Link {
                        from: Port { node: f, ..il.from },
                        to: l.to,
                    });
                }
            }
        }
        self.remove(id);
        self.links.extend(add);
        Some(new_ids)
    }

    /// The bounding box (x0, y0, x1, y1) of the nodes' positions and widths, using `height_of`
    /// for each node's height.
    pub fn bounds(&self, height_of: impl Fn(&Node) -> f32) -> Option<(f32, f32, f32, f32)> {
        self.nodes
            .values()
            .map(|n| (n.pos.0, n.pos.1, n.pos.0 + n.width, n.pos.1 + height_of(n)))
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: SocketType = SocketType(1);
    const V: SocketType = SocketType(2);

    fn math() -> NodeSpec {
        NodeSpec::new("Math")
            .input(Socket::new("a", F).value(0.5, (0.0, 1.0)))
            .input(Socket::new("b", F))
            .output(Socket::new("out", F))
    }
    fn out(n: NodeId, i: u16) -> Port {
        Port {
            node: n,
            dir: Dir::Out,
            index: i,
        }
    }
    fn inp(n: NodeId, i: u16) -> Port {
        Port {
            node: n,
            dir: Dir::In,
            index: i,
        }
    }

    #[test]
    fn a_link_goes_from_an_output_to_an_input_in_either_drag_order() {
        let mut g = Graph::new();
        let (a, b) = (g.add(math()), g.add(math()));
        assert!(g.link(out(a, 0), inp(b, 0), &same_or_any).is_ok());
        // dragged from the input end
        assert!(g.link(inp(b, 1), out(a, 0), &same_or_any).is_ok());
        assert_eq!(g.links().len(), 2);
        assert_eq!(
            g.link(out(a, 0), out(b, 0), &same_or_any),
            Err(LinkError::WrongDirection)
        );
        assert_eq!(
            g.link(inp(a, 0), inp(b, 0), &same_or_any),
            Err(LinkError::WrongDirection)
        );
    }

    #[test]
    fn an_input_takes_one_link_and_a_new_one_replaces_it() {
        let mut g = Graph::new();
        let (a, b, c) = (g.add(math()), g.add(math()), g.add(math()));
        let (first, none) = g.link(out(a, 0), inp(c, 0), &same_or_any).unwrap();
        assert_eq!(none, None);
        let (_, replaced) = g.link(out(b, 0), inp(c, 0), &same_or_any).unwrap();
        assert_eq!(replaced, Some(first));
        assert_eq!(g.links().len(), 1);
        assert_eq!(g.link_into(inp(c, 0)).unwrap().from.node, b);
        // linking the same pair again changes nothing
        let (_, again) = g.link(out(b, 0), inp(c, 0), &same_or_any).unwrap();
        assert_eq!(again, None);
        assert_eq!(g.links().len(), 1);
    }

    #[test]
    fn an_output_feeds_many_inputs() {
        let mut g = Graph::new();
        let (a, b, c) = (g.add(math()), g.add(math()), g.add(math()));
        g.link(out(a, 0), inp(b, 0), &same_or_any).unwrap();
        g.link(out(a, 0), inp(c, 0), &same_or_any).unwrap();
        assert_eq!(g.links().len(), 2);
    }

    #[test]
    fn types_must_be_compatible() {
        let mut g = Graph::new();
        let a = g.add(NodeSpec::new("v").output(Socket::new("v", V)));
        let b = g.add(math());
        assert_eq!(
            g.link(out(a, 0), inp(b, 0), &same_or_any),
            Err(LinkError::Incompatible)
        );
        // a custom rule: vectors may feed floats
        let loose =
            |from: SocketType, to: SocketType| same_or_any(from, to) || (from == V && to == F);
        assert!(g.link(out(a, 0), inp(b, 0), &loose).is_ok());
        let any = g.add(NodeSpec::new("any").input(Socket::new("x", SocketType::ANY)));
        assert!(g.link(out(b, 0), inp(any, 0), &same_or_any).is_ok());
    }

    #[test]
    fn loops_and_self_links_are_refused() {
        let mut g = Graph::new();
        let (a, b, c) = (g.add(math()), g.add(math()), g.add(math()));
        assert_eq!(
            g.link(out(a, 0), inp(a, 0), &same_or_any),
            Err(LinkError::SameNode)
        );
        g.link(out(a, 0), inp(b, 0), &same_or_any).unwrap();
        g.link(out(b, 0), inp(c, 0), &same_or_any).unwrap();
        assert_eq!(
            g.link(out(c, 0), inp(a, 0), &same_or_any),
            Err(LinkError::Cycle)
        );
        assert_eq!(g.links().len(), 2);
    }

    #[test]
    fn removing_a_node_removes_its_links() {
        let mut g = Graph::new();
        let (a, b, c) = (g.add(math()), g.add(math()), g.add(math()));
        g.link(out(a, 0), inp(b, 0), &same_or_any).unwrap();
        g.link(out(b, 0), inp(c, 0), &same_or_any).unwrap();
        let gone = g.remove(b);
        assert_eq!(gone.len(), 2);
        assert!(g.links().is_empty());
        assert!(g.node(b).is_none());
        assert_eq!(g.len(), 2);
        // ids are not reused
        assert_ne!(g.add(math()), b);
    }

    #[test]
    fn topo_order_puts_producers_first() {
        let mut g = Graph::new();
        let (a, b, c) = (g.add(math()), g.add(math()), g.add(math()));
        g.link(out(c, 0), inp(b, 0), &same_or_any).unwrap();
        g.link(out(b, 0), inp(a, 0), &same_or_any).unwrap();
        assert_eq!(g.topo_order().unwrap(), vec![c, b, a]);
    }

    #[test]
    fn raise_moves_a_node_to_the_top() {
        let mut g = Graph::new();
        let (a, b) = (g.add(math()), g.add(math()));
        g.raise(a);
        let ids: Vec<_> = g.nodes().map(|n| n.id).collect();
        assert_eq!(ids, vec![b, a]);
    }

    #[test]
    fn extract_and_insert_copy_nodes_and_inner_links_only() {
        let mut g = Graph::new();
        let a = g.add(math().at(10.0, 20.0));
        let b = g.add(math().at(200.0, 20.0));
        let c = g.add(math().at(400.0, 20.0));
        let p = |n, d, i| Port {
            node: n,
            dir: d,
            index: i,
        };
        g.link(p(a, Dir::Out, 0), p(b, Dir::In, 0), &same_or_any)
            .unwrap();
        g.link(p(b, Dir::Out, 0), p(c, Dir::In, 0), &same_or_any)
            .unwrap();
        let clip = g.extract(&[a, b]);
        assert_eq!(clip.len(), 2);
        assert_eq!(clip.origin(), (10.0, 20.0));
        let new = g.insert(&clip, (5.0, 100.0));
        assert_eq!(new.len(), 2);
        assert_eq!(g.len(), 5);
        // one link inside the copy, none reaching back to the originals
        assert_eq!(g.links().len(), 3);
        let l = g.links().last().unwrap();
        assert_eq!((l.from.node, l.to.node), (new[0], new[1]));
        assert_eq!(g.node(new[0]).unwrap().pos, (15.0, 120.0));
    }

    fn chain() -> (Graph, NodeId, NodeId, NodeId) {
        let mut g = Graph::new();
        let a = g.add(NodeSpec::new("A").output(Socket::new("out", F)));
        let b = g.add(
            NodeSpec::new("B")
                .at(200.0, 0.0)
                .input(Socket::new("in", F))
                .output(Socket::new("res", F)),
        );
        let c = g.add(
            NodeSpec::new("C")
                .at(400.0, 0.0)
                .input(Socket::new("in", F)),
        );
        g.link(out(a, 0), inp(b, 0), &same_or_any).unwrap();
        g.link(out(b, 0), inp(c, 0), &same_or_any).unwrap();
        (g, a, b, c)
    }

    #[test]
    fn grouping_turns_crossing_links_into_sockets_and_keeps_the_wiring() {
        let (mut g, a, b, c) = chain();
        let gid = g.group(&[b]).unwrap();
        assert!(g.node(b).is_none(), "B moved inside");
        let n = g.node(gid).unwrap();
        assert_eq!(n.inputs.len(), 1);
        assert_eq!(n.outputs.len(), 1);
        // named after what crossed: the outside source's socket, the inside source's socket
        assert_eq!(n.inputs[0].name, "out");
        assert_eq!(n.outputs[0].name, "res");
        assert!(g.links().contains(&Link {
            from: out(a, 0),
            to: inp(gid, 0)
        }));
        assert!(g.links().contains(&Link {
            from: out(gid, 0),
            to: inp(c, 0)
        }));
        let Role::Group(inner) = &n.role else {
            panic!()
        };
        let (gi, go) = inner.group_io().unwrap();
        // the interface nodes end with an empty socket for the next link
        assert!(inner.node(gi).unwrap().outputs.last().unwrap().virt);
        assert!(inner.node(go).unwrap().inputs.last().unwrap().virt);
        assert_eq!(inner.node(gi).unwrap().outputs.len(), 2);
        assert_eq!(inner.links().len(), 2);
    }

    #[test]
    fn ungrouping_joins_the_outside_back_up() {
        let (mut g, a, b, c) = chain();
        let gid = g.group(&[b]).unwrap();
        let ids = g.ungroup(gid).unwrap();
        assert_eq!(ids.len(), 1);
        assert!(g.node(gid).is_none());
        let b2 = ids[0];
        assert_eq!(g.node(b2).unwrap().title, "B");
        assert!(g.links().contains(&Link {
            from: out(a, 0),
            to: inp(b2, 0)
        }));
        assert!(g.links().contains(&Link {
            from: out(b2, 0),
            to: inp(c, 0)
        }));
        assert_eq!(g.links().len(), 2);
    }

    #[test]
    fn one_outside_source_feeding_two_inside_nodes_is_one_group_input() {
        let mut g = Graph::new();
        let a = g.add(NodeSpec::new("A").output(Socket::new("out", F)));
        let x = g.add(NodeSpec::new("X").input(Socket::new("in", F)));
        let y = g.add(NodeSpec::new("Y").input(Socket::new("in", F)));
        g.link(out(a, 0), inp(x, 0), &same_or_any).unwrap();
        g.link(out(a, 0), inp(y, 0), &same_or_any).unwrap();
        let gid = g.group(&[x, y]).unwrap();
        assert_eq!(g.node(gid).unwrap().inputs.len(), 1);
        assert_eq!(g.links().len(), 1);
        let Role::Group(inner) = &g.node(gid).unwrap().role else {
            panic!()
        };
        assert_eq!(inner.links().len(), 2);
    }

    #[test]
    fn a_new_interface_socket_is_named_uniquely_and_the_group_follows() {
        let mut g = Graph::new();
        let gid = g.add_group("G", (0.0, 0.0));
        let Role::Group(inner) = &mut g.node_mut(gid).unwrap().role else {
            panic!()
        };
        let (gi, _) = inner.group_io().unwrap();
        assert_eq!(inner.add_interface_socket(gi, "x", F), Some(0));
        assert_eq!(inner.add_interface_socket(gi, "x", F), Some(1));
        assert_eq!(inner.node(gi).unwrap().outputs[1].name, "x.001");
        g.sync_group(gid);
        let n = g.node(gid).unwrap();
        assert_eq!(n.inputs.len(), 2);
        assert_eq!(n.inputs[1].name, "x.001");
        assert!(n.outputs.is_empty());
    }

    #[test]
    fn interface_nodes_are_never_grouped() {
        let mut g = Graph::new();
        let gid = g.add_group("G", (0.0, 0.0));
        let Role::Group(inner) = &mut g.node_mut(gid).unwrap().role else {
            panic!()
        };
        let (gi, go) = inner.group_io().unwrap();
        assert!(inner.group(&[gi, go]).is_none());
    }
}
