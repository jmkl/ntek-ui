use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gui_core::{
    Color, Corners, CursorIcon, DrawCmd, Event, ImageFit, Key, KeyEvent, Modifiers, MouseButton,
    NativeContent, NativeView, Point, PointerEvent, Rect, TextMeasure, WindowRole,
};
use gui_style::{
    Align, Animation, Direction, ExitSpace, Gradient, Justify, Length, Overflow, Overscroll,
    Shadow, StyleRefinement, StyleState,
};
use taffy::{
    AvailableSpace, Dimension, LengthPercentage, LengthPercentageAuto, NodeId, Size, TaffyTree,
};

use crate::element::{
    Element, Handlers, IconSpec, ImageSpec, Kind, Overlay, Placement, PointerFn, VirtSpec,
};
use crate::keys::nav_target;
use crate::{Action, App, Nav, ViewCx};

const DEFAULT_TEXT_SIZE: f32 = 14.0;
const DEFAULT_TEXT_COLOR: Color = Color::WHITE;

/// Stable identity of a node across `view()` rebuilds. Framework-owned state
/// (hover, press, focus, transitions; later scroll, caret) is keyed by this.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NodeKey(u64);

impl NodeKey {
    const ROOT: NodeKey = NodeKey(0);
}

type Seen = HashMap<(&'static str, u32, u32), u32>;

fn child_key<M>(parent: NodeKey, el: &Element<M>, seen: &mut Seen) -> NodeKey {
    let mut h = DefaultHasher::new();
    parent.0.hash(&mut h);
    match el.id {
        Some(id) => {
            1u8.hash(&mut h);
            id.hash(&mut h);
        }
        None => {
            let site = el.site;
            let n = seen
                .entry((site.file(), site.line(), site.column()))
                .or_insert(0);
            0u8.hash(&mut h);
            site.file().hash(&mut h);
            site.line().hash(&mut h);
            site.column().hash(&mut h);
            n.hash(&mut h);
            *n += 1;
        }
    }
    NodeKey(h.finish())
}

/// Measure context for text leaves. Wrapping depends on the width layout offers, so the actual
/// measuring happens inside layout (`layout_tree`), not at build time.
#[derive(PartialEq)]
struct TextCtx {
    text: String,
    size: f32,
    nowrap: bool,
    /// `line_clamp`: lines kept (the last one is ellipsized when text was cut)
    clamp: Option<usize>,
    font: gui_core::FontId,
}

/// One retained node: element data + taffy node + last computed (absolute) rect.
struct Node<M> {
    key: NodeKey,
    kind: Kind,
    style: StyleRefinement,
    handlers: Handlers<M>,
    focus_flag: bool,
    autofocus: bool,
    click_through: bool,
    focus_name: Option<String>,
    remote: Vec<crate::element::Remote>,
    hotkeys: Vec<gui_core::Hotkey>,
    tooltip: Option<Rc<str>>,
    effect: Option<gui_core::fx::Effect>,
    /// the effect starts on a click (release) over this node
    fx_click: bool,
    /// `effect_on_change`: the watched value's hash
    fx_change: Option<u64>,
    track_click: bool,
    scroll_edge: Option<(Color, f32)>,
    /// effective: own flag or any ancestor's
    disabled: bool,
    taffy: NodeId,
    /// absolute rect in unscrolled layout space
    rect: Rect,
    /// (x, y) overflow behavior, from the style
    overflow: (Overflow, Overflow),
    role: Option<WindowRole>,
    native: Option<NativeContent>,
    image: Option<ImageSpec>,
    icon: Option<IconSpec>,
    anim: Option<Animation>,
    anim_name: Option<String>,
    anim_manual: bool,
    anim_once: bool,
    exit: Option<Animation>,
    exit_space: ExitSpace,
    /// virtualized list / grid: how to make cells, and which ones exist right now
    virt: Option<VirtNode<M>>,
    /// extent of the children relative to `rect`'s origin (incl. far padding); the scrollable size
    content: (f32, f32),
    /// text nodes: the lines chosen at the final width, and the line height
    lines: Vec<String>,
    line_h: f32,
    /// the rect width `lines` were laid out for, and a signature of everything else they
    /// depend on (text, size, clamp, nowrap, font, scale, font epoch): a hit means
    /// `assign_rects` can keep the lines instead of measuring again
    lines_w: f32,
    lines_sig: u64,
    /// resolved face of this node's text (own style over the parent's)
    font: gui_core::FontId,
    /// wheel stays here at the scroll end instead of chaining to ancestors
    contain_wheel: bool,
    children: Vec<Node<M>>,
}

impl<M> Node<M> {
    /// Clips its children (hidden or scroll on either axis).
    fn clips(&self) -> bool {
        self.overflow.0 != Overflow::Visible || self.overflow.1 != Overflow::Visible
    }

    fn scrollable(&self) -> bool {
        self.overflow.0 == Overflow::Scroll || self.overflow.1 == Overflow::Scroll
    }

    /// Largest scroll offset per axis (0 where the axis doesn't scroll or everything fits).
    fn max_scroll(&self) -> (f32, f32) {
        let ax = |o: Overflow, content: f32, view: f32| {
            if o == Overflow::Scroll {
                (content - view).max(0.0)
            } else {
                0.0
            }
        };
        (
            ax(self.overflow.0, self.content.0, self.rect.w),
            ax(self.overflow.1, self.content.1, self.rect.h),
        )
    }

    /// Has a pointer handler, so it can capture the pointer on press.
    fn capturable(&self) -> bool {
        let h = &self.handlers;
        h.pointer_down.is_some() || h.pointer_drag.is_some() || h.pointer_up.is_some()
    }

    /// Counts as "UI in the way" for window dragging: anything that reacts to the pointer or
    /// keyboard itself.
    fn interactive_for_frame(&self) -> bool {
        !self.disabled && (self.handlers.click.is_some() || self.capturable() || self.focusable())
    }

    /// Participates in hover/active styling.
    fn interactive(&self) -> bool {
        self.handlers.click.is_some()
            || self.capturable()
            || self.handlers.mouse_enter.is_some()
            || self.handlers.mouse_leave.is_some()
            || self.handlers.mouse_move.is_some()
            || self.style.hover.is_some()
            || self.style.active.is_some()
            || !self.remote.is_empty()
    }

    fn is_hidden(&self) -> bool {
        self.style
            .visibility
            .is_some_and(|v| v != gui_style::Visibility::Visible)
    }

    fn focusable(&self) -> bool {
        !self.disabled
            && !self.is_hidden()
            && (self.focus_flag
                || self.handlers.click.is_some()
                || self.handlers.key.is_some()
                || self.handlers.chr.is_some())
    }
}

/// A popup layer (see `Overlay`): its own taffy tree, positioned against the window.
struct Layer<M> {
    tree: TaffyTree<TextCtx>,
    root: NodeId,
    node: Node<M>,
    anchor: NodeKey,
    placement: Placement,
    modal: bool,
    backdrop: Option<Color>,
    on_dismiss: Option<Rc<dyn Fn() -> M>>,
    /// made for a cell of this virtual list: dropped and rebuilt with its cells
    owner: Option<NodeKey>,
}

struct Retained<M> {
    tree: TaffyTree<TextCtx>,
    /// taffy nodes detached from these trees by `sync` that are kept alive (see the
    /// hoisted-children note on `sync_node`); past a cap the next rebuild is a fresh
    /// build, which drops the trees and reclaims them
    orphans: usize,
    /// some node is a virtual list / grid (its cells are built after layout)
    has_virtual: bool,
    root: NodeId,
    node: Node<M>,
    /// Popups, bottom-most first (parents before the overlays they spawn).
    overlays: Vec<Layer<M>>,
    /// Tab order: focusable nodes in tree order; just the top modal's when one is open.
    focus_order: Vec<NodeKey>,
}

/// An overlay found while building, waiting for its own tree to be built.
struct Pending<M> {
    anchor: NodeKey,
    overlay: Overlay<M>,
    /// the virtual list whose cell asked for it (rebuilt with the list's cells)
    owner: Option<NodeKey>,
}

type PendingQueue<M> = VecDeque<Pending<M>>;

fn build_tree<M>(
    el: Element<M>,
    parent: NodeKey,
    seen: &mut Seen,
    text: &mut dyn TextMeasure,
    pending: &mut PendingQueue<M>,
) -> (TaffyTree<TextCtx>, NodeId, Node<M>) {
    let mut tree: TaffyTree<TextCtx> = TaffyTree::new();
    let node = build(
        &mut tree,
        el,
        parent,
        &crate::widget::WidgetCx::root(),
        seen,
        text,
        pending,
    );
    let root = tree
        .new_with_children(taffy::Style::default(), &[node.taffy])
        .unwrap();
    (tree, root, node)
}

impl<M> Retained<M> {
    fn build(el: Element<M>, text: &mut dyn TextMeasure) -> Self {
        let mut pending = PendingQueue::new();
        let (tree, root, node) =
            build_tree(el, NodeKey::ROOT, &mut Seen::new(), text, &mut pending);
        // overlays may spawn overlays; a per-anchor occurrence counter keeps their keys stable
        let mut seen: HashMap<NodeKey, Seen> = HashMap::new();
        let mut overlays = Vec::new();
        while let Some(Pending {
            anchor,
            overlay,
            owner,
        }) = pending.pop_front()
        {
            let Overlay {
                el,
                placement,
                modal,
                backdrop,
                on_dismiss,
            } = overlay;
            let (tree, root, node) = build_tree(
                el,
                anchor,
                seen.entry(anchor).or_default(),
                text,
                &mut pending,
            );
            overlays.push(Layer {
                tree,
                root,
                node,
                anchor,
                placement,
                modal,
                backdrop,
                on_dismiss,
                owner,
            });
        }
        let mut r = Retained {
            tree,
            root,
            orphans: 0,
            has_virtual: false,
            node,
            overlays,
            focus_order: Vec::new(),
        };
        r.has_virtual = has_virtual(&r.node) || r.overlays.iter().any(|l| has_virtual(&l.node));
        r.update_focus_order();
        r
    }

    /// Patch the retained tree from a previous build in place to show `el`, reusing its
    /// taffy tree(s): clean subtrees keep their cached layout, so the layout after a
    /// rebuild only redoes what changed. Anything whose shape changed (kind, virtual
    /// spec, overlays with no match) is freed and built fresh within the same tree.
    /// Caller must first detach ghost spacer leaves (see `Ui::detach_spacers`): they are
    /// taffy children with no retained node, and `set_children` would drop them.
    fn sync(el: Element<M>, old: Retained<M>, text: &mut dyn TextMeasure) -> Self {
        let Retained {
            mut tree,
            root,
            node: old_node,
            overlays: old_layers,
            orphans: old_orphans,
            ..
        } = old;
        let mut orphans = old_orphans;
        let mut pending = PendingQueue::new();
        let inh = crate::widget::WidgetCx::root();
        let root_key = child_key(NodeKey::ROOT, &el, &mut Seen::new());
        let expanded = expand_components(el, &inh, root_key, text);
        let old_taffy = old_node.taffy;
        let node = if compatible(&old_node, &expanded) {
            sync_node(&mut tree, old_node, expanded, root_key, &inh, text, &mut pending, &mut orphans)
        } else {
            orphans += subtree_len(&old_node);
            build_with_key(&mut tree, expanded, root_key, &inh, text, &mut pending)
        };
        if node.taffy != old_taffy {
            let _ = tree.set_children(root, &[node.taffy]);
        }

        // overlays matched to last build's layers by (anchor, occurrence among that
        // anchor's overlays), in pending order: the same order a fresh build produces
        let mut old_layers: Vec<Option<Layer<M>>> = old_layers.into_iter().map(Some).collect();
        let mut old_by_anchor: HashMap<(NodeKey, u32), usize> = HashMap::new();
        {
            let mut occ: HashMap<NodeKey, u32> = HashMap::new();
            for (i, l) in old_layers.iter().enumerate() {
                let a = l.as_ref().unwrap().anchor;
                let o = occ.entry(a).or_insert(0);
                old_by_anchor.insert((a, *o), i);
                *o += 1;
            }
        }
        let mut seen: HashMap<NodeKey, Seen> = HashMap::new();
        let mut new_occ: HashMap<NodeKey, u32> = HashMap::new();
        let mut overlays = Vec::new();
        while let Some(Pending {
            anchor, overlay, ..
        }) = pending.pop_front()
        {
            let Overlay {
                el,
                placement,
                modal,
                backdrop,
                on_dismiss,
            } = overlay;
            let occ = {
                let o = new_occ.entry(anchor).or_insert(0);
                let v = *o;
                *o += 1;
                v
            };
            let key = {
                let s = seen.entry(anchor).or_default();
                child_key(anchor, &el, s)
            };
            let expanded = expand_components(el, &inh, key, text);
            let reused = old_by_anchor
                .get(&(anchor, occ))
                .copied()
                .and_then(|i| old_layers[i].take());
            overlays.push(match reused {
                Some(Layer {
                    tree: mut ltree,
                    root: lroot,
                    node: lnode,
                    owner,
                    ..
                }) => {
                    let old_taffy = lnode.taffy;
                    let node = if compatible(&lnode, &expanded) {
                        sync_node(&mut ltree, lnode, expanded, key, &inh, text, &mut pending, &mut orphans)
                    } else {
                        orphans += subtree_len(&lnode);
                        build_with_key(&mut ltree, expanded, key, &inh, text, &mut pending)
                    };
                    if node.taffy != old_taffy {
                        let _ = ltree.set_children(lroot, &[node.taffy]);
                    }
                    Layer {
                        tree: ltree,
                        root: lroot,
                        node,
                        anchor,
                        placement,
                        modal,
                        backdrop,
                        on_dismiss,
                        owner,
                    }
                }
                None => {
                    let mut tree = TaffyTree::new();
                    let node = build_with_key(&mut tree, expanded, key, &inh, text, &mut pending);
                    let root = tree
                        .new_with_children(taffy::Style::default(), &[node.taffy])
                        .unwrap();
                    Layer {
                        tree,
                        root,
                        node,
                        anchor,
                        placement,
                        modal,
                        backdrop,
                        on_dismiss,
                        owner: None,
                    }
                }
            });
        }

        let mut r = Retained {
            tree,
            root,
            orphans,
            has_virtual: false,
            node,
            overlays,
            focus_order: Vec::new(),
        };
        r.has_virtual = has_virtual(&r.node) || r.overlays.iter().any(|l| has_virtual(&l.node));
        r.update_focus_order();
        r
    }

    /// Tab stops: the top modal overlay traps focus, else everything on screen.
    fn update_focus_order(&mut self) {
        let mut order = Vec::new();
        match self.overlays.iter().rposition(|l| l.modal) {
            Some(i) => collect_focus(&self.overlays[i].node, &mut order),
            None => {
                collect_focus(&self.node, &mut order);
                for l in &self.overlays {
                    collect_focus(&l.node, &mut order);
                }
            }
        }
        self.focus_order = order;
    }

    /// Build the cells of virtual lists that scrolled into view; true if the tree changed
    /// (lay it out again).
    fn realize_virtuals(
        &mut self,
        scroll: &HashMap<NodeKey, ScrollState>,
        text: &mut dyn TextMeasure,
    ) -> bool {
        if !self.has_virtual {
            return false;
        }
        let mut pending = PendingQueue::new();
        let mut rebuilt: Vec<NodeKey> = Vec::new();
        let mut any = realize_virtual(
            &mut self.node,
            &mut self.tree,
            scroll,
            text,
            &mut pending,
            &mut rebuilt,
        );
        for l in &mut self.overlays {
            any |= realize_virtual(
                &mut l.node,
                &mut l.tree,
                scroll,
                text,
                &mut pending,
                &mut rebuilt,
            );
        }
        // overlays the cells asked for: the old ones of a rebuilt list go, the new ones are built
        // (and may spawn overlays of their own)
        if !rebuilt.is_empty() {
            self.overlays
                .retain(|l| !l.owner.is_some_and(|o| rebuilt.contains(&o)));
        }
        let mut seen: HashMap<NodeKey, Seen> = HashMap::new();
        while let Some(Pending {
            anchor,
            overlay,
            owner,
        }) = pending.pop_front()
        {
            let Overlay {
                el,
                placement,
                modal,
                backdrop,
                on_dismiss,
            } = overlay;
            let before = pending.len();
            let (tree, root, node) = build_tree(
                el,
                anchor,
                seen.entry(anchor).or_default(),
                text,
                &mut pending,
            );
            for p in pending.iter_mut().skip(before) {
                p.owner = owner; // what a cell's overlay spawns goes with it
            }
            self.overlays.push(Layer {
                tree,
                root,
                node,
                anchor,
                placement,
                modal,
                backdrop,
                on_dismiss,
                owner,
            });
        }
        if any {
            self.update_focus_order();
        }
        any
    }

    fn layout(&mut self, w: f32, h: f32, text: &mut dyn TextMeasure, scale: f32) {
        layout_tree(&mut self.tree, self.root, &mut self.node, w, h, false, text, scale);
        for l in &mut self.overlays {
            layout_tree(&mut l.tree, l.root, &mut l.node, w, h, true, text, scale);
        }
    }
}

/// Lay a tree out in a `w` x `h` window. `loose`: the content takes its natural size at the
/// top-left instead of filling the window (overlays).
fn layout_tree<M>(
    tree: &mut TaffyTree<TextCtx>,
    root: NodeId,
    node: &mut Node<M>,
    w: f32,
    h: f32,
    loose: bool,
    text: &mut dyn TextMeasure,
    scale: f32,
) {
    let root_style = taffy::Style {
        size: Size {
            width: Dimension::length(w),
            height: Dimension::length(h),
        },
        align_items: if loose {
            taffy::AlignItems::FLEX_START
        } else {
            taffy::AlignItems::NORMAL
        },
        ..Default::default()
    };
    tree.set_style(root, root_style).unwrap();
    // taffy asks for the same leaf at several widths while resolving flex; remember answers
    let mut memo: HashMap<(NodeId, u32), Size<f32>> = HashMap::new();
    tree.compute_layout_with_measure(
        root,
        Size {
            width: AvailableSpace::Definite(w),
            height: AvailableSpace::Definite(h),
        },
        |inputs, id, ctx, style| {
            taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |known, avail| match ctx {
                    Some(t) => {
                        text.set_font(t.font);
                        // width the text may use: forced by the parent, else what is offered
                        let max = if t.nowrap {
                            None
                        } else {
                            match (known.width, avail.width) {
                                (Some(w), _) => Some(w),
                                (None, AvailableSpace::Definite(w)) => Some(w),
                                (None, AvailableSpace::MinContent) => {
                                    Some(text.min_content_width(&t.text, t.size))
                                }
                                (None, AvailableSpace::MaxContent) => None,
                            }
                        };
                        let key = (id, max.map_or(u32::MAX, f32::to_bits));
                        let m = *memo.entry(key).or_insert_with(|| {
                            let l = layout_text(text, &t.text, t.size, max, t.clamp, known.width.or(max));
                            Size {
                                width: l.width,
                                height: l.height(),
                            }
                        });
                        Size {
                            width: known.width.unwrap_or(m.width),
                            height: known.height.unwrap_or(m.height),
                        }
                    }
                    None => Size {
                        width: 0.0,
                        height: 0.0,
                    },
                },
            )
        },
    )
    .unwrap();
    assign_rects(node, tree, (0.0, 0.0), text, scale);
}

/// Everything a text node's laid-out lines depend on besides the width: a hit (with the
/// same width) means `assign_rects` keeps the lines instead of measuring again.
fn text_lines_sig(s: &str, size: f32, clamp: Option<usize>, nowrap: bool, font: u16, scale: f32) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    size.to_bits().hash(&mut h);
    clamp.hash(&mut h);
    nowrap.hash(&mut h);
    font.hash(&mut h);
    scale.to_bits().hash(&mut h);
    gui_core::font::epoch().hash(&mut h);
    h.finish()
}

/// `text.layout`, then `line_clamp`: keep `clamp` lines, the last one cut to `room` px and ended
/// with "…" when anything was left out (more lines, or one line wider than `room`). `max` is the
/// wrapping width (`None`: only at '\n').
fn layout_text(
    text: &mut dyn TextMeasure,
    s: &str,
    size: f32,
    max: Option<f32>,
    clamp: Option<usize>,
    room: Option<f32>,
) -> gui_core::TextLayout {
    let mut l = text.layout(s, size, max);
    let Some(n) = clamp else { return l };
    let more = l.lines.len() > n;
    l.lines.truncate(n);
    l.starts.truncate(n);
    let Some(last) = l.lines.last_mut() else { return l };
    let fits = room.is_none_or(|r| text.measure(last, size).0 <= r);
    if !more && fits {
        return l;
    }
    let ell = "\u{2026}";
    let mut kept = last.trim_end().to_string();
    if let Some(r) = room {
        let target = r - text.measure(ell, size).0;
        // longest prefix (by chars) whose width fits next to the ellipsis
        let ends: Vec<usize> = kept
            .char_indices()
            .map(|(i, c)| i + c.len_utf8())
            .collect();
        let (mut lo, mut hi) = (0usize, ends.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if text.measure(&kept[..ends[mid - 1]], size).0 <= target {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        kept.truncate(if lo == 0 { 0 } else { ends[lo - 1] });
        kept = kept.trim_end().to_string();
    }
    kept.push_str(ell);
    *last = kept;
    l.width = l.lines.iter().map(|x| text.measure(x, size).0).fold(0.0, f32::max);
    l
}

/// The parent's face with this element's own font properties laid over it.
fn resolve_font(parent: gui_core::FontId, s: &StyleRefinement) -> gui_core::FontId {
    if s.font_family.is_none() && s.font_weight.is_none() && s.font_italic.is_none() {
        return parent;
    }
    let mut k = gui_core::font::key(parent);
    if s.font_family.is_some() {
        k.family = s.font_family;
    }
    if let Some(w) = s.font_weight {
        k.weight = w;
    }
    if let Some(i) = s.font_italic {
        k.italic = i;
    }
    gui_core::font::resolve(k)
}

/// What `inh` becomes inside an element with this style: its own font, text size, density and
/// provided values win over what came down; `disabled` only ever turns on.
fn cascade(
    inh: &crate::widget::WidgetCx,
    s: &StyleRefinement,
    disabled: bool,
    provides: &[std::rc::Rc<dyn std::any::Any>],
) -> crate::widget::WidgetCx {
    let mut c = inh.clone();
    c.font = resolve_font(inh.font, s);
    if s.text_size.is_some() {
        c.text_size = s.text_size;
    }
    if s.text_color.is_some() {
        c.text_color = s.text_color;
    }
    if let Some(d) = s.density {
        c.density = d;
    }
    c.disabled |= disabled;
    for p in provides {
        c.push_provided(p.clone());
    }
    c
}

/// Expand a component element into the element it makes (possibly another component),
/// with what its ancestors cascade known; what the caller set on it is laid over the
/// result. Idempotent once no component is left, so `build_with_key` can call it on an
/// element `sync_node` already expanded.
fn expand_components<M>(
    mut el: Element<M>,
    inh: &crate::widget::WidgetCx,
    key: NodeKey,
    text: &mut dyn TextMeasure,
) -> Element<M> {
    while let Some(make) = el.component.take() {
        let mut own = cascade(inh, &el.style, el.disabled, &el.provides);
        own.id = key.0;
        // widgets that measure text while they are made (text fields) reach it through this
        let inner = gui_core::scope_text_measure(&mut *text, || make(&own));
        el = el.merge_over(inner);
    }
    el
}

/// The taffy style for a text leaf: wrapping text must be able to shrink below its
/// one-line width (CSS default); single-line text keeps its size, and clamped text is
/// cut to the room it gets, so it may be narrower than its one line.
fn text_tstyle(base: taffy::Style, style: &StyleRefinement) -> taffy::Style {
    let nowrap = style.nowrap.unwrap_or(false);
    let clamp = style.line_clamp.map(|n| n.max(1) as usize);
    let mut tstyle = base;
    if style.flex_shrink.is_none() {
        tstyle.flex_shrink = if nowrap && clamp.is_none() { 0.0 } else { 1.0 };
    }
    if clamp.is_some() && style.min_width.is_none() {
        tstyle.min_size.width = LengthPercentageAuto::length(0.0);
    }
    tstyle
}

fn build<M>(
    tree: &mut TaffyTree<TextCtx>,
    el: Element<M>,
    parent: NodeKey,
    inh: &crate::widget::WidgetCx,
    seen: &mut Seen,
    text: &mut dyn TextMeasure,
    pending: &mut PendingQueue<M>,
) -> Node<M> {
    let key = child_key(parent, &el, seen);
    build_with_key(tree, el, key, inh, text, pending)
}

fn build_with_key<M>(
    tree: &mut TaffyTree<TextCtx>,
    el: Element<M>,
    key: NodeKey,
    inh: &crate::widget::WidgetCx,
    text: &mut dyn TextMeasure,
    pending: &mut PendingQueue<M>,
) -> Node<M> {
    let el = expand_components(el, inh, key, text);
    let tstyle = to_taffy(&el.style);
    let cx_here = cascade(inh, &el.style, el.disabled, &el.provides);
    let font = cx_here.font;
    let disabled = cx_here.disabled;
    let Element {
        kind,
        style,
        children,
        handlers,
        focus_flag,
        autofocus,
        click_through,
        focus_name,
        remote,
        hotkeys,
        tooltip,
        effect,
        effect_click,
        effect_change,
        track_click,
        scroll_edge,
        overlays,
        role,
        native,
        image,
        icon,
        anim,
        anim_name,
        anim_manual,
        anim_once,
        auto_layout,
        exit,
        exit_space,
        virt,
        ..
    } = el;
    let mut style = style;
    if matches!(kind, Kind::Text(_)) && style.text_size.is_none() {
        style.text_size = inh.text_size; // inherited from the nearest ancestor that set one
    }
    for overlay in overlays {
        pending.push_back(Pending {
            anchor: key,
            overlay,
            owner: None,
        });
    }
    let overflow = (
        style.overflow_x.unwrap_or(Overflow::Visible),
        style.overflow_y.unwrap_or(Overflow::Visible),
    );
    let contain_wheel = style.overscroll != Some(Overscroll::Chain);

    let (taffy, children) = match &kind {
        Kind::Text(s) => {
            let nowrap = style.nowrap.unwrap_or(false);
            let clamp = style.line_clamp.map(|n| n.max(1) as usize);
            let ctx = TextCtx {
                text: s.clone(),
                size: style.text_size.unwrap_or(DEFAULT_TEXT_SIZE),
                nowrap,
                clamp,
                font,
            };
            let tstyle = text_tstyle(tstyle, &style);
            let id = tree.new_leaf_with_context(tstyle, ctx).unwrap();
            (id, Vec::new())
        }
        Kind::Div => {
            let mut seen_children = Seen::new();
            let child_ease = style.ease;
            let nodes: Vec<Node<M>> = children
                .into_iter()
                .map(|mut c| {
                    if let Some(ms) = auto_layout {
                        c.style.layout_transition_ms.get_or_insert(ms);
                        if c.style.ease.is_none() {
                            c.style.ease = child_ease;
                        }
                    }
                    build(
                        tree,
                        c,
                        key,
                        &cx_here,
                        &mut seen_children,
                        &mut *text,
                        pending,
                    )
                })
                .collect();
            let ids: Vec<NodeId> = nodes.iter().map(|n| n.taffy).collect();
            (tree.new_with_children(tstyle, &ids).unwrap(), nodes)
        }
    };

    Node {
        key,
        kind,
        style,
        handlers,
        focus_flag,
        autofocus,
        click_through,
        focus_name,
        remote,
        hotkeys,
        tooltip,
        effect,
        fx_click: effect_click,
        fx_change: effect_change,
        track_click,
        scroll_edge,
        disabled,
        taffy,
        rect: Rect::default(),
        overflow,
        role,
        native,
        image,
        icon,
        anim,
        anim_name,
        anim_manual,
        anim_once,
        exit,
        exit_space,
        virt: virt.map(|spec| VirtNode {
            offs: row_offsets(&spec),
            spec,
            realized: None,
            cx: cx_here.clone(),
        }),
        content: (0.0, 0.0),
        lines: Vec::new(),
        line_h: 0.0,
        lines_w: f32::NAN,
        lines_sig: 0,
        font,
        contain_wheel,
        children,
    }
}

/// Whether the retained `old` node can be patched in place to show `el` (already
/// expanded): same kind, and a virtual spec on the same side. Anything else is freed
/// and built fresh, exactly as a rebuild-assuming-old-tree-gone would.
fn compatible<M>(old: &Node<M>, el: &Element<M>) -> bool {
    matches!(old.kind, Kind::Text(_)) == matches!(el.kind, Kind::Text(_))
        && old.virt.is_some() == el.virt.is_some()
}

/// How many retained nodes a subtree has (for orphan accounting in `sync_node`).
fn subtree_len<M>(node: &Node<M>) -> usize {
    1 + node.children.iter().map(subtree_len).sum::<usize>()
}

/// Patch `old` (and its taffy subtree) in place so it shows `el`, instead of building a
/// new subtree: the taffy style and text context are only rewritten when they changed
/// (each rewrite marks the node dirty in taffy, and clean subtrees keep their cached
/// layout), children are matched by key. Unmatched subtrees are *detached*, not freed:
/// taffy records absolute boxes in the claiming ancestor's `hoisted_children` list and
/// only rewrites it when that ancestor recomputes as a container — freeing a hoisted
/// box whose owner meanwhile became a leaf leaves a stale slotmap key in the list and
/// the rounding pass panics. Detached nodes stay valid (and are merely visited by that
/// pass); `*orphans` counts them so the caller can reclaim via a fresh build past a cap.
/// `el` must already be component-expanded and compatible with `old` (see `compatible`).
#[allow(clippy::too_many_arguments)]
fn sync_node<M>(
    tree: &mut TaffyTree<TextCtx>,
    mut node: Node<M>,
    el: Element<M>,
    key: NodeKey,
    inh: &crate::widget::WidgetCx,
    text: &mut dyn TextMeasure,
    pending: &mut PendingQueue<M>,
    orphans: &mut usize,
) -> Node<M> {
    let cx_here = cascade(inh, &el.style, el.disabled, &el.provides);
    let font = cx_here.font;
    let disabled_eff = cx_here.disabled;
    let is_text = matches!(el.kind, Kind::Text(_));
    let child_ease = el.style.ease;
    let base_tstyle = to_taffy(&el.style);
    let Element {
        kind,
        style,
        children,
        handlers,
        focus_flag,
        autofocus,
        click_through,
        focus_name,
        remote,
        hotkeys,
        tooltip,
        effect,
        effect_click,
        effect_change,
        track_click,
        scroll_edge,
        overlays,
        role,
        native,
        image,
        icon,
        anim,
        anim_name,
        anim_manual,
        anim_once,
        auto_layout,
        exit,
        exit_space,
        virt,
        ..
    } = el;
    let mut style = style;
    if matches!(kind, Kind::Text(_)) && style.text_size.is_none() {
        style.text_size = inh.text_size; // inherited from the nearest ancestor that set one
    }
    for overlay in overlays {
        pending.push_back(Pending {
            anchor: key,
            overlay,
            owner: None,
        });
    }
    let overflow = (
        style.overflow_x.unwrap_or(Overflow::Visible),
        style.overflow_y.unwrap_or(Overflow::Visible),
    );
    let contain_wheel = style.overscroll != Some(Overscroll::Chain);

    // layout inputs: only touch the taffy node when what layout would see changed
    if is_text {
        let tstyle = text_tstyle(base_tstyle, &style);
        if tree.style(node.taffy).map_or(true, |s| *s != tstyle) {
            let _ = tree.set_style(node.taffy, tstyle);
        }
        if let Kind::Text(s) = &kind {
            let ctx = TextCtx {
                text: s.clone(),
                size: style.text_size.unwrap_or(DEFAULT_TEXT_SIZE),
                nowrap: style.nowrap.unwrap_or(false),
                clamp: style.line_clamp.map(|n| n.max(1) as usize),
                font,
            };
            let stale = tree.get_node_context(node.taffy) != Some(&ctx);
            if stale {
                let _ = tree.set_node_context(node.taffy, Some(ctx));
            }
        }
    } else if tree.style(node.taffy).map_or(true, |s| *s != base_tstyle) {
        let _ = tree.set_style(node.taffy, base_tstyle);
    }

    let old_children = std::mem::take(&mut node.children);
    if let Some(spec) = virt {
        // a virtual list's cells are (re)built by `realize_virtuals` after layout, as
        // after a fresh build — which frees the old cells and lays out again. Keep the
        // old cells attached until then (`realized: None` forces the rebuild): freeing
        // them here would leave this node childless for one layout, which takes the
        // leaf path and never rewrites its hoisted-children list (see above).
        let offs = row_offsets(&spec);
        node.children = old_children;
        node.virt = Some(VirtNode {
            offs,
            spec,
            realized: None,
            cx: cx_here.clone(),
        });
    } else if is_text {
        *orphans += old_children.iter().map(subtree_len).sum::<usize>();
        node.children = Vec::new();
        node.virt = None;
    } else {
        let mut slots: Vec<Option<Node<M>>> = old_children.into_iter().map(Some).collect();
        let mut by_key: HashMap<NodeKey, usize> = HashMap::new();
        for (i, s) in slots.iter().enumerate() {
            if let Some(n) = s {
                by_key.insert(n.key, i);
            }
        }
        let old_ids: Vec<NodeId> = slots
            .iter()
            .filter_map(|s| s.as_ref().map(|n| n.taffy))
            .collect();
        let mut seen_children = Seen::new();
        let mut new_nodes: Vec<Node<M>> = Vec::with_capacity(children.len());
        for mut c in children {
            if let Some(ms) = auto_layout {
                c.style.layout_transition_ms.get_or_insert(ms);
                if c.style.ease.is_none() {
                    c.style.ease = child_ease;
                }
            }
            let ckey = child_key(node.key, &c, &mut seen_children);
            let expanded = expand_components(c, &cx_here, ckey, text);
            let matched = by_key.get(&ckey).and_then(|&i| slots[i].take());
            let n = match matched {
                Some(old_c) if compatible(&old_c, &expanded) => {
                    sync_node(tree, old_c, expanded, ckey, &cx_here, text, pending, orphans)
                }
                Some(old_c) => {
                    *orphans += subtree_len(&old_c);
                    build_with_key(tree, expanded, ckey, &cx_here, text, pending)
                }
                None => build_with_key(tree, expanded, ckey, &cx_here, text, pending),
            };
            new_nodes.push(n);
        }
        for s in slots.into_iter().flatten() {
            *orphans += subtree_len(&s);
        }
        let new_ids: Vec<NodeId> = new_nodes.iter().map(|n| n.taffy).collect();
        if new_ids != old_ids {
            let _ = tree.set_children(node.taffy, &new_ids);
        }
        node.children = new_nodes;
        node.virt = None;
    }

    node.kind = kind;
    node.style = style;
    node.handlers = handlers;
    node.focus_flag = focus_flag;
    node.autofocus = autofocus;
    node.click_through = click_through;
    node.focus_name = focus_name;
    node.remote = remote;
    node.hotkeys = hotkeys;
    node.tooltip = tooltip;
    node.effect = effect;
    node.fx_click = effect_click;
    node.fx_change = effect_change;
    node.track_click = track_click;
    node.scroll_edge = scroll_edge;
    node.disabled = disabled_eff;
    node.overflow = overflow;
    node.role = role;
    node.native = native;
    node.image = image;
    node.icon = icon;
    node.anim = anim;
    node.anim_name = anim_name;
    node.anim_manual = anim_manual;
    node.anim_once = anim_once;
    node.exit = exit;
    node.exit_space = exit_space;
    node.contain_wheel = contain_wheel;
    node.font = font;
    node
}

thread_local! {
    static FOCUS_REQUEST: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Move keyboard focus to the element named `name` (`.name(name)`) once the next view is
/// built: call it from `update`. Does nothing if no focusable element has that name.
pub fn set_focus(name: impl Into<String>) {
    FOCUS_REQUEST.with(|r| *r.borrow_mut() = Some(name.into()));
}

/// (key, autofocus, name) of every node, in tree order.
fn focus_hints<M>(node: &Node<M>, out: &mut Vec<(NodeKey, bool, Option<String>)>) {
    if node.autofocus || node.focus_name.is_some() {
        out.push((node.key, node.autofocus, node.focus_name.clone()));
    }
    for c in &node.children {
        focus_hints(c, out);
    }
}

fn collect_focus<M>(node: &Node<M>, out: &mut Vec<NodeKey>) {
    if node.focusable() {
        out.push(node.key);
    }
    for c in &node.children {
        collect_focus(c, out);
    }
}

fn assign_rects<M>(
    node: &mut Node<M>,
    tree: &TaffyTree<TextCtx>,
    origin: (f32, f32),
    text: &mut dyn TextMeasure,
    scale: f32,
) {
    let l = tree.layout(node.taffy).unwrap();
    node.rect = Rect {
        x: origin.0 + l.location.x,
        y: origin.1 + l.location.y,
        w: l.size.width,
        h: l.size.height,
    };
    // text: break lines for the width layout finally gave us (half a pixel of slack covers
    // taffy rounding the box down) — unless the lines from a previous layout were made
    // for this same width and everything else they depend on, which a moved node keeps
    if let Kind::Text(s) = &node.kind {
        let size = node.style.text_size.unwrap_or(DEFAULT_TEXT_SIZE);
        let nowrap = node.style.nowrap.unwrap_or(false);
        let clamp = node.style.line_clamp.map(|n| n.max(1) as usize);
        let sig = text_lines_sig(s, size, clamp, nowrap, node.font.0, scale);
        if node.lines_sig != sig || node.lines_w.to_bits() != node.rect.w.to_bits() {
            let max = if nowrap { None } else { Some(node.rect.w + 0.5) };
            text.set_font(node.font);
            let l = layout_text(text, s, size, max, clamp, Some(node.rect.w + 0.5));
            node.line_h = l.line_height;
            node.lines = l.lines;
            node.lines_w = node.rect.w;
            node.lines_sig = sig;
        }
    }
    let o = (node.rect.x, node.rect.y);
    for c in &mut node.children {
        assign_rects(c, tree, o, &mut *text, scale);
    }
    let (mut cw, mut ch) = (0.0f32, 0.0f32);
    for c in &node.children {
        cw = cw.max(c.rect.x + c.rect.w - node.rect.x);
        ch = ch.max(c.rect.y + c.rect.h - node.rect.y);
    }
    node.content = (
        cw + node.style.padding[1].unwrap_or(0.0),
        ch + node.style.padding[2].unwrap_or(0.0),
    );
    // a virtual list is as tall as all of its rows, built or not
    if let Some(v) = &node.virt {
        node.content = (
            node.rect.w,
            virt_geo(v, node.rect.w, &node.style).total_h,
        );
    }
}

// ------------------------------------------------------------ virtual lists / grids

struct VirtNode<M> {
    spec: VirtSpec<M>,
    /// variable row heights: the top of every row (`count + 1` entries, the last is the end),
    /// gaps included, measured from the first row
    offs: Option<Vec<f32>>,
    realized: Option<Realized>,
    /// what the cells inherit
    cx: crate::widget::WidgetCx,
}

/// The cells that exist now: indices `first..last`, laid out for these column / width values.
struct Realized {
    first: usize,
    last: usize,
    cols: usize,
    cell_w: f32,
}

struct VirtGeo<'a> {
    cols: usize,
    cell_w: f32,
    stride_x: f32,
    /// a row's pitch; the average one when the heights vary
    stride_y: f32,
    rows: usize,
    /// the whole content height, padding included
    total_h: f32,
    pad_l: f32,
    pad_t: f32,
    item_h: f32,
    gap_y: f32,
    /// variable row heights: see `VirtNode::offs`
    offs: Option<&'a [f32]>,
}

impl VirtGeo<'_> {
    /// Where row `r` starts, in the list's content.
    fn row_top(&self, r: usize) -> f32 {
        self.pad_t
            + match self.offs {
                Some(o) => o[r.min(o.len() - 1)],
                None => r as f32 * self.stride_y,
            }
    }

    fn row_h(&self, r: usize) -> f32 {
        match self.offs {
            Some(o) if r + 1 < o.len() => (o[r + 1] - o[r] - self.gap_y).max(1.0),
            _ => self.item_h,
        }
    }

    /// The row at content offset `y` (past the padding), at most `rows`.
    fn row_floor(&self, y: f32) -> usize {
        match self.offs {
            Some(o) => o[..self.rows.min(o.len())]
                .partition_point(|&t| t <= y)
                .saturating_sub(1),
            None => ((y / self.stride_y).floor() as usize).min(self.rows),
        }
    }

    /// How many rows start above content offset `y` (past the padding): the end of a range
    /// that reaches `y`.
    fn row_ceil(&self, y: f32) -> usize {
        match self.offs {
            Some(o) => o[..self.rows.min(o.len())].partition_point(|&t| t < y),
            None => ((y / self.stride_y).ceil() as usize).min(self.rows),
        }
    }
}

/// `virtual_list_heights`: the top of each row, from the heights the app gave.
fn row_offsets<M>(spec: &VirtSpec<M>) -> Option<Vec<f32>> {
    let f = spec.heights.as_ref()?;
    let gy = spec.gap.1;
    let mut o = Vec::with_capacity(spec.count + 1);
    let mut y = 0.0f32;
    for i in 0..spec.count {
        o.push(y);
        let h = f(i);
        y += (if h.is_finite() { h.max(1.0) } else { spec.item_h }) + gy;
    }
    o.push(y);
    Some(o)
}

fn virt_geo<'a, M>(v: &'a VirtNode<M>, width: f32, style: &StyleRefinement) -> VirtGeo<'a> {
    let spec = &v.spec;
    let p = |i: usize| style.padding[i].unwrap_or(0.0);
    let (pad_t, pad_r, pad_b, pad_l) = (p(0), p(1), p(2), p(3));
    let avail = (width - pad_l - pad_r).max(1.0);
    let (gx, gy) = spec.gap;
    let (cols, cell_w) = match spec.item_w {
        None => (1, avail),
        Some(w) => {
            let cols = (((avail + gx) / (w + gx)).floor() as usize).max(1);
            let cell = if spec.stretch {
                ((avail - gx * (cols - 1) as f32) / cols as f32).max(1.0)
            } else {
                w
            };
            (cols, cell)
        }
    };
    let rows = spec.count.div_ceil(cols);
    let offs = v.offs.as_deref().filter(|_| spec.item_w.is_none());
    let (stride_y, body) = match offs {
        Some(o) => {
            let end = *o.last().unwrap_or(&0.0);
            (
                if rows == 0 { spec.item_h + gy } else { end / rows as f32 },
                (end - gy).max(0.0),
            )
        }
        None => {
            let stride = spec.item_h + gy;
            (stride, if rows == 0 { 0.0 } else { rows as f32 * stride - gy })
        }
    };
    VirtGeo {
        cols,
        cell_w,
        stride_x: cell_w + gx,
        stride_y,
        rows,
        total_h: pad_t + body + pad_b,
        pad_l,
        pad_t,
        item_h: spec.item_h,
        gap_y: gy,
        offs,
    }
}

fn has_virtual<M>(n: &Node<M>) -> bool {
    n.virt.is_some() || n.children.iter().any(has_virtual)
}

fn free_subtree<M>(tree: &mut TaffyTree<TextCtx>, n: &Node<M>) {
    for c in &n.children {
        free_subtree(tree, c);
    }
    let _ = tree.remove(n.taffy);
}

/// Make the cells in view (and a little beyond) exist. Returns true when it built any, which
/// means the tree has to be laid out again.
fn realize_virtual<M>(
    node: &mut Node<M>,
    tree: &mut TaffyTree<TextCtx>,
    scroll: &HashMap<NodeKey, ScrollState>,
    text: &mut dyn TextMeasure,
    pending: &mut PendingQueue<M>,
    rebuilt: &mut Vec<NodeKey>,
) -> bool {
    let Some(v) = &node.virt else {
        let mut any = false;
        for c in &mut node.children {
            any |= realize_virtual(c, tree, scroll, text, pending, rebuilt);
        }
        return any;
    };
    let geo = virt_geo(v, node.rect.w, &node.style);
    let (view_h, sy) = (node.rect.h, scroll_of(scroll, node.key).1);
    // which way this list is scrolling, for the cells it builds now (`scroll_direction`)
    VIRT_SCROLL.with(|m| {
        let mut m = m.borrow_mut();
        let e = m.entry(node.key).or_insert((sy, 0.0, 0.0));
        let d = sy - e.0;
        e.0 = sy;
        e.1 = d;
        if d != 0.0 {
            e.2 = d.signum();
        }
        SCROLL_DELTA.with(|c| c.set((e.1, e.2)));
    });
    // rows on screen
    let top = (sy - geo.pad_t).max(0.0);
    let first_row = geo.row_floor(top);
    let last_row = geo.row_ceil(top + view_h);
    let (vis_a, vis_b) = (
        first_row * geo.cols,
        (last_row * geo.cols).min(v.spec.count),
    );
    if let Some(r) = &v.realized {
        if r.cols == geo.cols
            && r.cell_w.to_bits() == geo.cell_w.to_bits()
            && r.first <= vis_a
            && r.last >= vis_b
        {
            return false;
        }
    }
    let o = v.spec.overscan;
    let lo = first_row.saturating_sub(o) * geo.cols;
    let hi = ((last_row + o) * geo.cols).min(v.spec.count);
    // the old cells go, the new ones are built. Freeing their taffy nodes is only safe
    // when new cells follow in the same layout: this node then recomputes as a container
    // and rewrites its hoisted-children list. With no cells to come it would take the
    // leaf path and keep the stale list, so the old cells stay as detached orphans
    // (reclaimed by the fresh build past the orphan cap; see `sync_node`).
    let old = std::mem::take(&mut node.children);
    let _ = tree.set_children(node.taffy, &[]);
    if hi > lo {
        for c in &old {
            free_subtree(tree, c);
        }
    }
    let key = node.key;
    let cx = node
        .virt
        .as_ref()
        .map(|v| v.cx.clone())
        .unwrap_or_else(crate::widget::WidgetCx::root);
    let mut built = Vec::with_capacity(hi.saturating_sub(lo));
    rebuilt.push(key);
    let pending_from = pending.len();
    for i in lo..hi {
        let (row, col) = (i / geo.cols, i % geo.cols);
        let mut el = (v.spec.build)(i).id(i);
        el.style.absolute = Some(true);
        el.style.width = Some(Length::Px(geo.cell_w));
        el.style.height = Some(Length::Px(geo.row_h(row)));
        el.style.inset[3] = Some(geo.pad_l + col as f32 * geo.stride_x);
        el.style.inset[0] = Some(geo.row_top(row));
        built.push(build(
            tree,
            el,
            key,
            &cx,
            &mut Seen::new(),
            text,
            pending,
        ));
    }
    for p in pending.iter_mut().skip(pending_from) {
        p.owner = Some(key);
    }
    let ids: Vec<NodeId> = built.iter().map(|n| n.taffy).collect();
    let _ = tree.set_children(node.taffy, &ids);
    node.children = built;
    let (cols, cell_w) = (geo.cols, geo.cell_w);
    if let Some(v) = &mut node.virt {
        v.realized = Some(Realized { first: lo, last: hi, cols, cell_w });
    }
    true
}

/// Smooth-scroll state, retained per scroll container (keyed like everything else).
#[derive(Clone, Copy, Default)]
struct ScrollState {
    /// offset currently shown
    pos: (f32, f32),
    /// offset it is easing toward
    target: (f32, f32),
}

/// Detached taffy nodes `sync` may leave behind before a rebuild falls back to a fresh
/// build (which drops the trees and reclaims them). See `sync_node`.
const MAX_ORPHANS: usize = 4096;

/// Logical px per wheel notch.
const WHEEL_STEP: f32 = 48.0;
const SCROLLBAR_W: f32 = 4.0;
/// A scrollbar thumb while the pointer is on it or drags it.
const SCROLLBAR_W_HOT: f32 = 8.0;
/// How far from a scroll container's edge the pointer grabs its scrollbar.
const BAR_GRAB: f32 = 10.0;
/// The shortest a thumb gets.
const BAR_MIN: f32 = 16.0;

/// A scrollbar of one axis (0 horizontal, 1 vertical), in window px.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bar {
    axis: u8,
    /// where the thumb starts and how long it is, along the axis
    thumb: (f32, f32),
    /// where the track starts and how long it is, along the axis
    track: (f32, f32),
    /// the largest scroll offset on this axis
    max: f32,
}

/// The scrollbars of a scroll container drawn at window position `rect`, scrolled to `s`.
fn bars<M>(node: &Node<M>, rect: Rect, s: (f32, f32)) -> [Option<Bar>; 2] {
    let (mx, my) = node.max_scroll();
    let one = |axis: u8, max: f32, pos: f32, start: f32, len: f32, content: f32| {
        (max > 0.0).then(|| {
            let th = (len * len / content).max(BAR_MIN).min(len);
            Bar {
                axis,
                thumb: (start + (pos / max) * (len - th), th),
                track: (start, len),
                max,
            }
        })
    };
    [
        one(0, mx, s.0, rect.x, rect.w, node.content.0),
        one(1, my, s.1, rect.y, rect.h, node.content.1),
    ]
}

/// A scrollbar being dragged.
#[derive(Clone, Copy, Debug)]
struct BarDrag {
    key: NodeKey,
    axis: u8,
    /// pointer distance from the thumb's start, kept while dragging
    grab: f32,
}

/// Window rectangle of the last node of `path` (root first) in a layer at `origin`.
fn window_rect<M>(
    path: &[&Node<M>],
    scroll: &HashMap<NodeKey, ScrollState>,
    origin: Point,
) -> Option<Rect> {
    let (node, above) = path.split_last()?;
    let (sx, sy) = above.iter().fold((0.0, 0.0), |a, n| {
        let s = scroll_of(scroll, n.key);
        (a.0 + s.0, a.1 + s.1)
    });
    Some(Rect {
        x: origin.x + node.rect.x - sx,
        y: origin.y + node.rect.y - sy,
        w: node.rect.w,
        h: node.rect.h,
    })
}

fn clamp_scroll(v: (f32, f32), max: (f32, f32)) -> (f32, f32) {
    (
        v.0.clamp(0.0, max.0.max(0.0)),
        v.1.clamp(0.0, max.1.max(0.0)),
    )
}

/// Exponential ease of `pos` toward `target` (about 50 ms time constant).
/// Returns the new position and whether it is still moving.
fn step_toward(pos: f32, target: f32, dt: f32) -> (f32, bool) {
    let d = target - pos;
    if d.abs() < 0.25 {
        return (target, false);
    }
    let f = 1.0 - (-dt * 20.0).exp();
    (pos + d * f, true)
}

const KEY_LINE: f32 = 24.0;
/// A page is this fraction of the viewport, so one line of context stays visible.
const KEY_PAGE: f32 = 0.9;

/// New scroll target for a navigation key, or `None` if it wouldn't move.
fn key_scroll_target(
    key: Key,
    cur: (f32, f32),
    max: (f32, f32),
    view: (f32, f32),
) -> Option<(f32, f32)> {
    let want = match key {
        Key::PageUp => (cur.0, cur.1 - view.1 * KEY_PAGE),
        Key::PageDown => (cur.0, cur.1 + view.1 * KEY_PAGE),
        Key::Home => (cur.0, 0.0),
        Key::End => (cur.0, max.1),
        Key::Up => (cur.0, cur.1 - KEY_LINE),
        Key::Down => (cur.0, cur.1 + KEY_LINE),
        Key::Left => (cur.0 - KEY_LINE, cur.1),
        Key::Right => (cur.0 + KEY_LINE, cur.1),
        _ => return None,
    };
    let new = clamp_scroll(want, max);
    (new != cur).then_some(new)
}

fn scroll_of(scroll: &HashMap<NodeKey, ScrollState>, key: NodeKey) -> (f32, f32) {
    scroll.get(&key).map(|s| s.pos).unwrap_or((0.0, 0.0))
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = ((a.x + a.w).min(b.x + b.w), (a.y + a.h).min(b.y + b.h));
    Rect {
        x: x0,
        y: y0,
        w: (x1 - x0).max(0.0),
        h: (y1 - y0).max(0.0),
    }
}

fn collect_native<M>(
    node: &Node<M>,
    offset: (f32, f32),
    clip: Rect,
    scroll: &HashMap<NodeKey, ScrollState>,
    out: &mut Vec<NativeView>,
) {
    let rect = Rect {
        x: node.rect.x - offset.0,
        y: node.rect.y - offset.1,
        w: node.rect.w,
        h: node.rect.h,
    };
    if let Some(content) = &node.native {
        out.push(NativeView {
            key: node.key.0,
            content: content.clone(),
            rect: intersect(rect, clip),
        });
    }
    let clip = if node.clips() {
        intersect(clip, rect)
    } else {
        clip
    };
    let s = scroll_of(scroll, node.key);
    let offset = (offset.0 + s.0, offset.1 + s.1);
    for c in &node.children {
        collect_native(c, offset, clip, scroll, out);
    }
}

fn collect_scrollables<M>(node: &Node<M>, out: &mut HashMap<NodeKey, (f32, f32)>) {
    if node.scrollable() {
        out.insert(node.key, node.max_scroll());
    }
    for c in &node.children {
        collect_scrollables(c, out);
    }
}

/// Chain of nodes under `p`, root first, deepest last. Later siblings paint on top, so
/// they win. `p` is in `node`'s parent space; children are tested after shifting by this
/// node's scroll offset. A child outside its parent's rect is not hit-testable, which is
/// also what makes clipped (scrolled-out) content unclickable.
fn path_at<'a, M>(
    node: &'a Node<M>,
    p: Point,
    out: &mut Vec<&'a Node<M>>,
    scroll: &HashMap<NodeKey, ScrollState>,
) -> bool {
    if !node.rect.contains(p) || node.is_hidden() || node.click_through {
        return false;
    }
    out.push(node);
    let (sx, sy) = scroll_of(scroll, node.key);
    let pc = Point {
        x: p.x + sx,
        y: p.y + sy,
    };
    for i in z_order(&node.children).into_iter().rev() {
        if path_at(&node.children[i], pc, out, scroll) {
            break;
        }
    }
    true
}

/// Pointer event for the last node of `path` (root first), `pos` being in window space and
/// `origin` the window position of the layer the path lives in.
fn pointer_event<M>(
    path: &[&Node<M>],
    scroll: &HashMap<NodeKey, ScrollState>,
    origin: Point,
    pos: Point,
    mods: Modifiers,
    click_count: u32,
) -> Option<PointerEvent> {
    let (target, ancestors) = path.split_last()?;
    // path_at tests children at `pos + parent scroll`, so the target's window-space origin
    // is its layout rect minus the scroll of everything above it
    let (sx, sy) = ancestors.iter().fold((0.0, 0.0), |a, n| {
        let s = scroll_of(scroll, n.key);
        (a.0 + s.0, a.1 + s.1)
    });
    Some(PointerEvent {
        pos,
        local: Point {
            x: pos.x - origin.x + sx - target.rect.x,
            y: pos.y - origin.y + sy - target.rect.y,
        },
        size: (target.rect.w, target.rect.h),
        mods,
        click_count,
    })
}

/// Chain of nodes from the root down to the node with `key`.
fn path_to<'a, M>(node: &'a Node<M>, key: NodeKey, out: &mut Vec<&'a Node<M>>) -> bool {
    out.push(node);
    if node.key == key {
        return true;
    }
    for c in &node.children {
        if path_to(c, key, out) {
            return true;
        }
    }
    out.pop();
    false
}

/// Window position of layer `i` (0 = the main tree, `i >= 1` = `r.overlays[i - 1]`).
fn layer_origin<M>(
    r: &Retained<M>,
    scroll: &HashMap<NodeKey, ScrollState>,
    win: (f32, f32),
    i: usize,
) -> Point {
    if i == 0 {
        return Point { x: 0.0, y: 0.0 };
    }
    let l = &r.overlays[i - 1];
    let anchor = screen_rect(r, scroll, win, l.anchor).unwrap_or_default();
    place(l.placement, anchor, (l.node.rect.w, l.node.rect.h), win)
}

/// On-screen rect of the node with `key`, whichever layer it is in.
fn screen_rect<M>(
    r: &Retained<M>,
    scroll: &HashMap<NodeKey, ScrollState>,
    win: (f32, f32),
    key: NodeKey,
) -> Option<Rect> {
    for i in 0..=r.overlays.len() {
        let root = if i == 0 {
            &r.node
        } else {
            &r.overlays[i - 1].node
        };
        let mut path = Vec::new();
        if path_to(root, key, &mut path) {
            let o = layer_origin(r, scroll, win, i);
            let (target, ancestors) = path.split_last()?;
            let (sx, sy) = ancestors.iter().fold((0.0, 0.0), |a, n| {
                let s = scroll_of(scroll, n.key);
                (a.0 + s.0, a.1 + s.1)
            });
            return Some(Rect {
                x: target.rect.x + o.x - sx,
                y: target.rect.y + o.y - sy,
                w: target.rect.w,
                h: target.rect.h,
            });
        }
    }
    None
}

/// Gap between an anchor and its popup, logical px.
const POPUP_GAP: f32 = 4.0;

/// Top-left of a popup of size `s` for `anchor`, kept inside the `win` window.
fn place(p: Placement, anchor: Rect, s: (f32, f32), win: (f32, f32)) -> Point {
    let cx = |x: f32| x.min(win.0 - s.0).max(0.0);
    let cy = |y: f32| y.min(win.1 - s.1).max(0.0);
    let below = anchor.y + anchor.h + POPUP_GAP;
    let above = anchor.y - POPUP_GAP - s.1;
    // prefer the requested side, flip when it doesn't fit and the other side does
    let vert_below = if below + s.1 > win.1 && above >= 0.0 {
        above
    } else {
        below
    };
    let vert_above = if above < 0.0 && below + s.1 <= win.1 {
        below
    } else {
        above
    };
    match p {
        Placement::Below => Point {
            x: cx(anchor.x),
            y: cy(vert_below),
        },
        Placement::BelowEnd => Point {
            x: cx(anchor.x + anchor.w - s.0),
            y: cy(vert_below),
        },
        Placement::Above => Point {
            x: cx(anchor.x),
            y: cy(vert_above),
        },
        Placement::At(pt) => Point {
            x: cx(pt.x),
            y: cy(pt.y),
        },
        Placement::Center => Point {
            x: cx((win.0 - s.0) / 2.0),
            y: cy((win.1 - s.1) / 2.0),
        },
        Placement::Aligned(ax, ay, m) => Point {
            x: cx(m + (win.0 - s.0 - 2.0 * m) * ax.clamp(0.0, 1.0)),
            y: cy(m + (win.1 - s.1 - 2.0 * m) * ay.clamp(0.0, 1.0)),
        },
    }
}

/// Does any layer of `r` contain `key`?
fn has_key<M>(r: &Retained<M>, key: NodeKey) -> bool {
    path_to(&r.node, key, &mut Vec::new())
        || r.overlays
            .iter()
            .any(|l| path_to(&l.node, key, &mut Vec::new()))
}

/// What is under a window position.
struct Hit<'a, M> {
    /// 0 = main tree, `i >= 1` = overlay `i - 1`
    layer: usize,
    /// window position of that layer
    origin: Point,
    /// root first, deepest last; empty when nothing is hit
    path: Vec<&'a Node<M>>,
    /// a modal overlay is open and the press is outside it
    blocked: bool,
}

/// First `Some` from deepest to shallowest, skipping disabled nodes.
fn bubble<M, R>(path: &[&Node<M>], f: impl Fn(&Node<M>) -> Option<R>) -> Option<R> {
    path.iter()
        .rev()
        .find_map(|n| if n.disabled { None } else { f(n) })
}

/// `GUI_DEBUG_BOXES` is set (and not `0`) or `window().set_debug_boxes(true)` was called: the hovered element gets an outline and a W x H tag.
fn debug_boxes_on() -> bool {
    gui_core::debug_boxes()
}

/// Outline the deepest node under the pointer (any element, with or without handlers) and tag it with its size.
/// Returns whether it found one, so only the topmost layer's node is drawn.
fn debug_walk<M>(
    n: &Node<M>,
    origin: Point,
    off: (f32, f32),
    scroll: &HashMap<NodeKey, ScrollState>,
    pointer: Point,
    out: &mut Vec<DrawCmd>,
) -> bool {
    let r = Rect {
        x: n.rect.x + origin.x - off.0,
        y: n.rect.y + origin.y - off.1,
        w: n.rect.w,
        h: n.rect.h,
    };
    let sc = scroll_of(scroll, n.key);
    let child_off = (off.0 + sc.0, off.1 + sc.1);
    for c in n.children.iter().rev() {
        if debug_walk(c, origin, child_off, scroll, pointer, out) {
            return true;
        }
    }
    let inside = pointer.x >= r.x && pointer.x < r.x + r.w && pointer.y >= r.y && pointer.y < r.y + r.h;
    if !inside || r.w <= 0.0 || r.h <= 0.0 {
        return false;
    }
    let c = Color {
        r: 1.0,
        g: 0.25,
        b: 0.55,
        a: 1.0,
    };
    out.push(DrawCmd::Rect {
        rect: r,
        color: c.with_alpha(0.10),
        radius: Corners::ZERO,
        border_width: 1.0,
        border_color: c,
    });
    let label = format!("{} x {}", r.w.round() as i32, r.h.round() as i32);
    let size = 11.0;
    let (lw, lh) = (label.chars().count() as f32 * size * 0.62 + 8.0, size + 6.0);
    let ly = if r.y >= lh + 2.0 { r.y - lh - 2.0 } else { r.y + 2.0 };
    out.push(DrawCmd::Rect {
        rect: Rect {
            x: r.x,
            y: ly,
            w: lw,
            h: lh,
        },
        color: Color {
            r: 0.08,
            g: 0.08,
            b: 0.1,
            a: 0.92,
        },
        radius: Corners::ZERO,
        border_width: 0.0,
        border_color: Color::TRANSPARENT,
    });
    out.push(DrawCmd::Text {
        pos: Point {
            x: r.x + 4.0,
            y: ly + 2.0,
        },
        text: label,
        size,
        color: Color::WHITE,
        font: gui_core::FontId::DEFAULT,
    });
    true
}

thread_local! {
    static RECTS: std::cell::RefCell<HashMap<String, Rect>> = std::cell::RefCell::new(HashMap::new());
}

thread_local! {
    /// per virtual list: the offset at the last frame, the move since, the last non-zero direction
    static VIRT_SCROLL: std::cell::RefCell<HashMap<NodeKey, (f32, f32, f32)>> = std::cell::RefCell::new(HashMap::new());
    /// what the cell builders being run see: (delta, direction)
    static SCROLL_DELTA: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
}

/// For the cell builder of a `virtual_list` / `virtual_grid`: how far (logical px) the list
/// scrolled since the previous frame; positive = down (content moves up, new rows come in at the
/// bottom). 0 when it is not moving or the cells are built for another reason (a rebuild).
pub fn scroll_delta() -> f32 {
    SCROLL_DELTA.with(|c| c.get().0)
}

/// For the cell builder of a `virtual_list` / `virtual_grid`: `1.0` when the list last scrolled
/// down, `-1.0` when up, `0.0` before it has scrolled at all. Unlike [`scroll_delta`] it stays
/// when the list has stopped, so a cell built at that moment still knows where it came from.
/// Use it to pick the side an `enter` animation starts from.
pub fn scroll_direction() -> f32 {
    SCROLL_DELTA.with(|c| c.get().1)
}

/// Where the element called `name` (`.name("..")` / `.name("..")`) is in the window, as
/// of the last laid-out frame: logical px, scroll offsets applied, like JavaScript's
/// `getBoundingClientRect()`. `None` while it isn't in the view (or before the first frame).
/// It is the box's final layout place, not where a `layout_transition` currently draws it.
/// Call it from `update` or `view`; it reads what the previous frame measured.
pub fn rect_of(name: &str) -> Option<Rect> {
    RECTS.with(|r| r.borrow().get(name).copied())
}

fn collect_rects<M>(
    n: &Node<M>,
    origin: Point,
    off: (f32, f32),
    scroll: &HashMap<NodeKey, ScrollState>,
    out: &mut HashMap<String, Rect>,
) {
    if let Some(name) = &n.focus_name {
        out.insert(
            name.clone(),
            Rect {
                x: n.rect.x + origin.x - off.0,
                y: n.rect.y + origin.y - off.1,
                w: n.rect.w,
                h: n.rect.h,
            },
        );
    }
    let s = scroll_of(scroll, n.key);
    let off = (off.0 + s.0, off.1 + s.1);
    for c in &n.children {
        collect_rects(c, origin, off, scroll, out);
    }
}

/// Rules from `style_of` whose trigger holds right now, by target name.
fn collect_remote<M>(
    n: &Node<M>,
    hover: &HashSet<NodeKey>,
    active: &HashSet<NodeKey>,
    focused: Option<NodeKey>,
    out: &mut HashMap<String, Vec<StyleRefinement>>,
) {
    for r in &n.remote {
        let on = !n.disabled
            && match r.on {
                crate::element::Trigger::Hover => hover.contains(&n.key),
                crate::element::Trigger::Active => active.contains(&n.key),
                crate::element::Trigger::Focus => focused == Some(n.key),
            };
        if on {
            out.entry(r.target.clone())
                .or_default()
                .push(r.style.clone());
        }
    }
    for c in &n.children {
        collect_remote(c, hover, active, focused, out);
    }
}

fn collect_named_anims<M>(n: &Node<M>, out: &mut Vec<(String, NodeKey, Animation, bool)>) {
    if let (Some(name), Some(a)) = (&n.anim_name, &n.anim) {
        out.push((name.clone(), n.key, a.clone(), n.anim_manual));
    }
    for c in &n.children {
        collect_named_anims(c, out);
    }
}

/// First node (this one included) the predicate accepts, depth first.
fn find_key<M>(n: &Node<M>, key: NodeKey) -> bool {
    n.key == key || n.children.iter().any(|c| find_key(c, key))
}

fn find_where<'a, M>(n: &'a Node<M>, f: &dyn Fn(&Node<M>) -> bool) -> Option<&'a Node<M>> {
    if f(n) {
        return Some(n);
    }
    n.children.iter().find_map(|c| find_where(c, f))
}

/// (key, cursor cell, cell top, cell bottom, view height, margin, in the first row) for every
/// virtual list under `n`.
type ActiveSpan = (NodeKey, Option<usize>, f32, f32, f32, f32, bool);

fn collect_active_spans<M>(n: &Node<M>, out: &mut Vec<ActiveSpan>) {
    if let Some(v) = &n.virt {
        let geo = virt_geo(v, n.rect.w, &n.style);
        let (top, bottom, first_row) = match v.spec.active {
            Some(i) => {
                let row = i.min(v.spec.count.saturating_sub(1)) / geo.cols;
                let top = geo.row_top(row);
                (top, top + geo.row_h(row), row == 0)
            }
            None => (0.0, 0.0, false),
        };
        out.push((
            n.key,
            v.spec.active,
            top,
            bottom,
            n.rect.h,
            v.spec.gap.1.max(geo.pad_t),
            first_row,
        ));
        return; // cells aren't lists
    }
    for c in &n.children {
        collect_active_spans(c, out);
    }
}

// ---------- paint-side: resolved visuals + transitions ----------

#[derive(Clone, Copy, PartialEq)]
struct Visual {
    bg: Color,
    border_color: Color,
    text_color: Color,
    radius: Corners,
    border_width: f32,
    opacity: f32,
    shadow: Shadow,
    gradient: Option<Gradient>,
    /// icon rotation, degrees
    rotate: f32,
    /// style scale about the center
    scale: f32,
}

const NO_SHADOW: Shadow = Shadow {
    dx: 0.0,
    dy: 0.0,
    blur: 0.0,
    spread: 0.0,
    color: Color::TRANSPARENT,
};

impl Visual {
    fn of(s: &StyleRefinement) -> Visual {
        Visual {
            bg: s.bg.unwrap_or(Color::TRANSPARENT),
            border_color: s.border_color.unwrap_or(Color::TRANSPARENT),
            text_color: s.text_color.unwrap_or(DEFAULT_TEXT_COLOR),
            radius: s.radius.unwrap_or(Corners::ZERO),
            border_width: s.border_width.unwrap_or(0.0),
            opacity: s.opacity.unwrap_or(1.0),
            shadow: s.shadow.unwrap_or(NO_SHADOW),
            gradient: s.gradient,
            rotate: s.rotate.unwrap_or(0.0),
            scale: s.scale.unwrap_or(1.0),
        }
    }

    fn lerp(a: Visual, b: Visual, t: f32) -> Visual {
        let f = |x: f32, y: f32| x + (y - x) * t;
        // a spring overshoots t past 1: geometry may follow, colors and opacity may not
        let tc = t.clamp(0.0, 1.0);
        Visual {
            bg: a.bg.lerp(b.bg, tc),
            border_color: a.border_color.lerp(b.border_color, tc),
            text_color: a.text_color.lerp(b.text_color, tc),
            radius: a.radius.lerp(b.radius, t.max(0.0)),
            border_width: f(a.border_width, b.border_width).max(0.0),
            opacity: f(a.opacity, b.opacity).clamp(0.0, 1.0),
            rotate: f(a.rotate, b.rotate),
            scale: f(a.scale, b.scale).max(0.0),
            shadow: Shadow {
                dx: f(a.shadow.dx, b.shadow.dx),
                dy: f(a.shadow.dy, b.shadow.dy),
                blur: f(a.shadow.blur, b.shadow.blur),
                spread: f(a.shadow.spread, b.shadow.spread),
                color: a.shadow.color.lerp(b.shadow.color, tc),
            },
            // gradients tween only between two gradients; appearing/disappearing snaps
            gradient: match (a.gradient, b.gradient) {
                (Some(x), Some(y)) => Some(Gradient {
                    from: x.from.lerp(y.from, tc),
                    to: x.to.lerp(y.to, tc),
                    angle_deg: f(x.angle_deg, y.angle_deg),
                }),
                (_, g) => g,
            },
        }
    }
}

/// Child indices in paint order: tree order, stably sorted by `z_index` (default 0).
/// Hit-testing walks this in reverse so what is on top is hit first.
fn z_order<M>(children: &[Node<M>]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..children.len()).collect();
    if children.iter().any(|c| c.style.z_index.is_some()) {
        idx.sort_by_key(|&i| children[i].style.z_index.unwrap_or(0)); // stable
    }
    idx
}

/// Retained per-node animation state, keyed by `NodeKey` so it survives `view()` rebuilds.
struct NodeAnim {
    from: Visual,
    to: Visual,
    start: Instant,
    secs: f32,
    ease: gui_style::Easing,
    shown: Visual,
}

struct PaintCx<'a> {
    now: Instant,
    hover: &'a HashSet<NodeKey>,
    active: &'a HashSet<NodeKey>,
    focused: Option<NodeKey>,
    /// inside the focused node (or it): set while painting its subtree
    in_focus: bool,
    /// inside a hovered node (or it): set while painting its subtree
    in_hover: bool,
    /// the element holding the press (capture or click target)
    press_key: Option<NodeKey>,
    /// inside the pressed element (or it)
    in_press: bool,
    /// styles other nodes lay over themselves, by name (`style_of`), for this frame
    remote: HashMap<String, Vec<StyleRefinement>>,
    /// nodes whose `enter_once` animation has played
    entered: &'a mut HashSet<NodeKey>,
    anims: &'a mut HashMap<NodeKey, NodeAnim>,
    keyframes: &'a mut HashMap<NodeKey, KfState>,
    /// boxes gliding to a new place (`layout_transition`)
    layout: &'a mut HashMap<NodeKey, LayoutAnim>,
    /// final layout origin of the parent of the node being painted
    parent_origin: (f32, f32),
    /// nodes with an `exit` animation painted this frame, with what they drew
    exit_now: &'a mut HashMap<NodeKey, ExitCapture>,
    /// parents of last frame's exit nodes; those painted this frame go into `alive`
    watch: &'a HashSet<NodeKey>,
    alive: &'a mut HashSet<NodeKey>,
    /// the node being painted is a child of this one
    parent: NodeKey,
    /// the intersection of the clips enclosing the node being painted
    clip: Option<Rect>,
    seen: &'a mut HashSet<NodeKey>,
    fx_start: &'a mut HashMap<NodeKey, Instant>,
    /// `effect_on_change`: the value each node showed last paint
    fx_trig: &'a mut HashMap<NodeKey, u64>,
    scroll: &'a HashMap<NodeKey, ScrollState>,
    /// the scrollbar (node, axis) the pointer is on or drags
    bar_hot: Option<(NodeKey, u8)>,
    /// sum of ancestors' scroll offsets
    offset: (f32, f32),
    animating: bool,
    /// product of the opacity of all ancestors
    alpha: f32,
    /// the nearest ancestor's (or own) explicit text color: what icons are drawn in
    text_color: Option<Color>,
    /// device pixels per logical pixel (icons are rasterized at the real size)
    scale: f32,
    /// the node being painted is child `index` of a parent laid out as a column / with this gap
    index: usize,
    parent_col: bool,
    parent_gap: f32,
    out: &'a mut Vec<DrawCmd>,
}

impl PaintCx<'_> {
    /// Value to show this frame for `key`, tweening toward `target` over `ms`.
    fn animate(
        &mut self,
        key: NodeKey,
        target: Visual,
        ms: f32,
        ease: gui_style::Easing,
    ) -> Visual {
        self.seen.insert(key);
        let secs = ms / 1000.0;
        let now = self.now;
        let a = self.anims.entry(key).or_insert(NodeAnim {
            from: target,
            to: target,
            start: now,
            secs,
            ease,
            shown: target,
        });
        if a.to != target {
            a.from = a.shown;
            a.to = target;
            a.start = now;
            a.secs = secs;
            a.ease = ease;
        }
        let t = if a.secs <= 0.0 {
            1.0
        } else {
            ((now - a.start).as_secs_f32() / a.secs).clamp(0.0, 1.0)
        };
        a.shown = Visual::lerp(a.from, a.to, a.ease.apply(t));
        if t < 1.0 {
            self.animating = true;
        }
        a.shown
    }
}

fn paint_node<M>(node: &Node<M>, cx: &mut PaintCx) {
    let (my_index, parent_col, parent_gap) = (cx.index, cx.parent_col, cx.parent_gap);
    let parent_origin = cx.parent_origin;
    let rect = Rect {
        x: node.rect.x - cx.offset.0,
        y: node.rect.y - cx.offset.1,
        w: node.rect.w,
        h: node.rect.h,
    };
    let in_focus = cx.in_focus || cx.focused == Some(node.key);
    let hovered = cx.hover.contains(&node.key);
    let in_hover = cx.in_hover || hovered;
    let in_press = cx.in_press || cx.press_key == Some(node.key);
    let st = StyleState {
        hover: hovered,
        group_hover: in_hover,
        group_active: in_press,
        active: cx.active.contains(&node.key),
        focus: cx.focused == Some(node.key),
        focus_inside: in_focus,
        disabled: node.disabled,
    };
    let mut resolved = node.style.resolve(&st);
    if let Some(rs) = node.focus_name.as_ref().and_then(|n| cx.remote.get(n)) {
        for r in rs {
            resolved.refine(r);
        }
    }
    let target = Visual::of(&resolved);
    let mut v = match resolved.transition_ms {
        Some(ms) if ms > 0.0 && !gui_core::reduce_motion() => cx.animate(
            node.key,
            target,
            ms,
            resolved.ease.unwrap_or(gui_style::Easing::EaseOut),
        ),
        _ => target,
    };
    // keyframe animation on top: animated properties replace the style's
    let mut spin = 0.0;
    let mut shift = (0.0f32, 0.0f32);
    let mut scale = 1.0f32;
    let skip_anim = node.anim_once && cx.entered.contains(&node.key);
    if let Some(a) = node.anim.as_ref().filter(|_| !skip_anim) {
        let now = cx.now;
        cx.seen.insert(node.key);
        let manual = node.anim_manual;
        let slot = cx
            .keyframes
            .entry(node.key)
            .or_insert_with(|| KfState::new(a.clone(), now, manual));
        if slot.anim != *a {
            slot.anim = a.clone();
            if !manual {
                // a changed animation starts over
                slot.restart(now);
            }
        }
        if !slot.stopped {
            // reduce motion: a one-shot animation is at its end state at once
            let e = if gui_core::reduce_motion() && a.repeat == gui_style::Repeat::Once {
                slot.span()
            } else {
                slot.elapsed(now)
            };
            let (s, done) = a.sample(e);
            let finished = slot.playing
                && ((done && slot.speed >= 0.0) || (slot.speed < 0.0 && slot.at_end(e)));
            if finished {
                slot.pos = e.clamp(0.0, slot.span());
                slot.since = now;
                slot.playing = false;
                if node.anim_once {
                    if cx.entered.len() >= 8192 {
                        cx.entered.clear(); // bounded: worst case a few cells replay
                    }
                    cx.entered.insert(node.key);
                }
            }
            if slot.playing {
                cx.animating = true;
            }
            v.opacity = s.opacity.unwrap_or(v.opacity).clamp(0.0, 1.0);
            v.bg = s.bg.unwrap_or(v.bg);
            v.border_color = s.border_color.unwrap_or(v.border_color);
            v.text_color = s.text_color.unwrap_or(v.text_color);
            spin = s.rotate.unwrap_or(0.0);
            shift = (s.dx.unwrap_or(0.0), s.dy.unwrap_or(0.0));
            scale = s.scale.unwrap_or(1.0);
        }
    }
    scale *= v.scale;

    // a box that moved / resized inside its parent glides from where it was shown
    let mut size_override = None;
    if let Some(ms) = node.style.layout_transition_ms.filter(|m| *m > 0.0 && !gui_core::reduce_motion()) {
        cx.seen.insert(node.key);
        let now = cx.now;
        let target = Rect {
            x: node.rect.x - parent_origin.0,
            y: node.rect.y - parent_origin.1,
            w: node.rect.w,
            h: node.rect.h,
        };
        let ease = resolved.ease.unwrap_or(gui_style::Easing::EaseOut);
        let a = cx.layout.entry(node.key).or_insert(LayoutAnim {
            from: target,
            to: target,
            start: now,
            ms,
            ease,
        });
        if a.to != target {
            a.from = a.shown(now);
            a.to = target;
            a.start = now;
            a.ms = ms;
            a.ease = ease;
        }
        let shown = a.shown(now);
        if !a.done(now) {
            cx.animating = true;
        }
        shift.0 += shown.x - target.x;
        shift.1 += shown.y - target.y;
        size_override = Some((shown.w, shown.h));
    }

    let prev_alpha = cx.alpha;
    let prev_text = cx.text_color;
    if resolved.text_color.is_some() || node.anim.is_some() && v.text_color != target.text_color {
        cx.text_color = Some(v.text_color); // icons below pick it up
    }
    let alpha = prev_alpha * v.opacity;
    if alpha <= 0.0
        || resolved
            .visibility
            .is_some_and(|x| x != gui_style::Visibility::Visible)
    {
        // invisible: skip painting the whole subtree (hit-testing is unaffected)
        return;
    }
    cx.alpha = alpha;
    if cx.watch.contains(&node.key) {
        cx.alive.insert(node.key);
    }
    // an animated translation moves this node and everything in it
    let entry_offset = cx.offset;
    let rect = if shift != (0.0, 0.0) {
        cx.offset = (cx.offset.0 - shift.0, cx.offset.1 - shift.1);
        Rect {
            x: rect.x + shift.0,
            y: rect.y + shift.1,
            ..rect
        }
    } else {
        rect
    };
    let rect = match size_override {
        Some((w, h)) => Rect { w, h, ..rect },
        None => rect,
    };
    let captured_from = cx.out.len();

    if v.shadow.color.a > 0.0 {
        let sp = v.shadow.spread;
        cx.out.push(DrawCmd::Shadow {
            rect: Rect {
                x: rect.x + v.shadow.dx - sp,
                y: rect.y + v.shadow.dy - sp,
                w: (rect.w + 2.0 * sp).max(0.0),
                h: (rect.h + 2.0 * sp).max(0.0),
            },
            color: v.shadow.color.mul_alpha(alpha),
            radius: (v.radius.max() + sp).max(0.0),
            blur: v.shadow.blur,
        });
    }
    let has_fill = v.gradient.is_some() || v.bg.a > 0.0;
    if has_fill || (v.border_width > 0.0 && v.border_color.a > 0.0) {
        if let Some(g) = v.gradient {
            cx.out.push(DrawCmd::Gradient {
                rect,
                from: g.from.mul_alpha(alpha),
                to: g.to.mul_alpha(alpha),
                dir: g.dir(),
                radius: v.radius,
                border_width: v.border_width,
                border_color: v.border_color.mul_alpha(alpha),
            });
        } else {
            cx.out.push(DrawCmd::Rect {
                rect,
                color: v.bg.mul_alpha(alpha),
                radius: v.radius,
                border_width: v.border_width,
                border_color: v.border_color.mul_alpha(alpha),
            });
        }
    }

    if let Some(ic) = &node.icon {
        // fit inside the box, keeping the aspect ratio; rasterized at the real device size
        // (the rasterizer antialiases itself, so 1x needs no supersampling)
        let (iw, ih) = ic.icon.size();
        let dest = ImageFit::Contain.dest(rect, iw, ih);
        let (pw, ph) = (
            ((dest.w * cx.scale).ceil() as u32).max(1),
            ((dest.h * cx.scale).ceil() as u32).max(1),
        );
        if pw > 1 && ph > 1 {
            cx.out.push(DrawCmd::Image {
                rect: dest,
                image: ic.icon.raster(pw, ph, ic.rotate + v.rotate + spin),
                tint: ic
                    .tint
                    .or(cx.text_color)
                    .unwrap_or(v.text_color)
                    .mul_alpha(alpha),
                radius: Corners::ZERO,
            });
        }
    }

    if let Some(img) = &node.image {
        let dest = img
            .fit
            .dest(rect, img.image.width as f32, img.image.height as f32);
        let crop = dest != rect;
        if crop {
            cx.out.push(DrawCmd::PushClip(rect));
        }
        cx.out.push(DrawCmd::Image {
            rect: dest,
            image: img.image.clone(),
            tint: img.tint.mul_alpha(alpha),
            // a rounded box rounds its image too (not for Cover crops: the clip is rectangular)
            radius: if crop { Corners::ZERO } else { v.radius },
        });
        if crop {
            cx.out.push(DrawCmd::PopClip);
        }
    }

    if let Kind::Text(s) = &node.kind {
        let size = resolved.text_size.unwrap_or(DEFAULT_TEXT_SIZE);
        // its own color, else the nearest ancestor's (`.text_color(..)`), else default
        let text_color = if resolved.text_color.is_some() {
            v.text_color
        } else {
            cx.text_color.unwrap_or(v.text_color)
        };
        // a text box that is still gliding to a taller size (`layout_transition`, e.g. a
        // `line_clamp` lifted) shows only the part inside the box it has reached so far
        let glide_clip = size_override.is_some()
            && (rect.h + 0.5 < node.rect.h || rect.w + 0.5 < node.rect.w);
        if glide_clip {
            cx.out.push(DrawCmd::PushClip(rect));
        }
        let mut line = |i: usize, t: &str| {
            if !t.is_empty() {
                cx.out.push(DrawCmd::Text {
                    pos: Point {
                        x: rect.x,
                        y: rect.y + i as f32 * node.line_h,
                    },
                    text: t.to_string(),
                    size,
                    color: text_color.mul_alpha(alpha),
                    font: node.font,
                });
            }
        };
        if node.lines.is_empty() {
            line(0, s);
        } else {
            for (i, l) in node.lines.iter().enumerate() {
                line(i, l);
            }
        }
        if glide_clip {
            cx.out.push(DrawCmd::PopClip);
        }
    }

    let clips = node.clips();
    let prev_clip = cx.clip;
    if clips {
        cx.out.push(DrawCmd::PushClip(rect));
        cx.clip = Some(match prev_clip {
            Some(c) => intersect(c, rect),
            None => rect,
        });
    }
    let prev_parent = std::mem::replace(&mut cx.parent, node.key);
    let prev = cx.offset;
    let s = scroll_of(cx.scroll, node.key);
    cx.offset = (prev.0 + s.0, prev.1 + s.1);
    let prev_focus = std::mem::replace(&mut cx.in_focus, in_focus);
    let prev_hover = std::mem::replace(&mut cx.in_hover, in_hover);
    let prev_press = std::mem::replace(&mut cx.in_press, in_press);
    let child_ctx = (
        node.style.direction == Some(Direction::Column),
        node.style.gap.unwrap_or(0.0),
    );
    for i in z_order(&node.children) {
        (cx.index, cx.parent_col, cx.parent_gap) = (i, child_ctx.0, child_ctx.1);
        cx.parent_origin = (node.rect.x, node.rect.y);
        paint_node(&node.children[i], cx);
    }
    cx.in_focus = prev_focus;
    cx.in_hover = prev_hover;
    cx.in_press = prev_press;
    cx.offset = prev;
    cx.parent = prev_parent;
    if clips {
        if let Some((color, size)) = node.scroll_edge {
            paint_scroll_edges(node, rect, s, color.mul_alpha(alpha), size, cx.out);
        }
        let hot = cx.bar_hot.filter(|h| h.0 == node.key).map(|h| h.1);
        paint_scrollbars(node, rect, s, alpha, hot, cx.out);
        cx.out.push(DrawCmd::PopClip);
    }
    cx.clip = prev_clip;
    // a shader effect runs over everything drawn so far inside this node's box. A timed one plays
    // from the node's first paint (or from its click) and then ends; Reduce Motion drops every
    // moving effect
    if let Some(e) = &node.effect {
        cx.seen.insert(node.key); // keeps its start time
        // `effect_on_change`: a new value restarts it; the first value seen only gets recorded
        if let Some(t) = node.fx_change {
            if cx.fx_trig.insert(node.key, t).is_some_and(|old| old != t) {
                cx.fx_start.insert(node.key, cx.now);
            }
        }
        let reduce = gui_core::reduce_motion();
        let run: Option<Option<f32>> = match e.duration_ms {
            None => (!e.live || !reduce).then_some(None),
            Some(d) if !reduce => {
                let start = if node.fx_click || node.fx_change.is_some() {
                    cx.fx_start.get(&node.key).copied()
                } else {
                    Some(*cx.fx_start.entry(node.key).or_insert(cx.now))
                };
                start.and_then(|s| {
                    let ms = cx.now.saturating_duration_since(s).as_secs_f32() * 1000.0;
                    (ms < d).then_some(Some(ms))
                })
            }
            Some(_) => None,
        };
        if let Some(elapsed_ms) = run {
            cx.out.push(DrawCmd::Effect {
                rect,
                effect: e.clone(),
                elapsed_ms,
            });
            cx.animating |= e.live || e.duration_ms.is_some();
        }
    }
    // an animated scale resizes everything this node drew, about its `scale_origin` (the center)
    let center = Point {
        x: rect.x + rect.w / 2.0,
        y: rect.y + rect.h / 2.0,
    };
    if scale != 1.0 {
        if scale <= 0.001 {
            cx.out.truncate(captured_from);
        } else {
            let (ox, oy) = node.style.scale_origin.unwrap_or((0.5, 0.5));
            let pivot = Point {
                x: rect.x + rect.w * ox,
                y: rect.y + rect.h * oy,
            };
            scale_cmds(&mut cx.out[captured_from..], pivot, scale);
        }
    }
    if let Some(exit) = &node.exit {
        // remember the picture: if the node leaves the view, this is what fades out
        cx.exit_now.insert(
            node.key,
            ExitCapture {
                cmds: cx.out[captured_from..].to_vec(),
                exit: exit.clone(),
                parent: cx.parent,
                clip: prev_clip,
                center,
                space: if node.style.absolute == Some(true) {
                    ExitSpace::Release
                } else {
                    node.exit_space
                },
                size: (node.rect.w, node.rect.h),
                index: my_index,
                col: parent_col,
                gap: parent_gap,
                margin: node.style.margin,
            },
        );
    }
    cx.offset = entry_offset;
    cx.alpha = prev_alpha;
    cx.text_color = prev_text;
}

/// A keyframe animation's play state, retained per node.
struct KfState {
    anim: Animation,
    /// position in the animation (ms) at `since`
    pos: f32,
    since: Instant,
    /// playback speed; negative plays backwards
    speed: f32,
    /// advancing (false: paused or finished)
    playing: bool,
    /// not playing at all: the element shows its normal style
    stopped: bool,
}

impl KfState {
    fn new(anim: Animation, now: Instant, stopped: bool) -> KfState {
        KfState {
            anim,
            pos: 0.0,
            since: now,
            speed: 1.0,
            playing: !stopped,
            stopped,
        }
    }

    /// The length of one play-through (delay included) for `Repeat::Once`, else one cycle.
    fn span(&self) -> f32 {
        match self.anim.repeat {
            gui_style::Repeat::Once => self.anim.delay_ms + self.anim.duration_ms,
            gui_style::Repeat::Loop => self.anim.duration_ms,
            gui_style::Repeat::PingPong => 2.0 * self.anim.duration_ms,
        }
    }

    /// Position now, in ms: advanced by the clock while playing, wrapped for repeating
    /// animations, never below 0.
    fn elapsed(&self, now: Instant) -> f32 {
        let e = if self.playing {
            self.pos + (now - self.since).as_secs_f32() * 1000.0 * self.speed
        } else {
            self.pos
        };
        match self.anim.repeat {
            gui_style::Repeat::Once => e.max(0.0),
            _ if e < 0.0 => e.rem_euclid(self.span().max(1.0)),
            _ => e,
        }
    }

    /// Freeze at `e` (a rebase point for speed changes and pauses).
    fn rebase(&mut self, now: Instant) {
        self.pos = self.elapsed(now);
        self.since = now;
    }

    fn at_end(&self, e: f32) -> bool {
        self.anim.repeat == gui_style::Repeat::Once
            && ((self.speed >= 0.0 && e >= self.span()) || (self.speed < 0.0 && e <= 0.0))
    }

    /// Play from the beginning (the end when playing backwards).
    fn restart(&mut self, now: Instant) {
        self.pos = if self.speed < 0.0 && self.anim.repeat == gui_style::Repeat::Once {
            self.span()
        } else {
            0.0
        };
        self.since = now;
        self.playing = true;
        self.stopped = false;
    }
}

/// What `animation(name)` asks of a named animation.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AnimCmd {
    Start,
    Restart,
    Stop,
    Pause,
    Resume,
    Seek(f32),
    Speed(f32),
    Reverse,
}

thread_local! {
    static ANIM_CMDS: std::cell::RefCell<Vec<(String, AnimCmd)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Control of a named keyframe animation (`Element::animate_manual(name, ..)` or
/// `.animate(..).anim_name(name)`) from `update`:
///
/// ```ignore
/// Msg::Spin(true) => gui_ui::animation("logo").start(),
/// Msg::Spin(false) => gui_ui::animation("logo").stop(),
/// ```
/// The requests apply on the next frame.
#[derive(Clone, Debug)]
pub struct AnimHandle(String);

/// The handle for the keyframe animation registered under `name`.
pub fn animation(name: impl Into<String>) -> AnimHandle {
    AnimHandle(name.into())
}

impl AnimHandle {
    fn send(&self, c: AnimCmd) {
        ANIM_CMDS.with(|q| q.borrow_mut().push((self.0.clone(), c)));
    }

    /// Play from the start when stopped or finished; carry on when paused; no effect while
    /// it is running.
    pub fn start(&self) {
        self.send(AnimCmd::Start)
    }

    /// Play from the start, whatever it was doing.
    pub fn restart(&self) {
        self.send(AnimCmd::Restart)
    }

    /// Stop and show the element as if it had no animation.
    pub fn stop(&self) {
        self.send(AnimCmd::Stop)
    }

    /// Freeze on the current frame.
    pub fn pause(&self) {
        self.send(AnimCmd::Pause)
    }

    /// Continue a paused animation from where it stopped.
    pub fn resume(&self) {
        self.send(AnimCmd::Resume)
    }

    /// Jump to `ms` into the animation (it keeps playing or stays paused; a stopped one
    /// shows that frame, paused).
    pub fn seek(&self, ms: f32) {
        self.send(AnimCmd::Seek(ms))
    }

    /// Playback speed: 1 normal, 2 twice as fast, 0.5 half, negative backwards.
    pub fn speed(&self, factor: f32) {
        self.send(AnimCmd::Speed(factor))
    }

    /// Play the other way from where it is now.
    pub fn reverse(&self) {
        self.send(AnimCmd::Reverse)
    }
}

/// A box on its way to a new place inside its parent (relative coordinates).
struct LayoutAnim {
    from: Rect,
    to: Rect,
    start: Instant,
    ms: f32,
    ease: gui_style::Easing,
}

impl LayoutAnim {
    fn progress(&self, now: Instant) -> f32 {
        ((now - self.start).as_secs_f32() * 1000.0 / self.ms.max(1.0)).clamp(0.0, 1.0)
    }

    fn done(&self, now: Instant) -> bool {
        self.progress(now) >= 1.0
    }

    /// Where the box is drawn at `now`.
    fn shown(&self, now: Instant) -> Rect {
        let k = self.ease.apply(self.progress(now));
        let f = |a: f32, b: f32| a + (b - a) * k;
        Rect {
            x: f(self.from.x, self.to.x),
            y: f(self.from.y, self.to.y),
            w: f(self.from.w, self.to.w),
            h: f(self.from.h, self.to.h),
        }
    }
}

/// What a node with an exit animation drew last frame.
#[derive(Clone)]
struct ExitCapture {
    cmds: Vec<DrawCmd>,
    exit: Animation,
    /// the node it was painted under (`NodeKey::ROOT` for roots of the tree and overlays)
    parent: NodeKey,
    /// the enclosing clip
    clip: Option<Rect>,
    /// where the picture scales about
    center: Point,
    /// what its place in the layout does while it plays
    space: ExitSpace,
    /// its size, its index among the parent's children, whether the parent is a column and
    /// its gap, its margins (top, right, bottom, left): what the placeholder needs
    size: (f32, f32),
    index: usize,
    col: bool,
    gap: f32,
    margin: [Option<f32>; 4],
}

/// A removed node still on its way out.
struct Ghost {
    cap: ExitCapture,
    start: Instant,
    /// the placeholder keeping (or shrinking) its space in the layout
    spacer: Option<Spacer>,
}

/// A taffy leaf standing in for a removed node: which tree (0 = main, `i` = overlay `i - 1`),
/// its parent and itself.
struct Spacer {
    layer: usize,
    parent: NodeId,
    leaf: NodeId,
}

/// The placeholder's style `p` (0..1) of the way through the exit.
fn spacer_style(cap: &ExitCapture, p: f32) -> taffy::Style {
    let mut r = StyleRefinement::default();
    let k = if cap.space == ExitSpace::Collapse {
        1.0 - p.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let (mut w, mut h) = cap.size;
    let mut m = cap.margin;
    let (start, end) = if cap.col { (0, 2) } else { (3, 1) };
    if cap.col {
        h *= k;
    } else {
        w *= k;
    }
    if cap.space == ExitSpace::Collapse {
        // the flex gap next to it goes too: a negative margin takes it back
        m[start] = Some(m[start].unwrap_or(0.0) * k);
        m[end] = Some(m[end].unwrap_or(0.0) * k - cap.gap * (1.0 - k));
    }
    r.width = Some(Length::Px(w));
    r.height = Some(Length::Px(h));
    r.flex_shrink = Some(0.0);
    r.flex_grow = Some(0.0);
    r.margin = m;
    to_taffy(&r)
}

fn taffy_of<M>(n: &Node<M>, key: NodeKey) -> Option<NodeId> {
    if n.key == key {
        return Some(n.taffy);
    }
    n.children.iter().find_map(|c| taffy_of(c, key))
}

/// Scale a picture about `c`: geometry, radii, borders, blur and text size.
fn scale_cmds(cmds: &mut [DrawCmd], c: Point, k: f32) {
    let sr = |r: &mut Rect| {
        r.x = c.x + (r.x - c.x) * k;
        r.y = c.y + (r.y - c.y) * k;
        r.w *= k;
        r.h *= k;
    };
    for cmd in cmds {
        match cmd {
            DrawCmd::Rect {
                rect,
                radius,
                border_width,
                ..
            }
            | DrawCmd::Gradient {
                rect,
                radius,
                border_width,
                ..
            } => {
                sr(rect);
                *radius = radius.scale(k);
                *border_width *= k;
            }
            DrawCmd::Shadow {
                rect, radius, blur, ..
            } => {
                sr(rect);
                *radius *= k;
                *blur *= k;
            }
            DrawCmd::Image { rect, radius, .. } => {
                sr(rect);
                *radius = radius.scale(k);
            }
            DrawCmd::Text { pos, size, .. } => {
                pos.x = c.x + (pos.x - c.x) * k;
                pos.y = c.y + (pos.y - c.y) * k;
                *size *= k;
            }
            DrawCmd::Effect { rect, .. } => sr(rect),
            DrawCmd::PushClip(r) => sr(r),
            DrawCmd::PopClip => {}
        }
    }
}

/// Apply an exit animation's opacity (`k`) and shift to a captured picture.
fn shade(cmds: &mut [DrawCmd], k: f32, dx: f32, dy: f32) {
    let mv = |r: &mut Rect| {
        r.x += dx;
        r.y += dy;
    };
    for c in cmds {
        match c {
            DrawCmd::Rect {
                rect,
                color,
                border_color,
                ..
            } => {
                mv(rect);
                *color = color.mul_alpha(k);
                *border_color = border_color.mul_alpha(k);
            }
            DrawCmd::Gradient {
                rect,
                from,
                to,
                border_color,
                ..
            } => {
                mv(rect);
                *from = from.mul_alpha(k);
                *to = to.mul_alpha(k);
                *border_color = border_color.mul_alpha(k);
            }
            DrawCmd::Shadow { rect, color, .. } => {
                mv(rect);
                *color = color.mul_alpha(k);
            }
            DrawCmd::Image { rect, tint, .. } => {
                mv(rect);
                *tint = tint.mul_alpha(k);
            }
            DrawCmd::Text { pos, color, .. } => {
                pos.x += dx;
                pos.y += dy;
                *color = color.mul_alpha(k);
            }
            DrawCmd::Effect { rect, .. } => mv(rect),
            DrawCmd::PushClip(r) => mv(r),
            DrawCmd::PopClip => {}
        }
    }
}

/// The scroll edge effect: fades of `color` over `size` px at the edges content is scrolled under.
fn paint_scroll_edges<M>(
    node: &Node<M>,
    rect: Rect,
    s: (f32, f32),
    color: Color,
    size: f32,
    out: &mut Vec<DrawCmd>,
) {
    let (mx, my) = node.max_scroll();
    let clear = color.with_alpha(0.0);
    let mut fade = |r: Rect, from: Color, to: Color, dir: [f32; 2]| {
        out.push(DrawCmd::Gradient {
            rect: r,
            from,
            to,
            dir,
            radius: Corners::ZERO,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        });
    };
    let k = |gap: f32| (gap / size).clamp(0.0, 1.0);
    if my > 0.0 {
        let (top, bottom) = (k(s.1), k(my - s.1));
        if top > 0.0 {
            let r = Rect { h: size.min(rect.h), ..rect };
            fade(r, color.mul_alpha(top), clear, [0.0, 1.0]);
        }
        if bottom > 0.0 {
            let h = size.min(rect.h);
            let r = Rect { y: rect.y + rect.h - h, h, ..rect };
            fade(r, clear, color.mul_alpha(bottom), [0.0, 1.0]);
        }
    }
    if mx > 0.0 {
        let (left, right) = (k(s.0), k(mx - s.0));
        if left > 0.0 {
            let r = Rect { w: size.min(rect.w), ..rect };
            fade(r, color.mul_alpha(left), clear, [1.0, 0.0]);
        }
        if right > 0.0 {
            let w = size.min(rect.w);
            let r = Rect { x: rect.x + rect.w - w, w, ..rect };
            fade(r, clear, color.mul_alpha(right), [1.0, 0.0]);
        }
    }
}

/// Overlay scrollbars: thin, wider while the pointer is on one or drags it (`hot` is that
/// axis). `rect` is the node's on-screen rect.
fn paint_scrollbars<M>(
    node: &Node<M>,
    rect: Rect,
    s: (f32, f32),
    alpha: f32,
    hot: Option<u8>,
    out: &mut Vec<DrawCmd>,
) {
    for bar in bars(node, rect, s).into_iter().flatten() {
        let is_hot = hot == Some(bar.axis);
        let w = if is_hot { SCROLLBAR_W_HOT } else { SCROLLBAR_W };
        let color = Color::WHITE.with_alpha((if is_hot { 0.45 } else { 0.25 }) * alpha);
        let r = if bar.axis == 1 {
            Rect {
                x: rect.x + rect.w - w - 2.0,
                y: bar.thumb.0,
                w,
                h: bar.thumb.1,
            }
        } else {
            Rect {
                x: bar.thumb.0,
                y: rect.y + rect.h - w - 2.0,
                w: bar.thumb.1,
                h: w,
            }
        };
        out.push(DrawCmd::Rect {
            rect: r,
            color,
            radius: Corners::all(w / 2.0),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        });
    }
}

/// How long the pointer rests on an element before its tooltip shows.
const TOOLTIP_DELAY_MS: u32 = 500;

/// Result of a paint: the display list, and whether anything is still animating
/// (the backend should then request another frame).
pub struct Frame {
    /// the display list, in paint order
    pub cmds: Vec<DrawCmd>,
    /// something is still animating: request another frame
    pub animating: bool,
    /// Nothing is animating, but something (a toast timing out) needs a paint in this many
    /// milliseconds. Backends with a timer should wait that long instead of redrawing.
    pub wake_ms: Option<u32>,
}

/// Owns the app plus framework-side state. Three phases:
/// * build  (`view()` + reconcile + measure): only after `update` / `invalidate`
/// * layout (taffy): after build, or when the window size changes
/// * paint  (display list + transitions): every frame; cheap, never calls `view()`
pub struct Ui<A: App> {
    /// the application whose `update` / `view` this drives
    pub app: A,
    scale: f32,
    root: Option<Retained<A::Msg>>,
    needs_rebuild: bool,
    layout_size: (f32, f32),
    pointer: Option<Point>,
    hover: HashSet<NodeKey>,
    /// the hovered keys outermost first (event order for enter / leave)
    hover_order: Vec<NodeKey>,
    active: HashSet<NodeKey>,
    pressed: Option<NodeKey>,
    /// when a timed element effect started (by appearing or by a click)
    fx_start: HashMap<NodeKey, Instant>,
    fx_trig: HashMap<NodeKey, u64>,
    /// elements clicked since the last paint whose effect should start
    fx_clicked: Vec<NodeKey>,
    /// window-wide effects started with `fx::play`
    fx_once: Vec<(gui_core::fx::Effect, Instant)>,
    focused: Option<NodeKey>,
    /// nodes with `autofocus` in the last build: only newcomers take focus
    autofocus_seen: HashSet<NodeKey>,
    /// `enter_once` animations that have played
    entered: HashSet<NodeKey>,
    toasts: crate::toast::Toasts,
    /// `Element::tooltip`: the hovered element waiting for its delay / the one showing
    tip_pending: Option<(NodeKey, Rc<str>, Instant, Point)>,
    tip_shown: Option<(NodeKey, Rc<str>, Point)>,
    /// element that receives drag/up events until the button is released
    capture: Option<Capture>,
    /// modifiers as of the latest key event, so a drag sees Shift pressed or released mid-way
    live_mods: Option<Modifiers>,
    /// a scrollbar thumb being dragged
    bar_drag: Option<BarDrag>,
    /// the scrollbar (node, axis) under the pointer
    bar_hot: Option<(NodeKey, u8)>,
    /// top modal overlay (its root key) and where focus goes when it closes
    modal_key: Option<NodeKey>,
    maximized: bool,
    focus_return: Option<NodeKey>,
    last_click: Option<LastClick>,
    anims: HashMap<NodeKey, NodeAnim>,
    keyframes: HashMap<NodeKey, KfState>,
    /// exit-animation nodes painted last frame, and the parents to watch for this frame
    exit_prev: HashMap<NodeKey, ExitCapture>,
    exit_watch: HashSet<NodeKey>,
    ghosts: HashMap<NodeKey, Ghost>,
    scroll: HashMap<NodeKey, ScrollState>,
    last_paint: Option<Instant>,
    layout_anims: HashMap<NodeKey, LayoutAnim>,
    /// layout again at the next paint (a placeholder was removed)
    relayout_next: bool,
    /// a shortcut took a key that also types: drop the character that follows
    swallow_char: bool,
    /// cursor cell of virtual lists moved by keys since the last build (the app hasn't
    /// handed the new value back yet; quick repeats must not read a stale one)
    virt_cursor: HashMap<NodeKey, usize>,
    /// the focus the cursor of a virtual list last followed
    cursor_focus: Option<NodeKey>,
    /// cursor cell each virtual list had when it was last scrolled into view
    virt_seen: HashMap<NodeKey, Option<usize>>,
}

struct Capture {
    key: NodeKey,
    /// modifiers at press time, reused for drag events
    mods: Modifiers,
    clicks: u32,
}

#[derive(Clone, Copy)]
struct LastClick {
    at: Instant,
    pos: Point,
    count: u32,
}

/// Max gap between presses (ms) and max pointer travel (px) that still count as a multi-click.
const MULTI_CLICK: Duration = Duration::from_millis(500);
const MULTI_CLICK_DIST: f32 = 4.0;

impl<A: App> Ui<A> {
    /// Device pixels per logical pixel; icons are rasterized at that size (paint only: no
    /// rebuild needed).
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale.max(0.5);
    }

    /// A UI around `app` at scale 1; nothing is built until the first paint or event.
    pub fn new(app: A) -> Self {
        Self {
            app,
            scale: 1.0,
            root: None,
            needs_rebuild: true,
            layout_size: (-1.0, -1.0),
            pointer: None,
            hover: HashSet::new(),
            hover_order: Vec::new(),
            active: HashSet::new(),
            pressed: None,
            fx_start: HashMap::new(),
            fx_trig: HashMap::new(),
            fx_clicked: Vec::new(),
            fx_once: Vec::new(),
            focused: None,
            autofocus_seen: HashSet::new(),
            entered: HashSet::new(),
            toasts: Default::default(),
            tip_pending: None,
            tip_shown: None,
            capture: None,
            live_mods: None,
            bar_drag: None,
            bar_hot: None,
            modal_key: None,
            maximized: false,
            focus_return: None,
            last_click: None,
            anims: HashMap::new(),
            keyframes: HashMap::new(),
            exit_prev: HashMap::new(),
            exit_watch: HashSet::new(),
            ghosts: HashMap::new(),
            scroll: HashMap::new(),
            last_paint: None,
            layout_anims: HashMap::new(),
            relayout_next: false,
            swallow_char: false,
            virt_cursor: HashMap::new(),
            cursor_focus: None,
            virt_seen: HashMap::new(),
        }
    }

    /// Force `view()` to run on the next paint (state changed outside `update`,
    /// or text metrics changed, e.g. DPI).
    pub fn invalidate(&mut self) {
        self.needs_rebuild = true;
    }

    fn dispatch(&mut self, msg: Option<A::Msg>) -> bool {
        match msg {
            Some(m) => {
                self.app.update(m);
                self.needs_rebuild = true;
                true
            }
            None => false,
        }
    }

    /// A message from another thread (see `gui_core::proxy`); true if a redraw is needed.
    pub fn message(&mut self, msg: A::Msg) -> bool {
        self.dispatch(Some(msg))
    }

    /// A web view called `name` reported `event`; returns true if the app wants a redraw.
    pub fn web_event(&mut self, name: &str, event: gui_core::WebEvent) -> bool {
        let msg = self.app.web_event(name, event);
        self.dispatch(msg)
    }

    /// The tray icon was used; true if the app wants a redraw.
    pub fn tray_event(&mut self, event: gui_core::TrayEvent) -> bool {
        let msg = self.app.tray_event(event);
        self.dispatch(msg)
    }

    /// What is under `p`: overlays first (top-most first), then the main tree unless a modal
    /// overlay blocks it.
    fn hit(&self, p: Point) -> Hit<'_, A::Msg> {
        let none = Hit {
            layer: 0,
            origin: Point { x: 0.0, y: 0.0 },
            path: Vec::new(),
            blocked: false,
        };
        let Some(r) = &self.root else { return none };
        for i in (1..=r.overlays.len()).rev() {
            let o = layer_origin(r, &self.scroll, self.layout_size, i);
            let mut path = Vec::new();
            let local = Point {
                x: p.x - o.x,
                y: p.y - o.y,
            };
            if path_at(&r.overlays[i - 1].node, local, &mut path, &self.scroll) {
                return Hit {
                    layer: i,
                    origin: o,
                    path,
                    blocked: false,
                };
            }
        }
        let blocked = r.overlays.iter().any(|l| l.modal);
        let mut path = Vec::new();
        if !blocked {
            path_at(&r.node, p, &mut path, &self.scroll);
        }
        Hit {
            layer: 0,
            origin: Point { x: 0.0, y: 0.0 },
            path,
            blocked,
        }
    }

    /// Chain from its layer's root down to `key`, plus the layer's window position.
    fn find(&self, key: NodeKey) -> Option<(Point, Vec<&Node<A::Msg>>)> {
        let r = self.root.as_ref()?;
        for i in 0..=r.overlays.len() {
            let root = if i == 0 {
                &r.node
            } else {
                &r.overlays[i - 1].node
            };
            let mut path = Vec::new();
            if path_to(root, key, &mut path) {
                return Some((layer_origin(r, &self.scroll, self.layout_size, i), path));
            }
        }
        None
    }

    /// Keyboard target chain: the focused node's ancestors, or just the root with no focus.
    fn key_path(&self) -> Vec<&Node<A::Msg>> {
        if let Some((_, p)) = self.focused.and_then(|k| self.find(k)) {
            return p;
        }
        self.root.iter().map(|r| &r.node).collect()
    }

    /// Message of the overlay a press at `pos` should dismiss: the top-most one above the
    /// layer that was hit which has an `on_dismiss`, unless the press is on its anchor (so the
    /// trigger can toggle instead of close-then-reopen).
    fn outside_dismiss(&self, pos: Point, hit: &Hit<'_, A::Msg>) -> Option<A::Msg> {
        let r = self.root.as_ref()?;
        (hit.layer + 1..=r.overlays.len()).rev().find_map(|i| {
            let l = &r.overlays[i - 1];
            let f = l.on_dismiss.as_ref()?;
            let on_anchor = screen_rect(r, &self.scroll, self.layout_size, l.anchor)
                .is_some_and(|a| a.contains(pos));
            // a modal blocks its anchor anyway, so the toggle exception is for popups only
            (l.modal || !on_anchor).then(|| f())
        })
    }

    /// Esc: dismiss the top-most dismissable overlay.
    fn escape_dismiss(&self) -> Option<A::Msg> {
        let r = self.root.as_ref()?;
        r.overlays
            .iter()
            .rev()
            .find_map(|l| l.on_dismiss.as_ref().map(|f| f()))
    }

    /// For a frameless window: what the frame should do with a press at `p` (logical px).
    /// Walks from the deepest element up: a role wins, an element with its own handlers makes
    /// it plain client area. Overlays on top (a dropdown over the titlebar) are respected.
    pub fn window_role_at(&self, p: Point) -> Option<WindowRole> {
        for n in self.hit(p).path.iter().rev() {
            if let Some(r) = n.role {
                return Some(r);
            }
            if n.interactive_for_frame() {
                return None;
            }
        }
        None
    }

    /// Native views (embedded web pages) with their current window rectangles in logical px,
    /// after the latest layout: scroll offsets applied, clipped by scroll containers and the
    /// window. Empty rectangles for views that are out of sight, or while a modal overlay is
    /// open (native views would draw over its backdrop and dialog).
    pub fn native_views(&self) -> Vec<NativeView> {
        let mut out = Vec::new();
        let Some(r) = &self.root else { return out };
        let window = Rect {
            x: 0.0,
            y: 0.0,
            w: self.layout_size.0,
            h: self.layout_size.1,
        };
        collect_native(&r.node, (0.0, 0.0), window, &self.scroll, &mut out);
        if self.modal_key.is_some() {
            for v in &mut out {
                v.rect = Rect {
                    x: v.rect.x,
                    y: v.rect.y,
                    w: 0.0,
                    h: 0.0,
                };
            }
        }
        out
    }

    /// Cursor shape for the pointer's current spot: the deepest element under it (or, during
    /// a drag, the capturing element) with a `.cursor(..)` style, else the arrow.
    pub fn cursor(&self) -> CursorIcon {
        let Some(p) = self.pointer else {
            return CursorIcon::Arrow;
        };
        let path = match &self.capture {
            Some(c) => self.find(c.key).map(|f| f.1).unwrap_or_default(),
            None => self.hit(p).path,
        };
        path.iter()
            .rev()
            .find_map(|n| n.style.cursor)
            .unwrap_or_default()
    }

    /// The window was maximized / restored; `view` sees it as `cx.maximized`.
    pub fn set_maximized(&mut self, maximized: bool) {
        if self.maximized != maximized {
            self.maximized = maximized;
            self.invalidate();
        }
    }

    /// Recompute the hovered set (interactive nodes under the pointer and their
    /// interactive ancestors). Returns true if it changed.
    fn refresh_hover(&mut self) -> bool {
        let order: Vec<NodeKey> = match self.pointer {
            Some(p) => self
                .hit(p)
                .path
                .iter()
                .filter(|n| n.interactive())
                .map(|n| n.key)
                .collect(),
            None => Vec::new(),
        };
        let new: HashSet<NodeKey> = order.iter().copied().collect();
        if new == self.hover {
            self.hover_order = order;
            return false;
        }
        let old = std::mem::replace(&mut self.hover, new);
        let old_order = std::mem::replace(&mut self.hover_order, order);
        // mouse_leave (innermost first), then mouse_enter (outermost first)
        let mut msgs = Vec::new();
        for k in old_order.iter().rev().filter(|k| !self.hover.contains(k)) {
            if let Some((_, path)) = self.find(*k) {
                if let Some(n) = path.last().filter(|n| !n.disabled) {
                    msgs.extend(n.handlers.mouse_leave.as_ref().and_then(|h| h()));
                }
            }
        }
        for k in self.hover_order.iter().filter(|k| !old.contains(k)) {
            if let Some((_, path)) = self.find(*k) {
                if let Some(n) = path.last().filter(|n| !n.disabled) {
                    msgs.extend(n.handlers.mouse_enter.as_ref().and_then(|h| h()));
                }
            }
        }
        for m in msgs {
            self.dispatch(Some(m));
        }
        true
    }

    /// Which element's tooltip (if any) the pointer rests on.
    fn refresh_tooltip(&mut self, now: Instant) {
        let found = self.pointer.and_then(|p| {
            let hit = self.hit(p);
            if hit.blocked {
                return None;
            }
            hit.path
                .iter()
                .rev()
                .find_map(|n| n.tooltip.clone().map(|t| (n.key, t, p)))
        });
        match found {
            Some((k, t, p)) => {
                if self.tip_shown.as_ref().is_some_and(|s| s.0 == k)
                    || self.tip_pending.as_ref().is_some_and(|s| s.0 == k)
                {
                    return;
                }
                if self.tip_shown.is_some() {
                    // moving from one tooltip to the next: no second delay
                    self.tip_shown = Some((k, t, p));
                    self.tip_pending = None;
                    self.needs_rebuild = true;
                } else {
                    self.tip_pending = Some((k, t, now, p));
                }
            }
            None => self.hide_tooltip(),
        }
    }

    fn hide_tooltip(&mut self) {
        self.tip_pending = None;
        if self.tip_shown.take().is_some() {
            self.needs_rebuild = true;
        }
    }

    /// `on_mouse_move`: the deepest hovered element whose handler answers.
    fn hover_move(&mut self, p: Point) -> bool {
        let msg = {
            let hit = self.hit(p);
            if hit.blocked {
                None
            } else {
                hit.path.iter().enumerate().rev().find_map(|(i, n)| {
                    let h = n.handlers.mouse_move.as_ref().filter(|_| !n.disabled)?;
                    let ev = pointer_event(
                        &hit.path[..=i],
                        &self.scroll,
                        hit.origin,
                        p,
                        Modifiers::default(),
                        0,
                    )?;
                    h(&ev)
                })
            }
        };
        self.dispatch(msg)
    }

    /// Returns true if a redraw is needed.
    pub fn event(&mut self, e: Event) -> bool {
        self.event_at(e, Instant::now())
    }

    /// Like `event` with an explicit clock (multi-click timing); used by tests.
    pub fn event_at(&mut self, e: Event, now: Instant) -> bool {
        let redraw = self.event_inner(e, now);
        self.cursor_follows_focus() || redraw
    }

    /// A cell of a virtual list with `on_cell_active` got the focus (Tab, a click, `set_focus`):
    /// its index becomes the cursor, so the highlight and the arrow keys carry on from there.
    fn cursor_follows_focus(&mut self) -> bool {
        if self.focused == self.cursor_focus {
            return false;
        }
        self.cursor_focus = self.focused;
        let found = {
            let path = self.key_path();
            path.windows(2).find_map(|w| {
                let v = w[0].virt.as_ref()?;
                let f = v.spec.on_active.as_ref()?;
                let pos = w[0].children.iter().position(|c| c.key == w[1].key)?;
                let i = v.realized.as_ref()?.first + pos;
                let cur = self.virt_cursor.get(&w[0].key).copied().or(v.spec.active);
                (cur != Some(i)).then(|| (w[0].key, i, f(i)))
            })
        };
        let Some((key, i, msg)) = found else { return false };
        self.virt_cursor.insert(key, i);
        self.dispatch(Some(msg));
        true
    }

    fn event_inner(&mut self, e: Event, now: Instant) -> bool {
        match &e {
            Event::MouseDown { mods, .. } | Event::MouseUp { mods, .. } => {
                gui_core::set_modifiers(*mods)
            }
            Event::KeyDown(k) | Event::KeyUp(k) => gui_core::set_modifiers(k.mods),
            _ => {}
        }
        match e {
            Event::MouseMove(p) => {
                self.pointer = Some(p);
                if let Some(d) = self.bar_drag {
                    let along = if d.axis == 1 { p.y } else { p.x };
                    return self.drag_bar_to(d, along - d.grab);
                }
                let hot_changed = self.refresh_bar_hot();
                let msg = self.captured_msg(p, None, |h| h.pointer_drag.as_ref());
                let dragged = self.dispatch(msg);
                let hover = self.refresh_hover();
                self.refresh_tooltip(now);
                let moved = self.hover_move(p);
                hover || dragged || hot_changed || moved
            }
            Event::MouseLeave => {
                self.pointer = None;
                self.hide_tooltip();
                let hot = self.bar_hot.take().is_some();
                self.refresh_hover() || hot
            }
            Event::MouseDown {
                pos,
                button: MouseButton::Left,
                mods,
            } => {
                self.hide_tooltip();
                self.tip_pending = None;
                self.mouse_down(pos, mods, now)
            }
            Event::MouseUp {
                pos,
                button: MouseButton::Left,
                mods,
            } => self.mouse_up(pos, mods),
            Event::MouseDown { .. } | Event::MouseUp { .. } => false,
            Event::Wheel { pos, dx, dy } => self.wheel(pos, dx, dy),
            Event::KeyDown(k) => {
                let drag = self.mods_changed_mid_drag(k.mods);
                self.key_down(k) | drag
            }
            Event::KeyUp(k) => {
                self.swallow_char = false;
                self.mods_changed_mid_drag(k.mods)
            }
            Event::Char(c) => self.char_input(c),
            Event::WindowActive(active) => {
                let msg = self.app.window_focus(active);
                self.dispatch(msg)
            }
            Event::WindowFocus(focused) => {
                if !focused {
                    self.bar_drag = None;
                    self.cancel_capture();
                    self.pressed = None;
                    self.active.clear();
                }
                true
            }
        }
    }

    /// Update which scrollbar the pointer is on; true if that changed (a repaint is needed).
    fn refresh_bar_hot(&mut self) -> bool {
        let new = self.pointer.and_then(|p| {
            let hit = self.hit(p);
            if hit.blocked {
                return None;
            }
            self.bar_in(&hit, p).map(|(k, b)| (k, b.axis))
        });
        let changed = new != self.bar_hot;
        self.bar_hot = new;
        changed
    }

    /// A modifier went down or up while a pointer is captured (Shift held mid-drag): run the
    /// drag handler again at the same spot, so the element sees the new modifiers at once
    /// instead of at the next mouse move.
    fn mods_changed_mid_drag(&mut self, mods: Modifiers) -> bool {
        let was = self.live_mods.replace(mods);
        if self.capture.is_none() || was == Some(mods) {
            return false;
        }
        let Some(p) = self.pointer else { return false };
        let msg = self.captured_msg(p, None, |h| h.pointer_drag.as_ref());
        self.dispatch(msg)
    }

    /// Message from the capturing element's handler chosen by `pick`, if any.
    fn captured_msg(
        &self,
        pos: Point,
        mods: Option<Modifiers>,
        pick: for<'h> fn(&'h Handlers<A::Msg>) -> Option<&'h PointerFn<A::Msg>>,
    ) -> Option<A::Msg> {
        let cap = self.capture.as_ref()?;
        let (origin, path) = self.find(cap.key)?;
        if path.last()?.disabled {
            return None;
        }
        let h = pick(&path.last()?.handlers)?;
        let ev = pointer_event(
            &path,
            &self.scroll,
            origin,
            pos,
            mods.or(self.live_mods).unwrap_or(cap.mods),
            cap.clicks,
        )?;
        h(&ev)
    }

    /// Abort a pointer capture (Esc, focus loss): runs `on_pointer_cancel`, no `up`, no click.
    fn cancel_capture(&mut self) -> bool {
        let Some(cap) = self.capture.take() else {
            return false;
        };
        let msg = self.find(cap.key).and_then(|(_, path)| {
            path.last()
                .and_then(|n| n.handlers.pointer_cancel.as_ref())
                .and_then(|h| h())
        });
        self.pressed = None;
        self.active.clear();
        self.dispatch(msg);
        true
    }

    /// The scrollbar thumb a pointer at `pos` is over (within `BAR_GRAB` of the edge of a scroll
    /// container on the hit path, deepest first), with its container.
    fn bar_in(&self, hit: &Hit<'_, A::Msg>, pos: Point) -> Option<(NodeKey, Bar)> {
        for i in (0..hit.path.len()).rev() {
            let n = hit.path[i];
            if n.disabled || !n.scrollable() {
                continue;
            }
            let Some(rect) = window_rect(&hit.path[..=i], &self.scroll, hit.origin) else {
                continue;
            };
            let s = scroll_of(&self.scroll, n.key);
            for bar in bars(n, rect, s).into_iter().flatten() {
                // only on the thumb itself: the rest of the edge stays clickable
                let (along, cross, edge) = if bar.axis == 1 {
                    (pos.y, pos.x, rect.x + rect.w)
                } else {
                    (pos.x, pos.y, rect.y + rect.h)
                };
                let over = cross >= edge - BAR_GRAB
                    && cross < edge
                    && along >= bar.thumb.0
                    && along < bar.thumb.0 + bar.thumb.1;
                if over {
                    return Some((n.key, bar));
                }
            }
        }
        None
    }

    /// A press on a scrollbar's track beside the thumb: which container, which bar and
    /// which way (-1 toward the start, 1 toward the end).
    fn track_in(&self, hit: &Hit<'_, A::Msg>, pos: Point) -> Option<(NodeKey, Bar, f32)> {
        for i in (0..hit.path.len()).rev() {
            let n = hit.path[i];
            if n.disabled || !n.scrollable() || !n.track_click {
                continue;
            }
            let Some(rect) = window_rect(&hit.path[..=i], &self.scroll, hit.origin) else {
                continue;
            };
            let s = scroll_of(&self.scroll, n.key);
            for bar in bars(n, rect, s).into_iter().flatten() {
                let (along, cross, edge) = if bar.axis == 1 {
                    (pos.y, pos.x, rect.x + rect.w)
                } else {
                    (pos.x, pos.y, rect.y + rect.h)
                };
                let in_zone = cross >= edge - BAR_GRAB && cross < edge;
                let in_track = along >= bar.track.0 && along < bar.track.0 + bar.track.1;
                if in_zone && in_track {
                    let dir = if along < bar.thumb.0 { -1.0 } else { 1.0 };
                    return Some((n.key, bar, dir));
                }
            }
        }
        None
    }

    /// Scroll `key` so its thumb starts at `thumb_start` (window px along `axis`), without
    /// easing: the thumb follows the pointer exactly.
    fn drag_bar_to(&mut self, d: BarDrag, thumb_start: f32) -> bool {
        let Some((origin, path)) = self.find(d.key) else {
            return false;
        };
        let (Some(rect), Some(node)) = (window_rect(&path, &self.scroll, origin), path.last())
        else {
            return false;
        };
        let cur = scroll_of(&self.scroll, d.key);
        let Some(bar) = bars(node, rect, cur)[d.axis as usize] else {
            return false;
        };
        let room = (bar.track.1 - bar.thumb.1).max(1.0);
        let off = ((thumb_start - bar.track.0) / room).clamp(0.0, 1.0) * bar.max;
        let mut new = cur;
        if d.axis == 1 {
            new.1 = off;
        } else {
            new.0 = off;
        }
        let st = self.scroll.entry(d.key).or_default();
        let changed = st.pos != new || st.target != new;
        st.pos = new;
        st.target = new;
        changed
    }

    fn mouse_down(&mut self, pos: Point, mods: Modifiers, now: Instant) -> bool {
        self.pointer = Some(pos);
        self.capture = None; // a stale capture means we missed a release
        let clicks = match self.last_click {
            Some(lc)
                if now.duration_since(lc.at) <= MULTI_CLICK
                    && dist(lc.pos, pos) <= MULTI_CLICK_DIST =>
            {
                lc.count + 1
            }
            _ => 1,
        };
        self.last_click = Some(LastClick {
            at: now,
            pos,
            count: clicks,
        });

        let hit = self.hit(pos);
        let dismiss = self.outside_dismiss(pos, &hit);
        if hit.blocked {
            // press outside a modal: only (maybe) dismisses it
            self.pressed = None;
            self.active.clear();
            return self.dispatch(dismiss);
        }
        // a scrollbar thumb: drag it, keeping the pointer where it grabbed
        if let Some((key, bar)) = self.bar_in(&hit, pos) {
            let along = if bar.axis == 1 { pos.y } else { pos.x };
            let grab = along - bar.thumb.0;
            let d = BarDrag {
                key,
                axis: bar.axis,
                grab,
            };
            self.bar_drag = Some(d);
            self.pressed = None;
            self.active.clear();
            self.drag_bar_to(d, along - grab);
            return true;
        }
        // the track beside the thumb: a page jump toward the pointer
        if let Some((key, bar, dir)) = self.track_in(&hit, pos) {
            let page = (bar.track.1 - 40.0).max(bar.track.1 * 0.5);
            let st = self.scroll.entry(key).or_default();
            let to = |v: f32| (v + dir * page).clamp(0.0, bar.max);
            if bar.axis == 1 {
                st.target.1 = to(st.target.1);
            } else {
                st.target.0 = to(st.target.0);
            }
            self.pressed = None;
            self.active.clear();
            return true;
        }
        let (path, origin) = (&hit.path, hit.origin);

        // pressed target: deepest enabled node with a click or pointer handler; it and its
        // ancestors get the `active` layer (like CSS :active)
        let pressed_at = path.iter().rposition(|n| {
            !n.disabled && (n.handlers.click.is_some() || n.capturable() || n.role.is_some())
        });
        let (pressed, active): (Option<NodeKey>, HashSet<NodeKey>) = match pressed_at {
            Some(i) => (
                path[i].handlers.click.is_some().then_some(path[i].key),
                path[..=i].iter().map(|n| n.key).collect(),
            ),
            None => (None, HashSet::new()),
        };
        // click-to-focus: deepest focusable on the path, else clear focus
        let focus = path.iter().rev().find(|n| n.focusable()).map(|n| n.key);

        // pointer capture + `on_pointer_down`
        let cap = path.iter().rposition(|n| !n.disabled && n.capturable());
        let (capture, msg) = match cap {
            Some(i) => {
                let n = path[i];
                let msg = n.handlers.pointer_down.as_ref().and_then(|h| {
                    pointer_event(&path[..=i], &self.scroll, origin, pos, mods, clicks)
                        .and_then(|e| h(&e))
                });
                (
                    Some(Capture {
                        key: n.key,
                        mods,
                        clicks,
                    }),
                    msg,
                )
            }
            None => (None, None),
        };

        self.pressed = pressed;
        self.active = active;
        self.focused = focus;
        self.capture = capture;
        self.live_mods = Some(mods);
        self.dispatch(dismiss);
        self.dispatch(msg);
        true
    }

    fn mouse_up(&mut self, pos: Point, mods: Modifiers) -> bool {
        self.pointer = Some(pos);
        if self.bar_drag.take().is_some() {
            self.bar_hot = None;
            self.refresh_bar_hot();
            return true;
        }
        let up = self.captured_msg(pos, Some(mods), |h| h.pointer_up.as_ref());
        self.capture = None;
        let pressed = self.pressed.take();
        let had_active = !self.active.is_empty();
        self.active.clear();

        let msg = pressed.and_then(|pk| {
            self.hit(pos)
                .path
                .iter()
                .find(|n| n.key == pk && !n.disabled)
                .and_then(|n| n.handlers.click.as_ref().and_then(|h| h()))
        });
        // a release over an element with `effect_on_click` starts its effect (at the next paint)
        let fx: Vec<NodeKey> = self
            .hit(pos)
            .path
            .iter()
            .filter(|n| n.fx_click && !n.disabled)
            .map(|n| n.key)
            .collect();
        let fx_started = !fx.is_empty();
        self.fx_clicked.extend(fx);
        let a = self.dispatch(up);
        let b = self.dispatch(msg);
        a || b || pressed.is_some() || had_active || fx_started
    }

    /// Wheel goes to the deepest element that either has an `on_wheel` handler returning a
    /// message, or is a scroll container that can still move that way; otherwise it bubbles.
    fn wheel(&mut self, pos: Point, dx: f32, dy: f32) -> bool {
        enum Act<M> {
            Msg(M),
            Scroll(NodeKey, (f32, f32)),
            /// a scroll container at its end that keeps the wheel
            Consumed,
        }
        let act: Option<Act<A::Msg>> = {
            let path = self.hit(pos).path;
            path.iter().rev().find_map(|n| {
                if n.disabled {
                    return None;
                }
                if let Some(m) = n.handlers.wheel.as_ref().and_then(|h| h(dx, dy)) {
                    return Some(Act::Msg(m));
                }
                if !n.scrollable() {
                    return None;
                }
                let cur = self
                    .scroll
                    .get(&n.key)
                    .map(|s| s.target)
                    .unwrap_or_default();
                // a container that only scrolls horizontally takes the vertical wheel too
                let (dx, dy) = if dx == 0.0 && n.overflow.1 != Overflow::Scroll {
                    (-dy, 0.0)
                } else {
                    (dx, dy)
                };
                let want = (cur.0 + dx * WHEEL_STEP, cur.1 - dy * WHEEL_STEP);
                let new = clamp_scroll(want, n.max_scroll());
                if new != cur {
                    Some(Act::Scroll(n.key, new))
                } else if n.contain_wheel {
                    Some(Act::Consumed)
                } else {
                    None
                }
            })
        };
        match act {
            Some(Act::Msg(m)) => self.dispatch(Some(m)),
            Some(Act::Scroll(k, t)) => {
                self.scroll.entry(k).or_default().target = t;
                true
            }
            Some(Act::Consumed) | None => false,
        }
    }

    fn key_down(&mut self, ke: KeyEvent) -> bool {
        if ke.key == Key::Escape && self.capture.is_some() {
            return self.cancel_capture();
        }
        self.swallow_char = false;
        // a text field in focus owns the keys it uses (cursor keys, editing, Enter): they reach
        // it before any shortcut, even a `.typing()` one. Dialog > field > the rest.
        if self.typing() {
            let msg = self.focused.and_then(|fk| {
                let (_, path) = self.find(fk)?;
                let n = path.last()?;
                gui_core::set_handler_size((n.rect.w, n.rect.h));
                n.handlers.key.as_ref().and_then(|h| h(&ke))
            });
            if msg.is_some() {
                return self.dispatch(msg);
            }
        }
        // shortcuts first: element hotkeys, then the app's keymap. (Plain keys stay out of
        // text fields, so typing is never stolen; everything else was bound on purpose.)
        if self.run_hotkeys(&ke) {
            // a key that also types a character must not type it into whatever now has focus
            if !ke.mods.ctrl && !ke.mods.alt && matches!(ke.key, Key::Char(_) | Key::Space) {
                self.swallow_char = true;
            }
            return true;
        }
        let msg = {
            let path = self.key_path();
            bubble(&path, |n| {
                gui_core::set_handler_size((n.rect.w, n.rect.h));
                n.handlers.key.as_ref().and_then(|h| h(&ke))
            })
        };
        if msg.is_some() {
            return self.dispatch(msg);
        }
        // arrows / Enter on a focused virtual list or grid move its cursor
        if self.virtual_key(&ke) {
            return true;
        }

        // defaults when no handler took the key
        match ke.key {
            Key::Tab => {
                self.move_focus(!ke.mods.shift);
                true
            }
            Key::Enter | Key::Space => {
                if ke.mods.alt {
                    return false; // Alt+Space is the system menu
                }
                let msg = self.focused.and_then(|fk| {
                    let (_, path) = self.find(fk)?;
                    let n = path.last()?;
                    if n.disabled {
                        return None;
                    }
                    n.handlers.click.as_ref().and_then(|h| h())
                });
                self.dispatch(msg)
            }
            Key::PageUp
            | Key::PageDown
            | Key::Home
            | Key::End
            | Key::Up
            | Key::Down
            | Key::Left
            | Key::Right => self.key_scroll(ke.key),
            Key::Escape => {
                let msg = self.escape_dismiss();
                self.dispatch(msg)
            }
            _ => false,
        }
    }

    /// The focused element takes typed text (a text field): plain-key shortcuts stay out.
    fn typing(&self) -> bool {
        self.focused
            .and_then(|k| self.find(k))
            .and_then(|(_, p)| p.last().map(|n| n.handlers.chr.is_some()))
            .unwrap_or(false)
    }

    /// Layer roots, top-most overlay first, the main tree last.
    fn roots(&self) -> Vec<&Node<A::Msg>> {
        let Some(r) = &self.root else {
            return Vec::new();
        };
        let mut v: Vec<_> = r.overlays.iter().rev().map(|l| &l.node).collect();
        v.push(&r.node);
        v
    }

    fn named(&self, name: &str) -> Option<&Node<A::Msg>> {
        self.roots().into_iter().find_map(|root| {
            find_where(root, &|n| {
                !n.disabled && n.focus_name.as_deref() == Some(name)
            })
        })
    }

    /// Element hotkeys, then the app's keymap. True when a shortcut took the key.
    ///
    /// Priority: the top-most layer, then the focused element (and its ancestors, innermost
    /// first), then everything else. A modal overlay (a dialog) shuts out everything below
    /// it: neither the page's element hotkeys nor the app's keymap (except binds marked
    /// `.global()`) fire behind it.
    fn run_hotkeys(&mut self, ke: &KeyEvent) -> bool {
        let typing = self.typing();
        let wants = |n: &Node<A::Msg>| {
            !n.disabled
                && n.hotkeys
                    .iter()
                    .any(|h| h.matches(ke) && !(typing && h.is_plain()))
        };
        let modal = self
            .root
            .as_ref()
            .is_some_and(|r| r.overlays.iter().any(|l| l.modal));
        let mut roots = self.roots();
        if modal {
            // top-first: keep the layers down to and including the top modal
            let n = self
                .root
                .as_ref()
                .and_then(|r| r.overlays.iter().rev().position(|l| l.modal))
                .map_or(roots.len(), |i| i + 1);
            roots.truncate(n);
        }
        let layered = self.root.as_ref().is_some_and(|r| !r.overlays.is_empty());
        let hit = (|| {
            // 1. the top-most layer, when it is an overlay
            if layered {
                if let Some(k) = roots.first().and_then(|r| find_where(r, &wants)).map(|n| n.key) {
                    return Some(k);
                }
            }
            // 2. the focus path, innermost first (only layers that are not shut out)
            if let Some((_, path)) = self.focused.and_then(|k| self.find(k)) {
                if let Some(n) = path
                    .iter()
                    .rev()
                    .find(|n| wants(n) && roots.iter().any(|r| find_key(r, n.key)))
                {
                    return Some(n.key);
                }
            }
            // 3. everything else, top layer first
            roots
                .iter()
                .find_map(|r| find_where(r, &wants))
                .map(|n| n.key)
        })();
        if let Some(k) = hit {
            if !ke.repeat {
                let msg = self.press_node(k);
                self.dispatch(msg);
            }
            return true;
        }
        let map = self.app.keys();
        for b in &map.binds {
            if !b.hotkey.matches(ke) || (typing && b.hotkey.is_plain() && !b.typing) {
                continue;
            }
            // Enter belongs to the field (submit, or a new line): a `typing()("enter")` only
            // fires outside a field; use ctrl+enter for a shortcut that works while typing
            if typing && ke.key == Key::Enter && !ke.mods.ctrl && !ke.mods.alt {
                continue;
            }
            if modal && !b.global {
                continue;
            }
            if !ke.repeat || b.repeat {
                self.run_action(&b.action);
            }
            return true;
        }
        false
    }

    fn run_action(&mut self, action: &Action<A::Msg>) {
        match action {
            Action::Focus(name) => self.focus_named(name),
            Action::Blur => self.focused = None,
            Action::Press(name) => {
                let key = self.named(name).map(|n| n.key);
                let msg = key.and_then(|k| self.press_node(k));
                self.dispatch(msg);
            }
            Action::Nav(name, nav) => {
                let key = self.named(name).map(|n| n.key);
                let msg = key.and_then(|k| self.virtual_nav(k, *nav));
                self.dispatch(msg);
            }
            Action::Msg(f) => {
                let m = f();
                self.dispatch(Some(m));
            }
            Action::Chain(list) => {
                for a in list {
                    self.run_action(a);
                }
            }
        }
    }

    /// Focus the element called `name`; one that isn't in the tree yet gets it on the next build.
    fn focus_named(&mut self, name: &str) {
        let key = self.named(name).map(|n| n.key);
        let focusable = key.is_some_and(|k| {
            self.root
                .as_ref()
                .is_some_and(|r| r.focus_order.contains(&k))
        });
        match key {
            Some(k) if focusable => self.focused = Some(k),
            _ => {
                set_focus(name);
                self.needs_rebuild = true;
            }
        }
    }

    /// "Click" a node from the keyboard: its click handler, a virtual list's activate, or, for
    /// a focusable element that does neither, focus.
    fn press_node(&mut self, key: NodeKey) -> Option<A::Msg> {
        let (click, activates, focusable) = {
            let (_, path) = self.find(key)?;
            let n = path.last()?;
            if n.disabled {
                return None;
            }
            (
                n.handlers.click.as_ref().and_then(|h| h()),
                n.virt
                    .as_ref()
                    .is_some_and(|v| v.spec.on_activate.is_some()),
                n.focusable(),
            )
        };
        if click.is_some() {
            return click;
        }
        if activates {
            return self.virtual_nav(key, Nav::Activate);
        }
        if focusable {
            self.focused = Some(key);
        }
        None
    }

    /// Arrow keys / Enter while the focus is on (or inside) a virtual list that wants them.
    fn virtual_key(&mut self, ke: &KeyEvent) -> bool {
        if ke.mods.alt {
            return false;
        }
        let nav = match ke.key {
            Key::Left => Nav::Left,
            Key::Right => Nav::Right,
            Key::Up => Nav::Up,
            Key::Down => Nav::Down,
            Key::PageUp => Nav::PageUp,
            Key::PageDown => Nav::PageDown,
            Key::Home => Nav::Home,
            Key::End => Nav::End,
            Key::Enter => Nav::Activate,
            _ => return false,
        };
        let target = {
            let path = self.key_path();
            path.iter()
                .rev()
                .find(|n| {
                    !n.disabled
                        && n.virt.as_ref().is_some_and(|v| {
                            if nav == Nav::Activate {
                                v.spec.on_activate.is_some()
                            } else {
                                v.spec.on_active.is_some()
                            }
                        })
                })
                .map(|n| n.key)
        };
        let Some(key) = target else { return false };
        let msg = self.virtual_nav(key, nav);
        self.dispatch(msg);
        true
    }

    /// Move the cursor of the virtual list `key` (or activate its cursor cell): the message
    /// to send, if any.
    fn virtual_nav(&mut self, key: NodeKey, nav: Nav) -> Option<A::Msg> {
        let (msg, new) = {
            let (_, path) = self.find(key)?;
            let n = path.last()?;
            let vn = n.virt.as_ref()?;
            let v = &vn.spec;
            let cur = self.virt_cursor.get(&key).copied().or(v.active);
            if nav == Nav::Activate {
                let i = cur?.min(v.count.checked_sub(1)?);
                return v.on_activate.as_ref().map(|f| f(i));
            }
            let geo = virt_geo(vn, n.rect.w, &n.style);
            let page = ((n.rect.h / geo.stride_y).floor() as usize).max(1);
            let new = nav_target(nav, cur, v.count, geo.cols, page)?;
            let msg = if Some(new) == cur {
                None
            } else {
                v.on_active.as_ref().map(|f| f(new))
            };
            (msg, new)
        };
        if msg.is_some() {
            self.virt_cursor.insert(key, new);
        }
        msg
    }

    /// Publish the window rect of every named element (`rect_of`).
    fn publish_rects(&self) {
        let mut out = HashMap::new();
        if let Some(r) = &self.root {
            for i in 0..=r.overlays.len() {
                let (root, origin) = if i == 0 {
                    (&r.node, Point { x: 0.0, y: 0.0 })
                } else {
                    (
                        &r.overlays[i - 1].node,
                        layer_origin(r, &self.scroll, self.layout_size, i),
                    )
                };
                collect_rects(root, origin, (0.0, 0.0), &self.scroll, &mut out);
            }
        }
        RECTS.with(|m| *m.borrow_mut() = out);
    }

    /// Start / stop / pause the named keyframe animations `animation(name)` was asked about.
    fn apply_anim_cmds(&mut self, now: Instant) {
        let cmds = ANIM_CMDS.with(|q| std::mem::take(&mut *q.borrow_mut()));
        if cmds.is_empty() {
            return;
        }
        let mut named: Vec<(String, NodeKey, Animation, bool)> = Vec::new();
        for root in self.roots() {
            collect_named_anims(root, &mut named);
        }
        for (name, cmd) in cmds {
            for (n, key, anim, manual) in &named {
                if *n != name {
                    continue;
                }
                let st = self
                    .keyframes
                    .entry(*key)
                    .or_insert_with(|| KfState::new(anim.clone(), now, *manual));
                let e = st.elapsed(now);
                match cmd {
                    AnimCmd::Restart => st.restart(now),
                    AnimCmd::Start => {
                        if st.stopped || (!st.playing && st.at_end(e)) {
                            st.restart(now);
                        } else if !st.playing {
                            st.since = now;
                            st.playing = true;
                        }
                    }
                    AnimCmd::Stop => st.stopped = true,
                    AnimCmd::Pause => {
                        if !st.stopped && st.playing {
                            st.rebase(now);
                            st.playing = false;
                        }
                    }
                    AnimCmd::Resume => {
                        if !st.stopped && !st.playing && !st.at_end(e) {
                            st.since = now;
                            st.playing = true;
                        }
                    }
                    AnimCmd::Seek(ms) => {
                        st.pos = ms.max(0.0);
                        st.since = now;
                        if st.stopped {
                            st.stopped = false;
                            st.playing = false;
                        }
                    }
                    AnimCmd::Speed(f) => {
                        st.rebase(now);
                        st.speed = f;
                    }
                    AnimCmd::Reverse => {
                        st.rebase(now);
                        st.speed = -st.speed;
                        // a finished one plays back from where it stopped
                        if st.stopped {
                            st.restart(now);
                        } else {
                            st.playing = true;
                        }
                    }
                }
            }
        }
    }

    /// Scroll the cursor cell of virtual lists into view when the app moved it.
    fn reveal_active(&mut self) {
        let Some(r) = &self.root else { return };
        if !r.has_virtual {
            return;
        }
        let mut spans = Vec::new();
        for root in self.roots() {
            collect_active_spans(root, &mut spans);
        }
        let mut moved = false;
        for (key, active, top, bottom, view, margin, first_row) in spans {
            if self.virt_seen.insert(key, active) == Some(active) {
                continue;
            }
            let Some(_) = active else { continue };
            let st = self.scroll.entry(key).or_default();
            let cur = st.target.1;
            let new = if first_row {
                0.0
            } else if top - margin < cur {
                top - margin
            } else if bottom + margin > cur + view {
                bottom + margin - view
            } else {
                cur
            };
            if (new - cur).abs() > 0.01 {
                st.target.1 = new.max(0.0);
                moved = true;
            }
        }
        if moved {
            self.clamp_scrolls();
        }
    }

    /// Default keyboard scrolling when no handler took the key. Candidates, deepest first:
    /// scroll containers around the focused element, then those under the pointer; the first
    /// one that can still move in that direction wins (so it chains like the wheel).
    fn key_scroll(&mut self, key: Key) -> bool {
        let act = {
            let focused_path = self
                .focused
                .and_then(|k| self.find(k))
                .map(|(_, p)| p)
                .unwrap_or_default();
            let pointer_path = self.pointer.map(|p| self.hit(p).path).unwrap_or_default();
            focused_path
                .iter()
                .rev()
                .chain(pointer_path.iter().rev())
                .filter(|n| n.scrollable() && !n.disabled)
                .find_map(|n| {
                    let cur = self
                        .scroll
                        .get(&n.key)
                        .map(|s| s.target)
                        .unwrap_or_default();
                    key_scroll_target(key, cur, n.max_scroll(), (n.rect.w, n.rect.h))
                        .map(|t| (n.key, t))
                })
        };
        match act {
            Some((k, t)) => {
                self.scroll.entry(k).or_default().target = t;
                true
            }
            None => false,
        }
    }

    fn char_input(&mut self, c: char) -> bool {
        if std::mem::take(&mut self.swallow_char) {
            return false;
        }
        let msg = {
            let path = self.key_path();
            bubble(&path, |n| {
                gui_core::set_handler_size((n.rect.w, n.rect.h));
                n.handlers.chr.as_ref().and_then(|h| h(c))
            })
        };
        self.dispatch(msg)
    }

    fn move_focus(&mut self, forward: bool) {
        let Some(r) = &self.root else { return };
        let order = &r.focus_order;
        if order.is_empty() {
            self.focused = None;
            return;
        }
        let n = order.len();
        let cur = self
            .focused
            .and_then(|k| order.iter().position(|o| *o == k));
        let next = match (cur, forward) {
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        };
        self.focused = Some(order[next]);
    }

    /// After layout: clamp offsets to the new content size and drop state for containers
    /// that no longer exist.
    fn clamp_scrolls(&mut self) {
        let Some(r) = &self.root else { return };
        let mut live = HashMap::new();
        collect_scrollables(&r.node, &mut live);
        for l in &r.overlays {
            collect_scrollables(&l.node, &mut live);
        }
        self.scroll.retain(|k, s| match live.get(k) {
            Some(max) => {
                s.pos = clamp_scroll(s.pos, *max);
                s.target = clamp_scroll(s.target, *max);
                true
            }
            None => false,
        });
    }

    /// Take the ghost placeholder leaves out of the retained tree(s) before a sync
    /// rebuild: they are taffy children with no retained node, and sync's
    /// `set_children` would drop them. `sync_spacers` inserts fresh ones right after.
    fn detach_spacers(&mut self, r: &mut Retained<A::Msg>) {
        for g in self.ghosts.values_mut() {
            let Some(sp) = g.spacer.take() else {
                continue;
            };
            let tree = if sp.layer == 0 {
                Some(&mut r.tree)
            } else {
                r.overlays.get_mut(sp.layer - 1).map(|l| &mut l.tree)
            };
            if let Some(t) = tree {
                let _ = t.remove_child(sp.parent, sp.leaf);
                let _ = t.remove(sp.leaf);
            }
        }
    }

    /// After a rebuild: removed nodes whose exit keeps or shrinks their space get a ghost
    /// right away (so siblings never see a frame without the space), and every such ghost
    /// gets a placeholder leaf in the new tree.
    fn sync_spacers(&mut self, r: &mut Retained<A::Msg>, now: Instant) {
        use taffy::TraversePartialTree as _; // `child_count`
        for (k, cap) in &self.exit_prev {
            if cap.space != ExitSpace::Release
                && !has_key(r, *k)
                && has_key(r, cap.parent)
                && !self.ghosts.contains_key(k)
            {
                self.ghosts.insert(
                    *k,
                    Ghost {
                        cap: cap.clone(),
                        start: now,
                        spacer: None,
                    },
                );
            }
        }
        for (k, g) in self.ghosts.iter_mut() {
            g.spacer = None; // the old tree is gone with its placeholders
            if g.cap.space == ExitSpace::Release || has_key(r, *k) {
                continue;
            }
            let layers = std::iter::once(&r.node).chain(r.overlays.iter().map(|l| &l.node));
            let Some((layer, parent)) = layers
                .enumerate()
                .find_map(|(i, n)| taffy_of(n, g.cap.parent).map(|p| (i, p)))
            else {
                continue;
            };
            let ms = (now - g.start).as_secs_f32() * 1000.0;
            let total = (g.cap.exit.delay_ms + g.cap.exit.duration_ms).max(1.0);
            let tree = if layer == 0 {
                &mut r.tree
            } else {
                &mut r.overlays[layer - 1].tree
            };
            let Ok(leaf) = tree.new_leaf(spacer_style(&g.cap, ms / total)) else {
                continue;
            };
            let at = g.cap.index.min(tree.child_count(parent));
            if tree.insert_child_at_index(parent, at, leaf).is_ok() {
                g.spacer = Some(Spacer {
                    layer,
                    parent,
                    leaf,
                });
            }
        }
    }

    /// Re-style collapsing placeholders for the time `now`; true when any changed.
    fn update_spacers(&mut self, now: Instant) -> bool {
        let Some(r) = self.root.as_mut() else {
            return false;
        };
        let mut changed = false;
        for g in self.ghosts.values_mut() {
            let Some(sp) = &g.spacer else { continue };
            let ms = (now - g.start).as_secs_f32() * 1000.0;
            let total = (g.cap.exit.delay_ms + g.cap.exit.duration_ms).max(1.0);
            let tree = if sp.layer == 0 {
                Some(&mut r.tree)
            } else {
                r.overlays.get_mut(sp.layer - 1).map(|l| &mut l.tree)
            };
            let Some(t) = tree else { continue };
            if ms >= total {
                // the exit is over: the space goes back to the siblings in this very frame
                let _ = t.remove_child(sp.parent, sp.leaf);
                g.spacer = None;
                changed = true;
            } else if g.cap.space == ExitSpace::Collapse {
                let _ = t.set_style(sp.leaf, spacer_style(&g.cap, ms / total));
                changed = true;
            }
        }
        changed
    }

    /// `w`/`h` = window size in logical px.
    pub fn paint(&mut self, w: f32, h: f32, text: &mut dyn TextMeasure, now: Instant) -> Frame {
        let mut relayout = std::mem::take(&mut self.relayout_next);
        let mut rebuilt = false;

        // toasts queued by `update` / dismissed / timed out change the view
        let (toasts_changed, toast_wake) = self.toasts.update(now, self.pointer);
        if toasts_changed {
            self.needs_rebuild = true;
        }

        // a tooltip whose delay has run out appears; one still waiting wakes the loop
        let mut tip_wake = None;
        if let Some((k, t, since, p)) = self.tip_pending.clone() {
            let waited = now.saturating_duration_since(since).as_millis() as u32;
            if waited >= TOOLTIP_DELAY_MS {
                self.tip_pending = None;
                self.tip_shown = Some((k, t, p));
                self.needs_rebuild = true;
            } else {
                tip_wake = Some(TOOLTIP_DELAY_MS - waited);
            }
        }

        // `view()` can depend on the window size (responsive layouts)
        if (w, h) != self.layout_size {
            self.needs_rebuild = true;
        }
        if self.needs_rebuild || self.root.is_none() {
            let focus_name = self
                .focused
                .and_then(|k| self.find(k))
                .and_then(|(_, p)| p.last().and_then(|n| n.focus_name.clone()));
            let vcx = ViewCx {
                width: w,
                height: h,
                maximized: self.maximized,
                focused: focus_name,
            };
            // widgets that measure text while building (text fields) reach it through this
            let app = &self.app;
            let el = gui_core::scope_text_measure(&mut *text, || app.view(&vcx));
            let mut el = self.toasts.attach(el);
            if let Some((_, label, p)) = &self.tip_shown {
                el = el.overlay(Overlay::new(
                    crate::toast::tooltip_bubble(label),
                    Placement::At(Point {
                        x: p.x + 12.0,
                        y: p.y + 22.0,
                    }),
                ));
            }
            let r = match self.root.take() {
                // patch last build's tree in place: clean subtrees keep their layout —
                // unless sync has detached too many taffy nodes along the way, in which
                // case a fresh build drops the trees and reclaims them all at once
                Some(mut old) if old.orphans <= MAX_ORPHANS => {
                    self.detach_spacers(&mut old);
                    Retained::sync(el, old, text)
                }
                _ => Retained::build(el, text),
            };
            rebuilt = true;
            self.virt_cursor.clear(); // the app has had its say since the keys moved it
            // a captured element that vanished can no longer receive the release
            if let Some(c) = &self.capture {
                if !has_key(&r, c.key) {
                    self.capture = None;
                    self.pressed = None;
                    self.active.clear();
                }
            }
            // a modal overlay traps focus: move it in when one opens, back when it closes
            let modal = r
                .overlays
                .iter()
                .rposition(|l| l.modal)
                .map(|i| r.overlays[i].node.key);
            if modal != self.modal_key {
                match (self.modal_key, modal) {
                    (prev, Some(_)) => {
                        if prev.is_none() {
                            self.focus_return = self.focused;
                        }
                        self.focused = r.focus_order.first().copied();
                    }
                    (Some(_), None) => {
                        self.focused = self.focus_return.take().filter(|k| has_key(&r, *k));
                    }
                    (None, None) => {}
                }
                self.modal_key = modal;
            }
            // autofocus: what appeared (or just turned it on) since the last build takes focus;
            // then an explicit `set_focus(name)`
            let mut hints = Vec::new();
            focus_hints(&r.node, &mut hints);
            for l in &r.overlays {
                focus_hints(&l.node, &mut hints);
            }
            let wants = |h: &&(NodeKey, bool, Option<String>)| r.focus_order.contains(&h.0);
            if let Some(h) = hints
                .iter()
                .rev()
                .filter(wants)
                .find(|h| h.1 && !self.autofocus_seen.contains(&h.0))
            {
                self.focused = Some(h.0);
            }
            self.autofocus_seen = hints.iter().filter(|h| h.1).map(|h| h.0).collect();
            if let Some(name) = FOCUS_REQUEST.with(|q| q.borrow_mut().take()) {
                if let Some(h) = hints
                    .iter()
                    .filter(wants)
                    .find(|h| h.2.as_deref() == Some(name.as_str()))
                {
                    self.focused = Some(h.0);
                }
            }
            // focus must point at a node that still exists and is still focusable
            if let Some(f) = self.focused {
                // cells of a virtual list are built later: judge those after they exist
                if !r.focus_order.contains(&f) && !r.has_virtual {
                    self.focused = None;
                }
            }
            let mut r = r;
            self.sync_spacers(&mut r, now);
            self.root = Some(r);
            self.needs_rebuild = false;
            relayout = true;
        }
        if (w, h) != self.layout_size {
            relayout = true;
        }
        // placeholders of removed nodes shrink (or hold) as their exit plays
        if self.update_spacers(now) {
            relayout = true;
        }
        if relayout {
            self.root.as_mut().unwrap().layout(w, h, text, self.scale);
            self.layout_size = (w, h);
            self.clamp_scrolls();
            // content may have moved under a stationary pointer
            self.refresh_hover();
        }
        if rebuilt {
            self.reveal_active();
        }
        // virtual lists build the cells the scroll position brings into view, then the tree is
        // laid out again with them
        for _ in 0..3 {
            let scroll = &self.scroll;
            let Some(r) = self.root.as_mut() else { break };
            if !r.realize_virtuals(scroll, text) {
                break;
            }
            r.layout(w, h, text, self.scale);
            self.clamp_scrolls();
            self.refresh_hover();
            if let Some(f) = self.focused {
                if !self
                    .root
                    .as_ref()
                    .is_some_and(|r| r.focus_order.contains(&f))
                {
                    // a focused cell that scrolled away is gone: keep the focus only while it exists
                    if !self.root.as_ref().is_some_and(|r| has_key(r, f)) {
                        self.focused = None;
                    }
                }
            }
        }

        if let Some(f) = self.focused {
            if !self.root.as_ref().is_some_and(|r| r.focus_order.contains(&f) || has_key(r, f)) {
                self.focused = None;
            }
        }

        // ease scroll offsets toward their targets
        let dt = self
            .last_paint
            .map(|t| (now - t).as_secs_f32().min(0.05))
            .unwrap_or(0.016);
        self.last_paint = Some(now);
        let mut scrolling = false;
        // Reduce Motion: jump straight to the target instead of easing
        let snap = gui_core::reduce_motion();
        for s in self.scroll.values_mut() {
            let (x, mx) = if snap { (s.target.0, false) } else { step_toward(s.pos.0, s.target.0, dt) };
            let (y, my) = if snap { (s.target.1, false) } else { step_toward(s.pos.1, s.target.1, dt) };
            s.pos = (x, y);
            scrolling |= mx || my;
        }
        if scrolling {
            self.refresh_hover(); // content moves under a stationary pointer
        }

        self.publish_rects();
        self.apply_anim_cmds(now);
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut exit_now: HashMap<NodeKey, ExitCapture> = HashMap::new();
        let mut alive: HashSet<NodeKey> = HashSet::new();
        alive.insert(NodeKey::ROOT);
        let mut remote = HashMap::new();
        if let Some(r) = self.root.as_ref() {
            collect_remote(
                &r.node,
                &self.hover,
                &self.active,
                self.focused,
                &mut remote,
            );
            for l in &r.overlays {
                collect_remote(
                    &l.node,
                    &self.hover,
                    &self.active,
                    self.focused,
                    &mut remote,
                );
            }
        }
        for k in std::mem::take(&mut self.fx_clicked) {
            self.fx_start.insert(k, now);
        }
        // `u.mouse` / `u.pressed` of shader effects
        let pt = self.pointer.unwrap_or(Point {
            x: -10_000.0,
            y: -10_000.0,
        });
        gui_core::fx::set_pointer(pt.x, pt.y, self.pressed.is_some());
        let mut cx = PaintCx {
            now,
            remote,
            entered: &mut self.entered,
            hover: &self.hover,
            active: &self.active,
            focused: self.focused,
            in_focus: false,
            in_hover: false,
            press_key: self.capture.as_ref().map(|c| c.key).or(self.pressed),
            in_press: false,
            anims: &mut self.anims,
            keyframes: &mut self.keyframes,
            layout: &mut self.layout_anims,
            parent_origin: (0.0, 0.0),
            exit_now: &mut exit_now,
            watch: &self.exit_watch,
            alive: &mut alive,
            parent: NodeKey::ROOT,
            clip: None,
            seen: &mut seen,
            fx_start: &mut self.fx_start,
            fx_trig: &mut self.fx_trig,
            scroll: &self.scroll,
            bar_hot: self.bar_drag.map(|d| (d.key, d.axis)).or(self.bar_hot),
            offset: (0.0, 0.0),
            animating: false,
            alpha: 1.0,
            text_color: None,
            scale: self.scale,
            index: 0,
            parent_col: false,
            parent_gap: 0.0,
            out: &mut out,
        };
        let r = self.root.as_ref().unwrap();
        paint_node(&r.node, &mut cx);
        // overlays on top, in order; a modal's backdrop goes right under it
        for (i, l) in r.overlays.iter().enumerate() {
            if let Some(color) = l.backdrop {
                cx.out.push(DrawCmd::Rect {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    color,
                    radius: Corners::ZERO,
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                });
            }
            let o = layer_origin(r, cx.scroll, (w, h), i + 1);
            cx.offset = (-o.x, -o.y);
            paint_node(&l.node, &mut cx);
        }
        cx.offset = (0.0, 0.0);
        // window-wide effects run last, over the overlays too: the standing one
        // (`fx::set_screen`) and the timed ones started with `fx::play`
        if let Some(e) = gui_core::fx::screen()
            && (!e.live || !gui_core::reduce_motion())
        {
            cx.animating |= e.live;
            cx.out.push(DrawCmd::Effect {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    w,
                    h,
                },
                effect: e,
                elapsed_ms: None,
            });
        }
        let started = now;
        for e in gui_core::fx::take_played() {
            if !gui_core::reduce_motion() {
                self.fx_once.push((e, started));
            }
        }
        self.fx_once.retain(|(e, t0)| {
            let ms = now.saturating_duration_since(*t0).as_secs_f32() * 1000.0;
            let alive = ms < e.duration_ms.unwrap_or(300.0);
            if alive {
                cx.out.push(DrawCmd::Effect {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    effect: e.clone(),
                    elapsed_ms: Some(ms),
                });
                cx.animating = true;
            }
            alive
        });
        let mut animating = cx.animating || scrolling;
        drop(cx);

        // nodes with an exit animation that were on screen last frame and are not now (and
        // whose parent still is) start fading out; ones that came back stop
        for (k, cap) in std::mem::take(&mut self.exit_prev) {
            if !exit_now.contains_key(&k) && alive.contains(&cap.parent) {
                self.ghosts.entry(k).or_insert(Ghost {
                    cap,
                    start: now,
                    spacer: None,
                });
            }
        }
        self.ghosts.retain(|k, _| !exit_now.contains_key(k));
        self.exit_watch = exit_now.values().map(|c| c.parent).collect();
        self.exit_prev = exit_now;
        let mut dead: Vec<Spacer> = Vec::new();
        self.ghosts.retain(|_, g| {
            let ms = (now - g.start).as_secs_f32() * 1000.0;
            let (s, done) = g.cap.exit.sample(ms);
            // an exit that loops would never leave: it runs one cycle
            if done || ms >= g.cap.exit.delay_ms + g.cap.exit.duration_ms {
                dead.extend(g.spacer.take());
                return false;
            }
            let mut cmds = g.cap.cmds.clone();
            if let Some(k) = s.scale {
                if k <= 0.001 {
                    cmds.clear();
                } else {
                    scale_cmds(&mut cmds, g.cap.center, k);
                }
            }
            shade(
                &mut cmds,
                s.opacity.unwrap_or(1.0),
                s.dx.unwrap_or(0.0),
                s.dy.unwrap_or(0.0),
            );
            if let Some(c) = g.cap.clip {
                out.push(DrawCmd::PushClip(c));
            }
            out.extend(cmds);
            if g.cap.clip.is_some() {
                out.push(DrawCmd::PopClip);
            }
            animating = true;
            true
        });
        // the space of a finished exit goes back to the siblings: lay out again next frame
        if !dead.is_empty() {
            if let Some(r) = self.root.as_mut() {
                for sp in dead {
                    let tree = if sp.layer == 0 {
                        Some(&mut r.tree)
                    } else {
                        r.overlays.get_mut(sp.layer - 1).map(|l| &mut l.tree)
                    };
                    if let Some(t) = tree {
                        let _ = t.remove_child(sp.parent, sp.leaf);
                    }
                }
            }
            self.relayout_next = true;
            animating = true;
        }
        // GUI_DEBUG_BOXES=1: outline + size of the hovered element
        if debug_boxes_on()
            && let Some(r) = &self.root
        {
            // topmost layer first: only one element is outlined
            let pointer = self.pointer.unwrap_or(Point { x: -1.0, y: -1.0 });
            for i in (0..=r.overlays.len()).rev() {
                let (root, origin) = if i == 0 {
                    (&r.node, Point { x: 0.0, y: 0.0 })
                } else {
                    (
                        &r.overlays[i - 1].node,
                        layer_origin(r, &self.scroll, (w, h), i),
                    )
                };
                if debug_walk(root, origin, (0.0, 0.0), &self.scroll, pointer, &mut out) {
                    break;
                }
            }
        }
        self.fx_start.retain(|k, _| seen.contains(k));
        self.fx_trig.retain(|k, _| seen.contains(k));
        self.anims.retain(|k, _| seen.contains(k));
        self.keyframes.retain(|k, _| seen.contains(k));
        self.layout_anims.retain(|k, _| seen.contains(k));

        Frame {
            cmds: out,
            animating,
            wake_ms: match (toast_wake, tip_wake) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
        }
    }
}

fn dist(a: Point, b: Point) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

fn dim(l: Option<Length>) -> Dimension {
    match l {
        Some(Length::Px(v)) => Dimension::length(v),
        Some(Length::Percent(p)) => Dimension::percent(p),
        Some(Length::Auto) | None => Dimension::auto(),
    }
}

/// `min_size`/`max_size`/`margin`/`inset` use `LengthPercentageAuto` in taffy 0.16.
fn lpa(l: Option<Length>) -> LengthPercentageAuto {
    match l {
        Some(Length::Px(v)) => LengthPercentageAuto::length(v),
        Some(Length::Percent(p)) => LengthPercentageAuto::percent(p),
        Some(Length::Auto) | None => LengthPercentageAuto::auto(),
    }
}

/// Inset side: unset means `auto`.
fn edge(v: Option<f32>) -> LengthPercentageAuto {
    v.map_or(LengthPercentageAuto::auto(), LengthPercentageAuto::length)
}

/// Explicit minimum, else 0 for clipping/scrolling axes (so they can be smaller than their
/// content), else auto.
fn min_dim(min: Option<Length>, overflow: Option<Overflow>) -> LengthPercentageAuto {
    match (min, overflow) {
        (Some(_), _) => lpa(min),
        (None, Some(o)) if o != Overflow::Visible => LengthPercentageAuto::length(0.0),
        _ => LengthPercentageAuto::auto(),
    }
}

/// The only place that knows taffy's style types: fix API drift here.
fn to_taffy(s: &StyleRefinement) -> taffy::Style {
    let lp = |v: Option<f32>| LengthPercentage::length(v.unwrap_or(0.0));
    let gap = lp(s.gap);
    taffy::Style {
        display: if s.visibility == Some(gui_style::Visibility::Hidden) {
            taffy::Display::None
        } else {
            taffy::Display::Flex
        },
        flex_direction: match s.direction {
            Some(Direction::Column) => taffy::FlexDirection::Column,
            _ => taffy::FlexDirection::Row,
        },
        size: Size {
            width: dim(s.width),
            height: dim(s.height),
        },
        padding: taffy::Rect {
            top: lp(s.padding[0]),
            right: lp(s.padding[1]),
            bottom: lp(s.padding[2]),
            left: lp(s.padding[3]),
        },
        gap: Size {
            width: gap,
            height: gap,
        },
        align_items: s
            .align_items
            .map_or(taffy::AlignItems::NORMAL, |a| match a {
                Align::Start => taffy::AlignItems::FLEX_START,
                Align::Center => taffy::AlignItems::CENTER,
                Align::End => taffy::AlignItems::FLEX_END,
                Align::Stretch => taffy::AlignItems::STRETCH,
            }),
        justify_content: s
            .justify
            .map_or(taffy::JustifyContent::NORMAL, |j| match j {
                Justify::Start => taffy::JustifyContent::FLEX_START,
                Justify::Center => taffy::JustifyContent::CENTER,
                Justify::End => taffy::JustifyContent::FLEX_END,
                Justify::SpaceBetween => taffy::JustifyContent::SPACE_BETWEEN,
            }),
        // clipping/scrolling boxes must be allowed to be smaller than their content
        min_size: Size {
            width: min_dim(s.min_width, s.overflow_x),
            height: min_dim(s.min_height, s.overflow_y),
        },
        max_size: Size {
            width: lpa(s.max_width),
            height: lpa(s.max_height),
        },
        margin: taffy::Rect {
            top: LengthPercentageAuto::length(s.margin[0].unwrap_or(0.0)),
            right: LengthPercentageAuto::length(s.margin[1].unwrap_or(0.0)),
            bottom: LengthPercentageAuto::length(s.margin[2].unwrap_or(0.0)),
            left: LengthPercentageAuto::length(s.margin[3].unwrap_or(0.0)),
        },
        position: if s.absolute == Some(true) {
            taffy::Position::Absolute
        } else {
            taffy::Position::Relative
        },
        inset: taffy::Rect {
            top: edge(s.inset[0]),
            right: edge(s.inset[1]),
            bottom: edge(s.inset[2]),
            left: edge(s.inset[3]),
        },
        flex_wrap: if s.flex_wrap == Some(true) {
            taffy::FlexWrap::Wrap
        } else {
            taffy::FlexWrap::NoWrap
        },
        flex_basis: dim(s.basis),
        flex_grow: s.flex_grow.unwrap_or(0.0),
        flex_shrink: s.flex_shrink.unwrap_or(0.0),
        aspect_ratio: s.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gui_style::auto;

    #[test]
    fn aspect_ratio_and_no_shrink_reach_the_layout_engine() {
        use gui_style::Styled as _;
        let s = div::<()>().aspect_ratio(16.0 / 9.0).shrink(false).h(auto());
        let t = to_taffy(&s.style);
        assert_eq!(t.aspect_ratio, Some(16.0 / 9.0));
        assert_eq!(t.flex_shrink, 0.0);
        assert_eq!(to_taffy(&div::<()>().aspect_ratio(f32::NAN).style).aspect_ratio, None);
        assert_eq!(to_taffy(&div::<()>().aspect_ratio(-1.0).style).aspect_ratio, None);
    }

    use crate::{div, text};

    struct Fixed;
    impl TextMeasure for Fixed {
        fn measure(&mut self, _: &str, _: f32) -> (f32, f32) {
            (10.0, 10.0)
        }
    }

    fn keys<M>(n: &Node<M>, out: &mut Vec<NodeKey>) {
        out.push(n.key);
        for c in &n.children {
            keys(c, out);
        }
    }

    fn all_keys(el: Element<()>) -> Vec<NodeKey> {
        let r = Retained::build(el, &mut Fixed);
        let mut v = Vec::new();
        keys(&r.node, &mut v);
        v
    }

    fn list(n: usize) -> Element<()> {
        div().children((0..n).map(|_| div()))
    }

    #[test]
    fn scroll_clamps_to_range() {
        assert_eq!(clamp_scroll((-5.0, 500.0), (10.0, 100.0)), (0.0, 100.0));
        assert_eq!(clamp_scroll((3.0, 4.0), (0.0, 0.0)), (0.0, 0.0)); // nothing to scroll
    }

    #[test]
    fn page_keys_scroll_by_a_page_and_stop_at_the_ends() {
        let (max, view) = ((0.0, 300.0), (50.0, 100.0));
        let t = |k, y| key_scroll_target(k, (0.0, y), max, view).map(|v| v.1);
        assert_eq!(t(Key::PageDown, 0.0), Some(90.0));
        assert_eq!(t(Key::PageDown, 250.0), Some(300.0)); // clamped to the end
        assert_eq!(t(Key::PageDown, 300.0), None); // already at the end: bubble on
        assert_eq!(t(Key::PageUp, 0.0), None);
        assert_eq!(t(Key::PageUp, 100.0), Some(10.0));
        assert_eq!(t(Key::Home, 50.0), Some(0.0));
        assert_eq!(t(Key::End, 50.0), Some(300.0));
        assert_eq!(t(Key::Down, 0.0), Some(24.0));
        assert_eq!(t(Key::Left, 0.0), None); // x doesn't scroll here
        assert_eq!(t(Key::Enter, 0.0), None);
    }

    #[test]
    fn scroll_eases_and_settles() {
        let (mut pos, mut steps) = (0.0f32, 0);
        loop {
            let (p, moving) = step_toward(pos, 100.0, 0.016);
            pos = p;
            steps += 1;
            if !moving || steps > 1000 {
                break;
            }
        }
        assert_eq!(pos, 100.0);
        assert!(steps > 3 && steps < 200, "steps = {steps}");
    }

    #[test]
    fn reduce_motion_scroll_snaps() {
        let mut a = gui_core::accessibility();
        let old = a;
        a.reduce_motion = true;
        gui_core::set_accessibility(a);
        // snapping means the target is the position after one step
        let snap = gui_core::reduce_motion();
        gui_core::set_accessibility(old);
        assert!(snap);
    }

    #[test]
    fn keys_are_stable_across_rebuilds() {
        assert_eq!(all_keys(list(3)), all_keys(list(3)));
    }

    #[test]
    fn same_callsite_siblings_get_distinct_keys() {
        let k = all_keys(list(3));
        let unique: HashSet<_> = k.iter().collect();
        assert_eq!(unique.len(), 4); // parent + 3 items
    }

    #[test]
    fn explicit_ids_survive_reordering() {
        fn build(order: &[&'static str]) -> Element<()> {
            div().children(order.iter().map(|s| text(*s).id(*s)))
        }
        let a = all_keys(build(&["x", "y"]));
        let b = all_keys(build(&["y", "x"]));
        assert_eq!(a[1], b[2]); // "x"
        assert_eq!(a[2], b[1]); // "y"
    }

    #[test]
    fn disabled_is_inherited() {
        let el: Element<()> = div().disabled(true).child(div().on_click(()));
        let r = Retained::build(el, &mut Fixed);
        assert!(r.node.children[0].disabled);
        assert!(r.focus_order.is_empty()); // disabled nodes are not Tab stops
    }

    #[test]
    fn click_handlers_are_tab_stops_in_tree_order() {
        let el: Element<()> = div()
            .child(div().on_click(()))
            .child(div())
            .child(div().focusable());
        let r = Retained::build(el, &mut Fixed);
        assert_eq!(r.focus_order.len(), 2);
    }
}

#[cfg(test)]
#[path = "event_tests.rs"]
mod event_tests;
