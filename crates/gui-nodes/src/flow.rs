//! A dataflow layer over the editor: typed values, a registry of node definitions, an
//! evaluator, and a set of standard nodes. All optional: the editor itself knows nothing of
//! it, and an app with its own idea of what nodes mean can ignore this module.
//!
//! ```ignore
//! let reg = Registry::with_std().add(
//!     NodeDef::new("Load Image").category("Input")
//!         .output("Image", DataType::Image)
//!         .field(Field::text("path"))
//!         .eval(|cx| { cx.set(0, Value::Image(load(cx.text_field(0))?)); Ok(()) }),
//! );
//! let editor = NodeEditor::new(Graph::new()).catalog(reg.catalog());
//! editor.with(|c| c.set_compat(flow::compat));
//! // after events that change the graph:
//! eval.apply(&event);           // marks what to recompute
//! eval.run(graph, &reg);        // recomputes it
//! ```
//!
//! Image sources (a file, the clipboard, a URL) and image processing are not here: they need
//! decoders, the OS or the network, so the app registers them as nodes of its own.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gui_core::{Color, Image, rgb};

use crate::canvas::Event;
use crate::catalog::Catalog;
use crate::graph::{Field, Graph, Node, NodeId, NodeSpec, Port, Role, Socket, SocketType};

/// What flows through a socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DataType {
    /// 32-bit float
    Float,
    /// whole number
    Int,
    /// true / false
    Bool,
    /// text
    Text,
    /// RGBA color
    Color,
    /// RGBA8 picture
    Image,
    /// accepts anything (a pass-through)
    Any,
    /// the app's own type, numbered by the app
    Custom(u16),
}

impl DataType {
    /// The editor's socket type for this data type.
    pub fn socket(self) -> SocketType {
        match self {
            DataType::Float => SocketType(1),
            DataType::Int => SocketType(2),
            DataType::Bool => SocketType(3),
            DataType::Text => SocketType(4),
            DataType::Color => SocketType(5),
            DataType::Image => SocketType(6),
            DataType::Any => SocketType::ANY,
            DataType::Custom(n) => SocketType(100 + n),
        }
    }

    /// The data type of an editor socket type.
    pub fn from_socket(s: SocketType) -> DataType {
        match s.0 {
            1 => DataType::Float,
            2 => DataType::Int,
            3 => DataType::Bool,
            4 => DataType::Text,
            5 => DataType::Color,
            6 => DataType::Image,
            n if n >= 100 && n != u16::MAX => DataType::Custom(n - 100),
            _ => DataType::Any,
        }
    }

    /// Whether a value of type `self` may feed an input of type `to`: the same type, `Any`
    /// either side, and the numeric widenings Bool to Int to Float.
    pub fn feeds(self, to: DataType) -> bool {
        use DataType::*;
        self == to
            || self == Any
            || to == Any
            || matches!((self, to), (Bool, Int) | (Bool, Float) | (Int, Float))
    }
}

/// The compatibility rule for [`crate::Canvas::set_compat`]: [`DataType::feeds`].
pub fn compat(from: SocketType, to: SocketType) -> bool {
    DataType::from_socket(from).feeds(DataType::from_socket(to))
}

/// A value on a wire.
#[derive(Clone)]
pub enum Value {
    /// nothing (an unlinked input without a default, or a failed node)
    None,
    /// float
    Float(f32),
    /// integer
    Int(i64),
    /// boolean
    Bool(bool),
    /// text
    Text(Rc<str>),
    /// color
    Color(Color),
    /// picture
    Image(Image),
    /// the app's own value
    Custom(Rc<dyn Any>),
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::None => write!(f, "None"),
            Value::Float(v) => write!(f, "Float({v})"),
            Value::Int(v) => write!(f, "Int({v})"),
            Value::Bool(v) => write!(f, "Bool({v})"),
            Value::Text(v) => write!(f, "Text({v:?})"),
            Value::Color(v) => write!(f, "Color({v:?})"),
            Value::Image(v) => write!(f, "{v:?}"),
            Value::Custom(_) => write!(f, "Custom(..)"),
        }
    }
}

impl Value {
    /// As a float (ints and bools widen).
    pub fn float(&self) -> Option<f32> {
        match self {
            Value::Float(v) => Some(*v),
            Value::Int(v) => Some(*v as f32),
            Value::Bool(v) => Some(*v as u8 as f32),
            _ => None,
        }
    }

    /// As an int (bools widen; floats are not narrowed).
    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(v) => Some(*v),
            Value::Bool(v) => Some(*v as i64),
            _ => None,
        }
    }

    /// As a bool.
    pub fn bool(&self) -> Option<bool> {
        match self {
            Value::Bool(v) => Some(*v),
            _ => None,
        }
    }

    /// As text.
    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(v) => Some(v),
            _ => None,
        }
    }

    /// As a color.
    pub fn color(&self) -> Option<Color> {
        match self {
            Value::Color(v) => Some(*v),
            _ => None,
        }
    }

    /// As an image.
    pub fn image(&self) -> Option<&Image> {
        match self {
            Value::Image(v) => Some(v),
            _ => None,
        }
    }

    /// Whether two values are the same one: equal numbers, text and colors, pictures with the
    /// same cache id, custom values that are the same allocation.
    pub fn same(&self, o: &Value) -> bool {
        match (self, o) {
            (Value::None, Value::None) => true,
            (Value::Float(a), Value::Float(b)) => a.to_bits() == b.to_bits(),
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Text(a), Value::Text(b)) => a == b,
            (Value::Color(a), Value::Color(b)) => a == b,
            (Value::Image(a), Value::Image(b)) => a.id == b.id,
            (Value::Custom(a), Value::Custom(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// Convert for an input of type `to` (the widenings [`DataType::feeds`] allows).
    pub fn convert(self, to: DataType) -> Value {
        match (to, &self) {
            (DataType::Float, Value::Int(_) | Value::Bool(_)) => {
                Value::Float(self.float().unwrap_or(0.0))
            }
            (DataType::Int, Value::Bool(b)) => Value::Int(*b as i64),
            _ => self,
        }
    }
}

/// A picture from raw RGBA8 pixels. Its cache id comes from the pixels, so equal pictures
/// share one GPU copy and a changed one is never shown stale.
pub fn make_image(width: u32, height: u32, rgba: Vec<u8>) -> Image {
    let mut h: u64 = 0xcbf29ce484222325 ^ ((width as u64) << 32 | height as u64);
    for b in &rgba {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    Image {
        id: h | 1 << 63,
        width,
        height,
        rgba: std::sync::Arc::new(rgba),
    }
}

/// A copy of `img` that fits in `max` x `max` pixels, for showing in a node: averaged down
/// (alpha-weighted, so transparent edges do not darken), with a cache id derived from the
/// source's. A picture that already fits is returned as it is. The full picture stays what
/// flows between nodes; this is only what the node shows.
pub fn thumbnail(img: &Image, max: u32) -> Image {
    let (w, h) = (img.width, img.height);
    let max = max.max(1);
    if w <= max && h <= max || w == 0 || h == 0 {
        return img.clone();
    }
    let k = max as f32 / w.max(h) as f32;
    let tw = ((w as f32 * k).round() as u32).clamp(1, max);
    let th = ((h as f32 * k).round() as u32).clamp(1, max);
    let mut px = Vec::with_capacity((tw * th * 4) as usize);
    for ty in 0..th {
        let (y0, y1) = (ty * h / th, ((ty + 1) * h / th).max(ty * h / th + 1).min(h));
        for tx in 0..tw {
            let (x0, x1) = (tx * w / tw, ((tx + 1) * w / tw).max(tx * w / tw + 1).min(w));
            let (mut r, mut g, mut b, mut a, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
            for y in y0..y1 {
                let row = (y * w) as usize * 4;
                for x in x0..x1 {
                    let i = row + x as usize * 4;
                    let al = img.rgba[i + 3] as u64;
                    r += img.rgba[i] as u64 * al;
                    g += img.rgba[i + 1] as u64 * al;
                    b += img.rgba[i + 2] as u64 * al;
                    a += al;
                    n += 1;
                }
            }
            if a == 0 {
                px.extend([0, 0, 0, 0]);
            } else {
                px.extend([
                    (r / a) as u8,
                    (g / a) as u8,
                    (b / a) as u8,
                    (a / n.max(1)) as u8,
                ]);
            }
        }
    }
    Image {
        id: (img.id ^ (max as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)).rotate_left(7) | 1 << 63,
        width: tw,
        height: th,
        rgba: std::sync::Arc::new(px),
    }
}

/// One socket of a [`NodeDef`].
#[derive(Clone, Debug)]
pub struct PortDef {
    /// label
    pub name: String,
    /// type
    pub ty: DataType,
    /// a default shown as a value bar while unlinked: (value, (min, max))
    pub default: Option<(f32, (f32, f32))>,
    /// takes any number of links
    pub multi: bool,
}

impl PortDef {
    /// A socket with no default.
    pub fn new(name: impl Into<String>, ty: DataType) -> PortDef {
        PortDef {
            name: name.into(),
            ty,
            default: None,
            multi: false,
        }
    }

    /// Show a value bar with this default over `range` while nothing is linked.
    pub fn value(mut self, v: f32, range: (f32, f32)) -> PortDef {
        self.default = Some((v, range));
        self
    }

    /// Take any number of links.
    pub fn multi(mut self) -> PortDef {
        self.multi = true;
        self
    }
}

/// Everything the evaluator and the add menu need to know about a kind of node.
#[derive(Clone)]
pub struct NodeDef {
    /// name in the menu and the node header
    pub name: String,
    /// menu category
    pub category: String,
    /// extra search words
    pub keywords: String,
    /// inputs
    pub inputs: Vec<PortDef>,
    /// outputs
    pub outputs: Vec<PortDef>,
    /// the controls each new node starts with
    pub fields: Vec<Field>,
    /// shows its first input picture in its first (image) field: see [`Evaluator::sync_previews`]
    pub preview: bool,
    /// runs only when one of its buttons is pressed, not whenever an input changes
    pub manual: bool,
    /// shows a thumbnail of its first image output (see [`NodeDef::thumbnail`])
    pub thumbnail: bool,
    /// header color
    pub color: Option<Color>,
    eval: Rc<dyn Fn(&mut Ctx) -> Result<(), String>>,
}

impl NodeDef {
    /// A definition with no sockets and an evaluator that does nothing.
    pub fn new(name: impl Into<String>) -> NodeDef {
        NodeDef {
            name: name.into(),
            category: "Other".into(),
            keywords: String::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            fields: Vec::new(),
            preview: false,
            manual: false,
            thumbnail: false,
            color: None,
            eval: Rc::new(|_| Ok(())),
        }
    }

    /// Menu category.
    pub fn category(mut self, c: impl Into<String>) -> Self {
        self.category = c.into();
        self
    }

    /// Extra search words.
    pub fn keywords(mut self, k: impl Into<String>) -> Self {
        self.keywords = k.into();
        self
    }

    /// An input.
    pub fn input(mut self, name: impl Into<String>, ty: DataType) -> Self {
        self.inputs.push(PortDef {
            name: name.into(),
            ty,
            default: None,
            multi: false,
        });
        self
    }

    /// An input with a default value bar over `range`.
    pub fn input_value(
        mut self,
        name: impl Into<String>,
        ty: DataType,
        v: f32,
        range: (f32, f32),
    ) -> Self {
        self.inputs.push(PortDef {
            name: name.into(),
            ty,
            default: Some((v, range)),
            multi: false,
        });
        self
    }

    /// An input that takes any number of links.
    pub fn input_multi(mut self, name: impl Into<String>, ty: DataType) -> Self {
        self.inputs.push(PortDef {
            name: name.into(),
            ty,
            default: None,
            multi: true,
        });
        self
    }

    /// An output.
    pub fn output(mut self, name: impl Into<String>, ty: DataType) -> Self {
        self.outputs.push(PortDef {
            name: name.into(),
            ty,
            default: None,
            multi: false,
        });
        self
    }

    /// A control (text box, drop-down, number, ...) new nodes start with.
    pub fn field(mut self, f: Field) -> Self {
        self.fields.push(f);
        self
    }

    /// Show the first input picture in the node (needs an image field first).
    pub fn preview(mut self) -> Self {
        self.preview = true;
        self
    }

    /// Header color.
    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }

    /// Run only when asked: the node gets a **Run** button, and changes to its inputs and
    /// fields do not recompute it (see [`Evaluator::is_stale`]). For nodes that take long
    /// enough that computing them on every tweak would make the editor feel stuck.
    pub fn manual(mut self) -> Self {
        self.manual = true;
        self
    }

    /// Show a small copy of the node's first image output in the node (see [`thumbnail`] and
    /// [`Evaluator::sync_previews`]). The full picture is what flows on the wire.
    pub fn thumbnail(mut self) -> Self {
        self.thumbnail = true;
        self
    }

    /// A definition from a [`NodeImpl`].
    pub fn from_impl(n: impl NodeImpl) -> NodeDef {
        let n = Rc::new(n);
        let mut d = NodeDef::new(n.name())
            .category(n.category())
            .keywords(n.keywords());
        d.inputs = n.inputs();
        d.outputs = n.outputs();
        d.fields = n.fields();
        d.manual = n.manual();
        d.thumbnail = n.thumbnail();
        d.color = n.color();
        d.eval(move |cx| n.eval(cx))
    }

    /// What the node computes: read inputs and fields from the [`Ctx`], write outputs with
    /// [`Ctx::set`]. An `Err` is shown by the app (see [`Evaluator::error`]) and leaves the
    /// outputs empty.
    pub fn eval(mut self, f: impl Fn(&mut Ctx) -> Result<(), String> + 'static) -> Self {
        self.eval = Rc::new(f);
        self
    }

    /// A new node of this kind; `kind` is its index in the registry.
    pub fn spec(&self, kind: u32) -> NodeSpec {
        let mut s = NodeSpec::new(&self.name).kind(kind);
        for p in &self.inputs {
            let mut sock = Socket::new(&p.name, p.ty.socket());
            if let Some((v, r)) = p.default {
                sock = sock.value(v, r);
                if p.ty == DataType::Int {
                    sock = sock.int();
                }
            }
            if p.multi {
                sock = sock.multi();
            }
            s = s.input(sock);
        }
        for p in &self.outputs {
            s = s.output(Socket::new(&p.name, p.ty.socket()));
        }
        for f in &self.fields {
            s = s.field(f.clone());
        }
        if self.manual {
            s = s.field(Field::button("Run"));
        }
        if self.thumbnail {
            s = s.field(Field::Image(make_image(1, 1, vec![0, 0, 0, 0])));
        }
        if let Some(c) = self.color {
            s = s.color(c);
        }
        s
    }
}

/// A kind of node, described the way ComfyUI describes one: what it takes, what it gives, and
/// the code that turns one into the other. The editor and the evaluator do the rest.
///
/// ```ignore
/// struct Invert;
/// impl NodeImpl for Invert {
///     fn name(&self) -> String { "Invert".into() }
///     fn category(&self) -> String { "Filter".into() }
///     fn inputs(&self) -> Vec<PortDef> { vec![PortDef::new("Image", DataType::Image)] }
///     fn outputs(&self) -> Vec<PortDef> { vec![PortDef::new("Image", DataType::Image)] }
///     fn eval(&self, cx: &mut Ctx) -> Result<(), String> {
///         let img = cx.image(0).ok_or("no image")?;
///         cx.set(0, Value::Image(invert(img)));
///         Ok(())
///     }
/// }
/// let reg = Registry::with_std().register(Invert);
/// ```
///
/// The provider of the node owns the processing; this crate has no decoders, filters or
/// network, only the plumbing.
pub trait NodeImpl: 'static {
    /// Name in the menu and in the node's header.
    fn name(&self) -> String;
    /// Menu category.
    fn category(&self) -> String {
        "Other".into()
    }
    /// Extra search words.
    fn keywords(&self) -> String {
        String::new()
    }
    /// The inputs, top to bottom.
    fn inputs(&self) -> Vec<PortDef> {
        Vec::new()
    }
    /// The outputs, top to bottom.
    fn outputs(&self) -> Vec<PortDef> {
        Vec::new()
    }
    /// The controls (text, drop-downs, numbers, ...) each new node starts with.
    fn fields(&self) -> Vec<Field> {
        Vec::new()
    }
    /// Run only when its **Run** button is pressed (see [`NodeDef::manual`]).
    fn manual(&self) -> bool {
        false
    }
    /// Show a thumbnail of the first image output (see [`NodeDef::thumbnail`]).
    fn thumbnail(&self) -> bool {
        false
    }
    /// Header color.
    fn color(&self) -> Option<Color> {
        None
    }
    /// Compute: read inputs and fields from the [`Ctx`], write outputs with [`Ctx::set`]. An
    /// `Err` is kept for [`Evaluator::error`] and leaves the outputs empty.
    fn eval(&self, cx: &mut Ctx) -> Result<(), String>;
}

/// The node definitions of an app. A node's [`Node::kind`] is its index here.
#[derive(Clone, Default)]
pub struct Registry {
    defs: Vec<NodeDef>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Registry {
        Registry::default()
    }

    /// A registry with the standard nodes ([`std_nodes`]).
    pub fn with_std() -> Registry {
        std_nodes()
            .into_iter()
            .fold(Registry::new(), |r, d| r.add(d))
    }

    /// Add a definition.
    pub fn add(mut self, def: NodeDef) -> Self {
        self.defs.push(def);
        self
    }

    /// Add a node described by a [`NodeImpl`].
    pub fn register(self, node: impl NodeImpl) -> Self {
        self.add(NodeDef::from_impl(node))
    }

    /// The definition of a node kind.
    pub fn def(&self, kind: u32) -> Option<&NodeDef> {
        self.defs.get(kind as usize)
    }

    /// A new node of `kind`.
    pub fn spec(&self, kind: u32) -> Option<NodeSpec> {
        self.def(kind).map(|d| d.spec(kind))
    }

    /// The add menu for these nodes.
    pub fn catalog(&self) -> Catalog {
        let mut c = Catalog::new();
        for (i, d) in self.defs.iter().enumerate() {
            let d = d.clone();
            c = c
                .add(d.category.clone(), d.name.clone(), move || d.spec(i as u32))
                .keywords(self.defs[i].keywords.clone());
        }
        c
    }
}

/// What a node's evaluator sees.
pub struct Ctx<'a> {
    node: &'a Node,
    def: &'a NodeDef,
    inputs: Vec<Vec<Value>>,
    outputs: Vec<Value>,
}

impl Ctx<'_> {
    /// Input `i`'s value: what is linked in, else the value bar's default, else `Value::None`.
    pub fn input(&self, i: usize) -> &Value {
        self.inputs
            .get(i)
            .and_then(|v| v.first())
            .unwrap_or(&Value::None)
    }

    /// Every value linked into input `i` (a multi-input).
    pub fn all(&self, i: usize) -> &[Value] {
        self.inputs.get(i).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Input `i` as a float (0 when missing).
    pub fn float(&self, i: usize) -> f32 {
        self.input(i).float().unwrap_or(0.0)
    }

    /// Input `i` as an int (0 when missing).
    pub fn int(&self, i: usize) -> i64 {
        match self.input(i) {
            Value::Float(v) => v.round() as i64,
            v => v.int().unwrap_or(0),
        }
    }

    /// Input `i` as a bool.
    pub fn bool(&self, i: usize) -> bool {
        self.input(i).bool().unwrap_or(false)
    }

    /// Input `i` as text (empty when missing).
    pub fn text(&self, i: usize) -> &str {
        self.input(i).text().unwrap_or("")
    }

    /// Input `i` as a color (white when missing).
    pub fn color(&self, i: usize) -> Color {
        self.input(i).color().unwrap_or_else(|| rgb(0xffffff))
    }

    /// Input `i` as a picture.
    pub fn image(&self, i: usize) -> Option<&Image> {
        self.input(i).image()
    }

    /// The node's field `i`.
    pub fn field(&self, i: usize) -> Option<&Field> {
        self.node.fields.get(i)
    }

    /// Field `i` as text (a text box).
    pub fn text_field(&self, i: usize) -> &str {
        match self.field(i) {
            Some(Field::Text { value, .. }) => value,
            _ => "",
        }
    }

    /// Field `i` as a drop-down choice (the selected index).
    pub fn choice(&self, i: usize) -> usize {
        match self.field(i) {
            Some(Field::Dropdown { selected, .. }) => *selected,
            _ => 0,
        }
    }

    /// Field `i` as a color.
    pub fn color_field(&self, i: usize) -> Color {
        match self.field(i) {
            Some(Field::Color(c)) => *c,
            _ => rgb(0xffffff),
        }
    }

    /// Field `i` as a number.
    pub fn number_field(&self, i: usize) -> f32 {
        match self.field(i) {
            Some(Field::Number { value, .. }) => *value,
            _ => 0.0,
        }
    }

    /// Field `i` as the data of a [`Field::Custom`], if it is one holding a `T`.
    pub fn custom<T: 'static>(&self, i: usize) -> Option<&T> {
        match self.field(i) {
            Some(Field::Custom(c)) => c.get(),
            _ => None,
        }
    }

    /// Field `i` as a check box.
    pub fn toggle_field(&self, i: usize) -> bool {
        matches!(self.field(i), Some(Field::Toggle { value: true, .. }))
    }

    /// Set output `o`.
    pub fn set(&mut self, o: usize, v: Value) {
        if let Some(slot) = self.outputs.get_mut(o) {
            *slot = v;
        }
    }

    /// The node's definition.
    pub fn def(&self) -> &NodeDef {
        self.def
    }
}

/// Computes a graph, keeping the results and recomputing only what changed (and what is
/// downstream of it). Groups are computed by evaluators of their own, one per group node.
pub struct Evaluator {
    results: HashMap<NodeId, Vec<Value>>,
    errors: HashMap<NodeId, String>,
    dirty: HashSet<NodeId>,
    all: bool,
    /// manual nodes whose buttons were pressed since the last run
    pressed: HashSet<NodeId>,
    /// manual nodes whose inputs changed, or that never ran, since they last ran
    stale: HashSet<NodeId>,
    /// one evaluator per group node
    groups: HashMap<NodeId, Evaluator>,
    /// what feeds a group's inputs (set by the evaluator of the graph the group is in)
    bound: Vec<Value>,
    bound_dirty: bool,
    thumbs: HashMap<u64, Image>,
    thumb_px: u32,
}

impl Default for Evaluator {
    fn default() -> Self {
        Evaluator {
            results: HashMap::new(),
            errors: HashMap::new(),
            dirty: HashSet::new(),
            all: false,
            pressed: HashSet::new(),
            stale: HashSet::new(),
            groups: HashMap::new(),
            bound: Vec::new(),
            bound_dirty: false,
            thumbs: HashMap::new(),
            thumb_px: 256,
        }
    }
}

impl Evaluator {
    /// An evaluator with nothing computed yet.
    pub fn new() -> Evaluator {
        Evaluator {
            all: true,
            ..Default::default()
        }
    }

    /// The size, in pixels along the longer side, of the thumbnails nodes show (default 256).
    pub fn thumbnail_size(mut self, px: u32) -> Self {
        self.thumb_px = px.max(1);
        self
    }

    /// Recompute `id` (and everything fed by it) at the next [`Evaluator::run`].
    pub fn invalidate(&mut self, id: NodeId) {
        self.dirty.insert(id);
    }

    /// Recompute everything at the next run (manual nodes still wait for their button).
    pub fn invalidate_all(&mut self) {
        self.all = true;
    }

    /// Run manual node `id` at the next [`Evaluator::run`], as if its button was pressed.
    pub fn press(&mut self, id: NodeId) {
        self.pressed.insert(id);
        self.dirty.insert(id);
    }

    /// Mark what an editor event changed: values, links, mutes, removals, undo, groups. A
    /// button on a [manual](NodeDef::manual) node runs it.
    pub fn apply(&mut self, e: &Event) {
        match e {
            Event::Button { node, .. } => self.press(*node),
            Event::Value { node, .. }
            | Event::Text { node, .. }
            | Event::Choice { node, .. }
            | Event::Color { node, .. }
            | Event::Number { node, .. }
            | Event::Toggled { node, .. }
            | Event::Exited(node) => self.invalidate(*node),
            Event::Linked { link, replaced } => {
                self.invalidate(link.to.node);
                if let Some(r) = replaced {
                    self.invalidate(r.to.node);
                }
            }
            Event::Unlinked(l) => self.invalidate(l.to.node),
            Event::Muted(ids) | Event::Added(ids) => ids.iter().for_each(|i| self.invalidate(*i)),
            Event::Removed { .. }
            | Event::Replaced
            | Event::RerouteAdded { .. }
            | Event::Grouped { .. }
            | Event::Ungrouped { .. } => self.invalidate_all(),
            _ => {}
        }
    }

    /// [`Evaluator::apply`] for an event that happened inside the groups `path` (the canvas'
    /// [`path`](crate::Canvas::path)): the event is applied by that group's evaluator and every
    /// group on the way is marked to recompute.
    pub fn apply_at(&mut self, path: &[NodeId], e: &Event) {
        match path.split_first() {
            None => self.apply(e),
            Some((g, rest)) => {
                self.invalidate(*g);
                self.groups.entry(*g).or_default().apply_at(rest, e);
            }
        }
    }

    /// Output `o` of node `id` from the last run.
    pub fn output(&self, id: NodeId, o: usize) -> Option<&Value> {
        self.results.get(&id)?.get(o)
    }

    /// The error a node's evaluator returned in the last run. A group reports the first error
    /// of the nodes inside it.
    pub fn error(&self, id: NodeId) -> Option<&str> {
        self.errors.get(&id).map(String::as_str)
    }

    /// Whether a manual node has not run since it was added or since something it depends on
    /// changed: what it shows is out of date until its button is pressed.
    pub fn is_stale(&self, id: NodeId) -> bool {
        self.stale.contains(&id)
    }

    /// The evaluator of group node `id`, for reading what is inside it.
    pub fn group(&self, id: NodeId) -> Option<&Evaluator> {
        self.groups.get(&id)
    }

    /// Recompute what is dirty. Returns the nodes that were recomputed, in order. A graph
    /// with a cycle computes nothing (the editor does not let one be made).
    pub fn run(&mut self, graph: &Graph, reg: &Registry) -> Vec<NodeId> {
        let Ok(order) = graph.topo_order() else {
            return Vec::new();
        };
        let live: HashSet<NodeId> = order.iter().copied().collect();
        self.results.retain(|k, _| live.contains(k));
        self.errors.retain(|k, _| live.contains(k));
        self.stale.retain(|k| live.contains(k));
        self.groups.retain(|k, _| live.contains(k));
        if self.bound_dirty {
            // new values on the group's inputs: everything fed by them is dirty
            for n in graph.nodes().filter(|n| n.role == Role::GroupInput) {
                self.dirty.insert(n.id);
            }
            self.bound_dirty = false;
        }
        let mut todo: HashSet<NodeId> = if self.all {
            live.clone()
        } else {
            self.dirty
                .iter()
                .copied()
                .filter(|i| live.contains(i))
                .collect()
        };
        // anything without a result yet (a new node) is dirty too
        todo.extend(
            order
                .iter()
                .copied()
                .filter(|i| !self.results.contains_key(i)),
        );
        self.all = false;
        self.dirty.clear();
        let mut ran = Vec::new();
        for id in order {
            let Some(node) = graph.node(id) else { continue };
            // dirty when asked, or when something feeding it was recomputed
            let fed = graph
                .links()
                .iter()
                .any(|l| l.to.node == id && todo.contains(&l.from.node));
            if !todo.contains(&id) && !fed {
                continue;
            }
            let manual = node.role == Role::Normal && reg.def(node.kind).is_some_and(|d| d.manual);
            if manual {
                if self.pressed.contains(&id) {
                    self.stale.remove(&id);
                } else {
                    // it waits for its button; what it shows is out of date meanwhile
                    self.stale.insert(id);
                    todo.remove(&id);
                    self.results
                        .entry(id)
                        .or_insert_with(|| vec![Value::None; node.outputs.len()]);
                    continue;
                }
            }
            todo.insert(id);
            self.compute(graph, reg, node);
            ran.push(id);
        }
        self.pressed.clear();
        ran
    }

    /// Hand a group's evaluator what feeds the group's inputs.
    fn bind(&mut self, values: Vec<Value>) {
        let same = values.len() == self.bound.len()
            && values.iter().zip(&self.bound).all(|(a, b)| a.same(b));
        if !same {
            self.bound = values;
            self.bound_dirty = true;
        }
    }

    fn compute(&mut self, graph: &Graph, reg: &Registry, node: &Node) {
        let def = reg.def(node.kind);
        let mut inputs: Vec<Vec<Value>> = Vec::new();
        for (i, s) in node.inputs.iter().enumerate() {
            let port = Port {
                node: node.id,
                dir: crate::Dir::In,
                index: i as u16,
            };
            let ty = DataType::from_socket(s.ty);
            let mut vals: Vec<Value> = graph
                .links_into(port)
                .filter_map(|l| {
                    self.results
                        .get(&l.from.node)?
                        .get(l.from.index as usize)
                        .cloned()
                })
                .map(|v| v.convert(ty))
                .collect();
            if vals.is_empty() {
                if let Some(d) = s.value {
                    vals.push(match ty {
                        DataType::Int => Value::Int(d.round() as i64),
                        _ => Value::Float(d),
                    });
                }
            }
            inputs.push(vals);
        }
        let n_out = node.outputs.len();
        let mut outputs = vec![Value::None; n_out];
        self.errors.remove(&node.id);
        if node.muted && node.role == Role::Normal {
            // a muted node passes through: each output takes the first input of its type
            for (k, o) in node.outputs.iter().enumerate() {
                let want = DataType::from_socket(o.ty);
                if let Some(v) = node
                    .inputs
                    .iter()
                    .enumerate()
                    .find(|(_, s)| DataType::from_socket(s.ty) == want)
                    .and_then(|(i, _)| inputs[i].first().cloned())
                {
                    outputs[k] = v;
                }
            }
        } else {
            match &node.role {
                Role::GroupInput => {
                    for (k, o) in outputs.iter_mut().enumerate() {
                        *o = self.bound.get(k).cloned().unwrap_or(Value::None);
                    }
                }
                // a group's outputs are whatever arrives here
                Role::GroupOutput => {
                    outputs = inputs
                        .iter()
                        .map(|v| v.first().cloned().unwrap_or(Value::None))
                        .collect();
                }
                Role::Group(inner) => {
                    let bound = inputs
                        .iter()
                        .map(|v| v.first().cloned().unwrap_or(Value::None))
                        .collect();
                    let child = self.groups.entry(node.id).or_insert_with(Evaluator::new);
                    child.thumb_px = self.thumb_px;
                    child.bind(bound);
                    child.run(inner, reg);
                    if let Some((_, out)) = inner.group_io() {
                        for (k, o) in outputs.iter_mut().enumerate() {
                            *o = child
                                .results
                                .get(&out)
                                .and_then(|r| r.get(k))
                                .cloned()
                                .unwrap_or(Value::None);
                        }
                    }
                    if let Some((id, e)) = child.errors.iter().min_by_key(|(k, _)| **k) {
                        let title = inner.node(*id).map_or("", |n| n.title.as_str());
                        self.errors.insert(node.id, format!("{title}: {e}"));
                    }
                }
                Role::Normal => {
                    if let Some(def) = def {
                        let mut cx = Ctx {
                            node,
                            def,
                            inputs,
                            outputs,
                        };
                        if let Err(e) = (def.eval)(&mut cx) {
                            self.errors.insert(node.id, e);
                            cx.outputs.iter_mut().for_each(|o| *o = Value::None);
                        }
                        outputs = cx.outputs;
                    }
                }
            }
        }
        self.results.insert(node.id, outputs);
    }

    /// Put each node's picture into its image field: a preview node shows its first input
    /// (see [`NodeDef::preview`]), a [thumbnail](NodeDef::thumbnail) node its first image
    /// output. What is shown is a [`thumbnail`] of at most 256 px, kept until the picture
    /// changes; the full-size picture is untouched. Call it with the graph after
    /// [`Evaluator::run`]; returns whether anything changed. Inside a group, use
    /// [`Evaluator::sync_previews_at`].
    pub fn sync_previews(&mut self, graph: &mut Graph, reg: &Registry) -> bool {
        let todo: Vec<(NodeId, Option<Image>)> = graph
            .nodes()
            .filter_map(|n| {
                let def = reg.def(n.kind).filter(|_| n.role == Role::Normal)?;
                let src = if def.preview {
                    let port = Port {
                        node: n.id,
                        dir: crate::Dir::In,
                        index: 0,
                    };
                    graph.link_into(port).and_then(|l| {
                        self.results
                            .get(&l.from.node)?
                            .get(l.from.index as usize)?
                            .image()
                            .cloned()
                    })
                } else if def.thumbnail {
                    self.results
                        .get(&n.id)?
                        .iter()
                        .find_map(|v| v.image())
                        .cloned()
                } else {
                    return None;
                };
                Some((n.id, src))
            })
            .collect();
        let mut used = HashSet::new();
        let mut changed = false;
        for (id, img) in todo {
            let Some(img) = img else { continue };
            used.insert(img.id);
            let px = self.thumb_px;
            let thumb = self
                .thumbs
                .entry(img.id)
                .or_insert_with(|| thumbnail(&img, px))
                .clone();
            let Some(n) = graph.node_mut(id) else {
                continue;
            };
            let Some(slot) = n.fields.iter_mut().find(|f| matches!(f, Field::Image(_))) else {
                continue;
            };
            let new = Field::Image(thumb);
            if *slot != new {
                *slot = new;
                changed = true;
            }
        }
        self.thumbs.retain(|k, _| used.contains(k));
        changed
    }

    /// [`Evaluator::sync_previews`] for the graph inside the groups `path` (the canvas'
    /// [`path`](crate::Canvas::path)).
    pub fn sync_previews_at(&mut self, path: &[NodeId], graph: &mut Graph, reg: &Registry) -> bool {
        match path.split_first() {
            None => self.sync_previews(graph, reg),
            Some((g, rest)) => self
                .groups
                .get_mut(g)
                .is_some_and(|c| c.sync_previews_at(rest, graph, reg)),
        }
    }
}

// ---- standard nodes ----------------------------------------------------------------------

const MATH_OPS: [&str; 13] = [
    "Add",
    "Subtract",
    "Multiply",
    "Divide",
    "Power",
    "Minimum",
    "Maximum",
    "Modulo",
    "Sine",
    "Cosine",
    "Absolute",
    "Square Root",
    "Round",
];

/// Apply Math operation `op` (an index into the drop-down) to `a` and `b`.
pub fn math(op: usize, a: f32, b: f32) -> f32 {
    match op {
        0 => a + b,
        1 => a - b,
        2 => a * b,
        3 => {
            if b == 0.0 {
                0.0
            } else {
                a / b
            }
        }
        4 => a.powf(b),
        5 => a.min(b),
        6 => a.max(b),
        7 => {
            if b == 0.0 {
                0.0
            } else {
                a.rem_euclid(b)
            }
        }
        8 => a.sin(),
        9 => a.cos(),
        10 => a.abs(),
        11 => a.max(0.0).sqrt(),
        12 => a.round(),
        _ => a,
    }
}

fn image_size(cx: &Ctx, w: usize, h: usize) -> Result<(u32, u32), String> {
    let (w, h) = (cx.int(w), cx.int(h));
    if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
        return Err(format!("size {w}x{h} is outside 1..4096"));
    }
    Ok((w as u32, h as u32))
}

fn lerp(a: Color, b: Color, t: f32) -> Color {
    a.lerp(b, t.clamp(0.0, 1.0))
}

/// Paint `cover(x, y) -> 0..1` (coverage of the shape at pixel center, in -1..1 coordinates
/// scaled by the shorter side) over `bg` with `fill`.
fn shape_image(
    w: u32,
    h: u32,
    fill: Color,
    bg: Color,
    cover: impl Fn(f32, f32, f32) -> f32,
) -> Image {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    let half = w.min(h) as f32 * 0.5;
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = (
                (x as f32 + 0.5 - w as f32 * 0.5) / half,
                (y as f32 + 0.5 - h as f32 * 0.5) / half,
            );
            // one pixel in normalized units, for the anti-aliased edge
            let c = cover(nx, ny, 1.0 / half).clamp(0.0, 1.0);
            let col = lerp(bg, fill, c);
            px.extend([
                (col.r * 255.0 + 0.5) as u8,
                (col.g * 255.0 + 0.5) as u8,
                (col.b * 255.0 + 0.5) as u8,
                (col.a * 255.0 + 0.5) as u8,
            ]);
        }
    }
    make_image(w, h, px)
}

fn size_inputs(d: NodeDef) -> NodeDef {
    d.input_value("Width", DataType::Int, 256.0, (1.0, 2048.0))
        .input_value("Height", DataType::Int, 256.0, (1.0, 2048.0))
}

fn shape_colors(d: NodeDef) -> NodeDef {
    d.field(Field::Color(rgb(0xffffff)))
        .field(Field::Color(Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }))
}

/// The standard nodes: primitive values, math, utilities, shapes and a gradient.
pub fn std_nodes() -> Vec<NodeDef> {
    let input = |name: &str| NodeDef::new(name).category("Input");
    vec![
        input("Float")
            .keywords("number value")
            .output("Value", DataType::Float)
            .field(Field::number("Value", 0.0, -100.0, 100.0))
            .eval(|cx| {
                let v = cx.number_field(0);
                cx.set(0, Value::Float(v));
                Ok(())
            }),
        input("Integer")
            .keywords("number int")
            .output("Value", DataType::Int)
            .field(Field::integer("Value", 0, -1000, 1000))
            .eval(|cx| {
                let v = cx.number_field(0).round() as i64;
                cx.set(0, Value::Int(v));
                Ok(())
            }),
        input("Boolean")
            .keywords("true false switch")
            .output("Value", DataType::Bool)
            .field(Field::toggle("Value", false))
            .eval(|cx| {
                let v = cx.toggle_field(0);
                cx.set(0, Value::Bool(v));
                Ok(())
            }),
        input("String")
            .keywords("text")
            .output("Value", DataType::Text)
            .field(Field::text(""))
            .eval(|cx| {
                let v: Rc<str> = cx.text_field(0).into();
                cx.set(0, Value::Text(v));
                Ok(())
            }),
        input("Text Area")
            .keywords("multiline text string prompt")
            .output("Value", DataType::Text)
            .field(Field::text_area(""))
            .eval(|cx| {
                let v: Rc<str> = cx.text_field(0).into();
                cx.set(0, Value::Text(v));
                Ok(())
            }),
        input("Color")
            .output("Color", DataType::Color)
            .field(Field::Color(rgb(0x3b82f6)))
            .eval(|cx| {
                let c = cx.color_field(0);
                cx.set(0, Value::Color(c));
                Ok(())
            }),
        NodeDef::new("Math")
            .category("Math")
            .keywords("add subtract multiply divide power sin cos")
            .input_value("A", DataType::Float, 0.5, (-10.0, 10.0))
            .input_value("B", DataType::Float, 0.5, (-10.0, 10.0))
            .output("Result", DataType::Float)
            .field(Field::dropdown(MATH_OPS, 0))
            .eval(|cx| {
                let r = math(cx.choice(0), cx.float(0), cx.float(1));
                cx.set(0, Value::Float(r));
                Ok(())
            }),
        NodeDef::new("Clamp")
            .category("Math")
            .input_value("Value", DataType::Float, 0.5, (-10.0, 10.0))
            .input_value("Min", DataType::Float, 0.0, (-10.0, 10.0))
            .input_value("Max", DataType::Float, 1.0, (-10.0, 10.0))
            .output("Result", DataType::Float)
            .eval(|cx| {
                let (lo, hi) = (cx.float(1), cx.float(2));
                let r = cx.float(0).clamp(lo.min(hi), lo.max(hi));
                cx.set(0, Value::Float(r));
                Ok(())
            }),
        NodeDef::new("Mix")
            .category("Math")
            .keywords("lerp interpolate blend")
            .input_value("Factor", DataType::Float, 0.5, (0.0, 1.0))
            .input_value("A", DataType::Float, 0.0, (-10.0, 10.0))
            .input_value("B", DataType::Float, 1.0, (-10.0, 10.0))
            .output("Result", DataType::Float)
            .eval(|cx| {
                let t = cx.float(0);
                let r = cx.float(1) * (1.0 - t) + cx.float(2) * t;
                cx.set(0, Value::Float(r));
                Ok(())
            }),
        NodeDef::new("Image Info")
            .category("Utility")
            .keywords("size width height dimensions")
            .input("Image", DataType::Image)
            .output("Width", DataType::Int)
            .output("Height", DataType::Int)
            .output("Aspect", DataType::Float)
            .eval(|cx| {
                let Some(img) = cx.image(0) else {
                    return Err("no image".into());
                };
                let (w, h) = (img.width, img.height);
                cx.set(0, Value::Int(w as i64));
                cx.set(1, Value::Int(h as i64));
                cx.set(2, Value::Float(w as f32 / h.max(1) as f32));
                Ok(())
            }),
        NodeDef::new("Image Preview")
            .category("Utility")
            .keywords("viewer display")
            .input("Image", DataType::Image)
            .output("Image", DataType::Image)
            .field(Field::Image(make_image(1, 1, vec![0, 0, 0, 0])))
            .preview()
            .eval(|cx| {
                let v = cx.input(0).clone();
                cx.set(0, v);
                Ok(())
            }),
        size_inputs(NodeDef::new("Rectangle").category("Shape").thumbnail())
            .input_value("Scale X", DataType::Float, 0.8, (0.0, 1.0))
            .input_value("Scale Y", DataType::Float, 0.6, (0.0, 1.0))
            .input_value("Corner", DataType::Float, 0.1, (0.0, 1.0))
            .output("Image", DataType::Image)
            .pipe(shape_colors)
            .eval(|cx| {
                let (w, h) = image_size(cx, 0, 1)?;
                let (fill, bg) = (cx.color_field(0), cx.color_field(1));
                let (hx, hy, r) = (cx.float(2), cx.float(3), cx.float(4).clamp(0.0, 1.0));
                let r = r * hx.min(hy);
                let img = shape_image(w, h, fill, bg, move |x, y, px| {
                    // signed distance to a rounded box
                    let (qx, qy) = (x.abs() - (hx - r), y.abs() - (hy - r));
                    let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                    0.5 - d / px
                });
                cx.set(0, Value::Image(img));
                Ok(())
            }),
        size_inputs(
            NodeDef::new("Circle")
                .category("Shape")
                .keywords("ellipse")
                .thumbnail(),
        )
        .input_value("Radius", DataType::Float, 0.8, (0.0, 1.0))
        .output("Image", DataType::Image)
        .pipe(shape_colors)
        .eval(|cx| {
            let (w, h) = image_size(cx, 0, 1)?;
            let (fill, bg) = (cx.color_field(0), cx.color_field(1));
            let r = cx.float(2);
            // the radius is a fraction of half the image, so a wide image gives an ellipse
            let img = shape_image(w, h, fill, bg, move |x, y, px| 0.5 - (x.hypot(y) - r) / px);
            cx.set(0, Value::Image(img));
            Ok(())
        }),
        size_inputs(
            NodeDef::new("Polygon")
                .category("Shape")
                .keywords("triangle hexagon star")
                .thumbnail(),
        )
        .input_value("Sides", DataType::Int, 5.0, (3.0, 12.0))
        .input_value("Radius", DataType::Float, 0.8, (0.0, 1.0))
        .input_value("Rotation", DataType::Float, 0.0, (0.0, 360.0))
        .output("Image", DataType::Image)
        .pipe(shape_colors)
        .eval(|cx| {
            let (w, h) = image_size(cx, 0, 1)?;
            let (fill, bg) = (cx.color_field(0), cx.color_field(1));
            let n = cx.int(2).clamp(3, 64) as f32;
            let (r, rot) = (cx.float(3), cx.float(4).to_radians());
            let img = shape_image(w, h, fill, bg, move |x, y, px| {
                // distance to a regular polygon of circumradius r
                let a = y.atan2(x) - rot + std::f32::consts::FRAC_PI_2;
                let sector = std::f32::consts::TAU / n;
                let t = (a.rem_euclid(sector)) - sector * 0.5;
                let d = x.hypot(y) * t.cos() - r * (std::f32::consts::PI / n).cos();
                0.5 - d / px
            });
            cx.set(0, Value::Image(img));
            Ok(())
        }),
        size_inputs(
            NodeDef::new("Gradient")
                .category("Texture")
                .keywords("linear radial ramp")
                .thumbnail(),
        )
        .input_value("Angle", DataType::Float, 0.0, (0.0, 360.0))
        .output("Image", DataType::Image)
        .field(Field::dropdown(["Linear", "Radial"], 0))
        .field(Field::Color(rgb(0x000000)))
        .field(Field::Color(rgb(0xffffff)))
        .eval(|cx| {
            let (w, h) = image_size(cx, 0, 1)?;
            let (kind, a, b) = (cx.choice(0), cx.color_field(1), cx.color_field(2));
            let ang = cx.float(2).to_radians();
            let (dx, dy) = (ang.cos(), ang.sin());
            let mut px = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    let (u, v) = (
                        (x as f32 + 0.5) / w as f32 - 0.5,
                        (y as f32 + 0.5) / h as f32 - 0.5,
                    );
                    let t = if kind == 0 {
                        // projected on the direction, spanning the box corner to corner
                        let span = dx.abs() + dy.abs();
                        0.5 + (u * dx + v * dy) / span.max(1e-4)
                    } else {
                        u.hypot(v) * 2.0
                    };
                    let c = lerp(a, b, t);
                    px.extend([
                        (c.r * 255.0 + 0.5) as u8,
                        (c.g * 255.0 + 0.5) as u8,
                        (c.b * 255.0 + 0.5) as u8,
                        (c.a * 255.0 + 0.5) as u8,
                    ]);
                }
            }
            cx.set(0, Value::Image(make_image(w, h, px)));
            Ok(())
        }),
    ]
}

impl NodeDef {
    fn pipe(self, f: impl FnOnce(NodeDef) -> NodeDef) -> NodeDef {
        f(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Dir;

    fn find(reg: &Registry, name: &str) -> u32 {
        (0..64)
            .find(|k| reg.def(*k).is_some_and(|d| d.name == name))
            .unwrap_or_else(|| panic!("no node {name}")) as u32
    }

    fn add(g: &mut Graph, reg: &Registry, name: &str) -> NodeId {
        g.add(reg.spec(find(reg, name)).unwrap())
    }

    fn port(n: NodeId, d: Dir, i: u16) -> Port {
        Port {
            node: n,
            dir: d,
            index: i,
        }
    }

    #[test]
    fn data_types_round_trip_and_widen() {
        for t in [
            DataType::Float,
            DataType::Int,
            DataType::Bool,
            DataType::Text,
            DataType::Color,
            DataType::Image,
            DataType::Custom(3),
            DataType::Any,
        ] {
            assert_eq!(DataType::from_socket(t.socket()), t);
        }
        assert!(DataType::Int.feeds(DataType::Float));
        assert!(DataType::Bool.feeds(DataType::Int));
        assert!(!DataType::Float.feeds(DataType::Int));
        assert!(!DataType::Image.feeds(DataType::Color));
        assert!(DataType::Image.feeds(DataType::Any));
    }

    #[test]
    fn math_node_uses_its_bars_and_operation() {
        let reg = Registry::with_std();
        let mut g = Graph::new();
        let m = add(&mut g, &reg, "Math");
        let mut ev = Evaluator::new();
        ev.run(&g, &reg);
        // default: 0.5 + 0.5
        assert_eq!(ev.output(m, 0).and_then(Value::float), Some(1.0));
        // choose Multiply, change a bar
        if let Some(n) = g.node_mut(m) {
            n.inputs[0].value = Some(3.0);
            n.inputs[1].value = Some(4.0);
            n.fields[0] = Field::dropdown(MATH_OPS, 2);
        }
        ev.invalidate(m);
        ev.run(&g, &reg);
        assert_eq!(ev.output(m, 0).and_then(Value::float), Some(12.0));
    }

    #[test]
    fn values_flow_and_only_dirty_nodes_recompute() {
        let reg = Registry::with_std();
        let mut g = Graph::new();
        let a = add(&mut g, &reg, "Float");
        let b = add(&mut g, &reg, "Float");
        let m = add(&mut g, &reg, "Math");
        let after = add(&mut g, &reg, "Clamp");
        g.link(port(a, Dir::Out, 0), port(m, Dir::In, 0), &compat)
            .unwrap();
        g.link(port(b, Dir::Out, 0), port(m, Dir::In, 1), &compat)
            .unwrap();
        g.link(port(m, Dir::Out, 0), port(after, Dir::In, 0), &compat)
            .unwrap();
        g.node_mut(a).unwrap().fields[0] = Field::number("Value", 2.0, -100.0, 100.0);
        g.node_mut(b).unwrap().fields[0] = Field::number("Value", 5.0, -100.0, 100.0);
        let mut ev = Evaluator::new();
        let ran = ev.run(&g, &reg);
        assert_eq!(ran.len(), 4);
        assert_eq!(ev.output(m, 0).and_then(Value::float), Some(7.0));
        // clamp(7, 0, 1) = 1
        assert_eq!(ev.output(after, 0).and_then(Value::float), Some(1.0));
        // nothing dirty: nothing runs
        assert!(ev.run(&g, &reg).is_empty());
        // changing `b` recomputes b and what is downstream, not `a`
        g.node_mut(b).unwrap().fields[0] = Field::number("Value", 9.0, -100.0, 100.0);
        ev.apply(&Event::Number {
            node: b,
            index: 0,
            value: 9.0,
        });
        let ran = ev.run(&g, &reg);
        assert_eq!(ran, [b, m, after]);
        assert_eq!(ev.output(m, 0).and_then(Value::float), Some(11.0));
    }

    #[test]
    fn int_feeds_float_and_muting_passes_through() {
        let reg = Registry::with_std();
        let mut g = Graph::new();
        let i = add(&mut g, &reg, "Integer");
        let m = add(&mut g, &reg, "Math");
        g.node_mut(i).unwrap().fields[0] = Field::integer("Value", 7, -1000, 1000);
        g.link(port(i, Dir::Out, 0), port(m, Dir::In, 0), &compat)
            .unwrap();
        let mut ev = Evaluator::new();
        ev.run(&g, &reg);
        assert_eq!(ev.output(m, 0).and_then(Value::float), Some(7.5));
        g.node_mut(m).unwrap().muted = true;
        ev.apply(&Event::Muted(vec![m]));
        ev.run(&g, &reg);
        // the muted node hands its first float input through
        assert_eq!(ev.output(m, 0).and_then(Value::float), Some(7.0));
    }

    #[test]
    fn multi_inputs_collect_every_link_and_errors_are_kept() {
        let seen = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let s2 = seen.clone();
        let reg = Registry::with_std()
            .add(
                NodeDef::new("Sum")
                    .input_multi("In", DataType::Float)
                    .output("Out", DataType::Float)
                    .eval(move |cx| {
                        s2.set(cx.all(0).len());
                        let t: f32 = cx.all(0).iter().filter_map(Value::float).sum();
                        cx.set(0, Value::Float(t));
                        Ok(())
                    }),
            )
            .add(
                NodeDef::new("Fail")
                    .output("x", DataType::Float)
                    .eval(|_| Err("boom".into())),
            );
        let mut g = Graph::new();
        let (a, b) = (add(&mut g, &reg, "Float"), add(&mut g, &reg, "Float"));
        g.node_mut(a).unwrap().fields[0] = Field::number("Value", 1.5, -100.0, 100.0);
        g.node_mut(b).unwrap().fields[0] = Field::number("Value", 2.0, -100.0, 100.0);
        let sum = add(&mut g, &reg, "Sum");
        let fail = add(&mut g, &reg, "Fail");
        g.link(port(a, Dir::Out, 0), port(sum, Dir::In, 0), &compat)
            .unwrap();
        g.link(port(b, Dir::Out, 0), port(sum, Dir::In, 0), &compat)
            .unwrap();
        let mut ev = Evaluator::new();
        ev.run(&g, &reg);
        assert_eq!(seen.get(), 2);
        assert_eq!(ev.output(sum, 0).and_then(Value::float), Some(3.5));
        assert_eq!(ev.error(fail), Some("boom"));
        assert!(matches!(ev.output(fail, 0), Some(Value::None)));
    }

    #[test]
    fn shapes_and_gradients_make_images_that_info_and_preview_read() {
        let reg = Registry::with_std();
        let mut g = Graph::new();
        let c = add(&mut g, &reg, "Circle");
        {
            let n = g.node_mut(c).unwrap();
            n.inputs[0].value = Some(64.0);
            n.inputs[1].value = Some(32.0);
        }
        let info = add(&mut g, &reg, "Image Info");
        let prev = add(&mut g, &reg, "Image Preview");
        g.link(port(c, Dir::Out, 0), port(info, Dir::In, 0), &compat)
            .unwrap();
        g.link(port(c, Dir::Out, 0), port(prev, Dir::In, 0), &compat)
            .unwrap();
        let mut ev = Evaluator::new();
        ev.run(&g, &reg);
        assert_eq!(ev.output(info, 0).and_then(Value::int), Some(64));
        assert_eq!(ev.output(info, 1).and_then(Value::int), Some(32));
        assert_eq!(ev.output(info, 2).and_then(Value::float), Some(2.0));
        let img = ev.output(c, 0).and_then(Value::image).unwrap();
        // the center is filled (white), the corner is background (transparent)
        let at = |x: u32, y: u32| img.rgba[((y * img.width + x) * 4) as usize + 3];
        assert_eq!(at(32, 16), 255);
        assert_eq!(at(0, 0), 0);
        // the preview node shows what reaches it
        assert!(ev.sync_previews(&mut g, &reg));
        match &g.node(prev).unwrap().fields[0] {
            Field::Image(i) => assert_eq!((i.width, i.height), (64, 32)),
            _ => unreachable!(),
        }
        assert!(
            !ev.sync_previews(&mut g, &reg),
            "nothing changed the second time"
        );
    }

    #[test]
    fn linear_gradient_runs_from_color_a_to_color_b() {
        let reg = Registry::with_std();
        let mut g = Graph::new();
        let n = add(&mut g, &reg, "Gradient");
        g.node_mut(n).unwrap().inputs[0].value = Some(64.0);
        g.node_mut(n).unwrap().inputs[1].value = Some(8.0);
        let mut ev = Evaluator::new();
        ev.run(&g, &reg);
        let img = ev.output(n, 0).and_then(Value::image).unwrap();
        let r = |x: u32| img.rgba[(x * 4) as usize];
        assert!(
            r(0) < 10 && r(63) > 245 && r(32) > 100 && r(32) < 160,
            "{} {} {}",
            r(0),
            r(32),
            r(63)
        );
    }

    #[test]
    fn the_catalog_lists_every_definition_with_its_category() {
        let reg = Registry::with_std();
        let cat = reg.catalog();
        assert_eq!(cat.entries().len(), reg.defs.len());
        let cats = cat.categories();
        for want in ["Input", "Math", "Utility", "Shape", "Texture"] {
            assert!(cats.iter().any(|c| c == want), "{want}");
        }
        // searching builds a node of the right kind
        let i = cat.search("circle")[0];
        let spec = cat.build(i).unwrap();
        let mut g = Graph::new();
        let id = g.add(spec);
        assert_eq!(reg.def(g.node(id).unwrap().kind).unwrap().name, "Circle");
    }

    #[test]
    fn equal_pictures_share_an_id_and_changed_ones_do_not() {
        let a = make_image(2, 1, vec![1; 8]);
        let b = make_image(2, 1, vec![1; 8]);
        let c = make_image(2, 1, vec![2; 8]);
        assert_eq!(a.id, b.id);
        assert_ne!(a.id, c.id);
    }

    /// Adds 1 and counts how often it ran.
    struct Plus1(Rc<std::cell::Cell<u32>>, bool);
    impl NodeImpl for Plus1 {
        fn name(&self) -> String {
            "Plus1".into()
        }
        fn category(&self) -> String {
            "Test".into()
        }
        fn inputs(&self) -> Vec<PortDef> {
            vec![PortDef::new("In", DataType::Float).value(0.0, (-5.0, 5.0))]
        }
        fn outputs(&self) -> Vec<PortDef> {
            vec![PortDef::new("Out", DataType::Float)]
        }
        fn manual(&self) -> bool {
            self.1
        }
        fn eval(&self, cx: &mut Ctx) -> Result<(), String> {
            self.0.set(self.0.get() + 1);
            let v = cx.float(0) + 1.0;
            cx.set(0, Value::Float(v));
            Ok(())
        }
    }

    #[test]
    fn a_node_impl_registers_like_a_hand_built_definition() {
        let runs = Rc::new(std::cell::Cell::new(0));
        let reg = Registry::new().register(Plus1(runs.clone(), false));
        assert_eq!(reg.def(0).unwrap().category, "Test");
        let mut g = Graph::new();
        let n = g.add(reg.spec(0).unwrap());
        let mut ev = Evaluator::new();
        ev.run(&g, &reg);
        assert_eq!(ev.output(n, 0).and_then(Value::float), Some(1.0));
        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn a_manual_node_waits_for_its_button_and_says_it_is_stale() {
        let runs = Rc::new(std::cell::Cell::new(0));
        let reg = Registry::new()
            .register(Plus1(runs.clone(), true))
            .register(Plus1(runs.clone(), false));
        let mut g = Graph::new();
        let n = g.add(reg.spec(0).unwrap());
        // the definition gave it a Run button
        assert!(matches!(
            g.node(n).unwrap().fields.last(),
            Some(Field::Button { label }) if label == "Run"
        ));
        let down = g.add(reg.spec(1).unwrap());
        g.link(port(n, Dir::Out, 0), port(down, Dir::In, 0), &compat)
            .unwrap();
        let mut ev = Evaluator::new();
        ev.run(&g, &reg);
        // nothing ran, the node is waiting
        assert!(ev.is_stale(n));
        assert_eq!(ev.output(n, 0).and_then(Value::float), None);
        // changing an input does not run it either
        g.node_mut(n).unwrap().inputs[0].value = Some(2.0);
        ev.apply(&Event::Value {
            node: n,
            index: 0,
            value: 2.0,
        });
        assert!(ev.run(&g, &reg).is_empty());
        // (only the downstream node has run, once, when it was added)
        assert_eq!(runs.get(), 1);
        // the button does, and what is downstream follows
        ev.apply(&Event::Button { node: n, index: 0 });
        let ran = ev.run(&g, &reg);
        assert_eq!(ran, [n, down]);
        assert!(!ev.is_stale(n));
        assert_eq!(ev.output(n, 0).and_then(Value::float), Some(3.0));
        // a later change makes it stale again but keeps the old result
        g.node_mut(n).unwrap().inputs[0].value = Some(4.0);
        ev.apply(&Event::Value {
            node: n,
            index: 0,
            value: 4.0,
        });
        assert!(ev.run(&g, &reg).is_empty());
        assert!(ev.is_stale(n));
        assert_eq!(ev.output(n, 0).and_then(Value::float), Some(3.0));
    }

    #[test]
    fn thumbnails_shrink_to_the_cap_and_keep_the_aspect() {
        let big = make_image(1000, 500, vec![200; 1000 * 500 * 4]);
        let t = thumbnail(&big, 256);
        assert_eq!((t.width, t.height), (256, 128));
        assert_eq!(t.rgba.len(), 256 * 128 * 4);
        assert!(t.rgba.iter().all(|b| *b == 200));
        assert_ne!(t.id, big.id);
        assert_eq!(thumbnail(&big, 256).id, t.id);
        // a small picture is not copied
        let small = make_image(10, 10, vec![0; 400]);
        assert_eq!(thumbnail(&small, 256).id, small.id);
        // transparent pixels do not darken their neighbours
        let mut px = vec![0u8; 4 * 4 * 4];
        px[0..4].copy_from_slice(&[255, 0, 0, 255]);
        let img = make_image(4, 4, px);
        let t = thumbnail(&img, 2);
        assert_eq!(&t.rgba[0..3], &[255, 0, 0]);
    }

    #[test]
    fn shapes_show_a_thumbnail_but_pass_the_full_image() {
        let reg = Registry::with_std();
        let mut g = Graph::new();
        let r = add(&mut g, &reg, "Rectangle");
        g.node_mut(r).unwrap().inputs[0].value = Some(1024.0);
        g.node_mut(r).unwrap().inputs[1].value = Some(512.0);
        let mut ev = Evaluator::new();
        ev.run(&g, &reg);
        assert!(ev.sync_previews(&mut g, &reg));
        let full = ev.output(r, 0).unwrap().image().unwrap().clone();
        assert_eq!((full.width, full.height), (1024, 512));
        let Some(Field::Image(t)) = g.node(r).unwrap().fields.last() else {
            panic!("no thumbnail field")
        };
        assert_eq!((t.width, t.height), (256, 128));
        // nothing new to show the second time
        assert!(!ev.sync_previews(&mut g, &reg));
    }

    #[test]
    fn integer_inputs_are_whole_number_bars() {
        let reg = Registry::with_std();
        let mut g = Graph::new();
        let r = add(&mut g, &reg, "Rectangle");
        let n = g.node(r).unwrap();
        assert!(n.inputs[0].int && n.inputs[1].int);
        assert!(!n.inputs[2].int);
    }

    #[test]
    fn a_group_computes_through_its_interface_and_only_when_its_inputs_change() {
        let reg = Registry::with_std();
        let mut g = Graph::new();
        let a = add(&mut g, &reg, "Float");
        let m = add(&mut g, &reg, "Math");
        let c = add(&mut g, &reg, "Clamp");
        g.node_mut(a).unwrap().fields[0] = Field::number("Value", 2.0, -100.0, 100.0);
        g.node_mut(m).unwrap().inputs[1].value = Some(3.0);
        g.link(port(a, Dir::Out, 0), port(m, Dir::In, 0), &compat)
            .unwrap();
        g.link(port(m, Dir::Out, 0), port(c, Dir::In, 0), &compat)
            .unwrap();
        g.node_mut(c).unwrap().inputs[2].value = Some(100.0);
        let mut ev = Evaluator::new();
        ev.run(&g, &reg);
        assert_eq!(ev.output(c, 0).and_then(Value::float), Some(5.0));
        // wrap Math in a group: the result must not change
        let grp = g.group(&[m]).unwrap();
        ev.apply(&Event::Grouped {
            group: grp,
            nodes: vec![m],
        });
        ev.run(&g, &reg);
        assert_eq!(ev.output(c, 0).and_then(Value::float), Some(5.0));
        assert!(ev.group(grp).is_some());
        // change the outside source: the group's inside recomputes with the new input
        g.node_mut(a).unwrap().fields[0] = Field::number("Value", 4.0, -100.0, 100.0);
        ev.apply(&Event::Number {
            node: a,
            index: 0,
            value: 4.0,
        });
        ev.run(&g, &reg);
        assert_eq!(ev.output(c, 0).and_then(Value::float), Some(7.0));
        // a change inside, reported with the path, recomputes the group too
        let Some(Role::Group(inner)) = g.node_mut(grp).map(|n| &mut n.role) else {
            panic!()
        };
        let math = inner
            .nodes()
            .find(|n| n.title == "Math")
            .map(|n| n.id)
            .unwrap();
        inner.node_mut(math).unwrap().inputs[1].value = Some(10.0);
        ev.apply_at(
            &[grp],
            &Event::Value {
                node: math,
                index: 1,
                value: 10.0,
            },
        );
        ev.run(&g, &reg);
        assert_eq!(ev.output(c, 0).and_then(Value::float), Some(14.0));
    }

    #[test]
    fn an_error_inside_a_group_shows_on_the_group() {
        let reg = Registry::with_std();
        let mut g = Graph::new();
        let info = add(&mut g, &reg, "Image Info");
        let grp = g.group(&[info]).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&g, &reg);
        assert_eq!(ev.error(grp), Some("Image Info: no image"));
    }
}
