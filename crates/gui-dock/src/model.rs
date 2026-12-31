//! The layout as plain data: a tree of splits whose leaves are areas, each area holding tabs of
//! panels. No UI here, so every operation and the snapshot format are testable.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// What an area shows: a number the app chooses (an index into its list of editors, say).
pub type PanelId = u32;

/// Identity of an area. Never reused within one workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AreaId(pub u32);

/// How a split lays out its two sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// side by side: the first on the left
    Row,
    /// stacked: the first on top
    Column,
}

/// A rectangle of the workspace: where an area is, in the units of [`Workspace::layout`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// left
    pub x: f32,
    /// top
    pub y: f32,
    /// width
    pub w: f32,
    /// height
    pub h: f32,
}

/// A leaf of the tree: tabs of panels, one of them shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    /// identity
    pub id: AreaId,
    /// the panels, in tab order (never empty)
    pub tabs: Vec<PanelId>,
    /// index into `tabs` of the one shown
    pub active: usize,
    /// folded to its header
    pub collapsed: bool,
}

impl Area {
    /// The panel being shown.
    pub fn panel(&self) -> PanelId {
        self.tabs[self.active.min(self.tabs.len() - 1)]
    }
}

/// An inner node: two sides divided by a draggable border.
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    /// identity (for the drag messages)
    pub id: u32,
    /// how the sides are laid out
    pub axis: Axis,
    /// the first side's share of the space, 0..1
    pub ratio: f32,
    /// first side
    pub a: Box<Node>,
    /// second side
    pub b: Box<Node>,
}

/// The tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// a leaf
    Area(Area),
    /// two sides
    Split(Split),
}

impl Node {
    fn empty() -> Node {
        Node::Area(Area {
            id: AreaId(u32::MAX),
            tabs: vec![0],
            active: 0,
            collapsed: false,
        })
    }

    fn areas<'a>(&'a self, out: &mut Vec<&'a Area>) {
        match self {
            Node::Area(a) => out.push(a),
            Node::Split(s) => {
                s.a.areas(out);
                s.b.areas(out);
            }
        }
    }
}

/// Smallest and largest share a side can be dragged to.
pub const MIN_RATIO: f32 = 0.03;
/// The border's thickness in [`Workspace::layout`] units.
pub const BORDER: f32 = 5.0;
/// An area header's height in [`Workspace::layout`] units (what a collapsed area keeps).
pub const HEADER_H: f32 = 28.0;

/// Where the view last painted each split and each area (window space), so a drag can turn a
/// pointer position into a ratio, or into the area under it.
#[derive(Clone, Default)]
pub(crate) struct Painted {
    pub splits: Rc<RefCell<HashMap<u32, (f32, f32, f32, f32)>>>,
    pub areas: Rc<RefCell<HashMap<u32, Rect>>>,
}

impl std::fmt::Debug for Painted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Painted(..)")
    }
}

/// Always equal: it is a cache, not part of the layout.
impl PartialEq for Painted {
    fn eq(&self, _: &Painted) -> bool {
        true
    }
}

/// The areas of a window, how they are split, and what each shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    pub(crate) root: Node,
    next: u32,
    pub(crate) maximized: Option<AreaId>,
    focus: AreaId,
    /// the area whose menu is open
    pub(crate) menu: Option<AreaId>,
    pub(crate) painted: Painted,
    /// a corner drag in progress
    pub(crate) corner: Option<CornerDrag>,
    /// area header height in layout units (default [`HEADER_H`])
    pub(crate) header_h: f32,
}

impl Workspace {
    /// One area showing `panel`.
    pub fn new(panel: PanelId) -> Workspace {
        Workspace {
            root: Node::Area(Area {
                id: AreaId(0),
                tabs: vec![panel],
                active: 0,
                collapsed: false,
            }),
            next: 1,
            maximized: None,
            focus: AreaId(0),
            menu: None,
            painted: Painted::default(),
            corner: None,
            header_h: HEADER_H,
        }
    }

    /// The area header height in layout units.
    pub fn header_h(&self) -> f32 {
        self.header_h
    }

    /// Set the area header height in layout units (a collapsed area keeps
    /// just this much). Apps with nearly headerless panels set a slim one.
    pub fn set_header_h(&mut self, h: f32) {
        self.header_h = h.max(0.0);
    }

    /// The tree, to walk it.
    pub fn root(&self) -> &Node {
        &self.root
    }

    /// Every area, left to right and top to bottom.
    pub fn areas(&self) -> Vec<&Area> {
        let mut v = Vec::new();
        self.root.areas(&mut v);
        v
    }

    /// The area with this id.
    pub fn area(&self, id: AreaId) -> Option<&Area> {
        self.areas().into_iter().find(|a| a.id == id)
    }

    fn area_mut(&mut self, id: AreaId) -> Option<&mut Area> {
        fn go(n: &mut Node, id: AreaId) -> Option<&mut Area> {
            match n {
                Node::Area(a) if a.id == id => Some(a),
                Node::Area(_) => None,
                Node::Split(s) => go(&mut s.a, id).or_else(|| go(&mut s.b, id)),
            }
        }
        go(&mut self.root, id)
    }

    /// The first area showing `panel` in any tab.
    pub fn find_panel(&self, panel: PanelId) -> Option<AreaId> {
        self.areas()
            .into_iter()
            .find(|a| a.tabs.contains(&panel))
            .map(|a| a.id)
    }

    /// The area that has the keyboard.
    pub fn focus(&self) -> AreaId {
        self.focus
    }

    /// Give the keyboard to an area (ignored if it does not exist).
    pub fn set_focus(&mut self, id: AreaId) {
        if self.area(id).is_some() {
            self.focus = id;
        }
    }

    /// The area filling the window, if one is maximized.
    pub fn maximized(&self) -> Option<AreaId> {
        self.maximized
    }

    /// Maximize an area, or restore if it already is.
    pub fn toggle_maximize(&mut self, id: AreaId) {
        if self.area(id).is_none() {
            return;
        }
        self.maximized = if self.maximized == Some(id) {
            None
        } else {
            Some(id)
        };
        self.focus = id;
    }

    /// Fold an area to its header, or unfold it.
    pub fn toggle_collapse(&mut self, id: AreaId) {
        if let Some(a) = self.area_mut(id) {
            a.collapsed = !a.collapsed;
        }
    }

    /// Divide area `id`: it keeps its place on the first side (`ratio` of the space) and a new
    /// area showing `panel` takes the second. Returns the new area.
    pub fn split(&mut self, id: AreaId, axis: Axis, ratio: f32, panel: PanelId) -> Option<AreaId> {
        fn go(n: &mut Node, id: AreaId, mk: &mut Option<Split>) -> bool {
            if matches!(n, Node::Area(a) if a.id == id) {
                let old = std::mem::replace(n, Node::empty());
                let mut s = mk.take().expect("once");
                s.a = Box::new(old);
                *n = Node::Split(s);
                return true;
            }
            match n {
                Node::Area(_) => false,
                Node::Split(s) => go(&mut s.a, id, mk) || go(&mut s.b, id, mk),
            }
        }
        self.area(id)?;
        let (new_area, split_id) = (AreaId(self.next), self.next + 1);
        let mut mk = Some(Split {
            id: split_id,
            axis,
            ratio: ratio.clamp(MIN_RATIO, 1.0 - MIN_RATIO),
            a: Box::new(Node::empty()),
            b: Box::new(Node::Area(Area {
                id: new_area,
                tabs: vec![panel],
                active: 0,
                collapsed: false,
            })),
        });
        if !go(&mut self.root, id, &mut mk) {
            return None;
        }
        self.next += 2;
        self.maximized = None;
        self.focus = new_area;
        Some(new_area)
    }

    /// Remove an area; its sibling takes the space. The last area cannot be closed.
    pub fn close_area(&mut self, id: AreaId) -> bool {
        fn go(n: &mut Node, id: AreaId) -> bool {
            let Node::Split(s) = n else { return false };
            let a_is = matches!(&*s.a, Node::Area(x) if x.id == id);
            let b_is = matches!(&*s.b, Node::Area(x) if x.id == id);
            if a_is || b_is {
                let keep =
                    std::mem::replace(if a_is { &mut *s.b } else { &mut *s.a }, Node::empty());
                *n = keep;
                return true;
            }
            go(&mut s.a, id) || go(&mut s.b, id)
        }
        if !go(&mut self.root, id) {
            return false;
        }
        if self.maximized == Some(id) {
            self.maximized = None;
        }
        if self.menu == Some(id) {
            self.menu = None;
        }
        if self.focus == id {
            self.focus = self.areas()[0].id;
        }
        true
    }

    /// Set a split's ratio (clamped so neither side vanishes).
    pub fn set_ratio(&mut self, split: u32, ratio: f32) {
        fn go(n: &mut Node, id: u32, r: f32) -> bool {
            match n {
                Node::Area(_) => false,
                Node::Split(s) if s.id == id => {
                    s.ratio = r;
                    true
                }
                Node::Split(s) => go(&mut s.a, id, r) || go(&mut s.b, id, r),
            }
        }
        go(
            &mut self.root,
            split,
            ratio.clamp(MIN_RATIO, 1.0 - MIN_RATIO),
        );
    }

    /// Show tab `i` of an area.
    pub fn set_active(&mut self, id: AreaId, i: usize) {
        if let Some(a) = self.area_mut(id) {
            if i < a.tabs.len() {
                a.active = i;
            }
        }
        self.set_focus(id);
    }

    /// Add `panel` as a new tab (shown at once), or show it if the area already has it.
    pub fn add_tab(&mut self, id: AreaId, panel: PanelId) {
        if let Some(a) = self.area_mut(id) {
            match a.tabs.iter().position(|p| *p == panel) {
                Some(i) => a.active = i,
                None => {
                    a.tabs.push(panel);
                    a.active = a.tabs.len() - 1;
                }
            }
            a.collapsed = false;
        }
        self.set_focus(id);
    }

    /// Replace the panel being shown (Blender's editor-type switch). If the area has the panel
    /// in another tab, that tab is shown instead.
    pub fn set_panel(&mut self, id: AreaId, panel: PanelId) {
        if let Some(a) = self.area_mut(id) {
            match a.tabs.iter().position(|p| *p == panel) {
                Some(i) => a.active = i,
                None => {
                    let i = a.active.min(a.tabs.len() - 1);
                    a.tabs[i] = panel;
                }
            }
        }
        self.set_focus(id);
    }

    /// Close tab `i`. The last tab of an area closes the area, unless it is the last area.
    pub fn close_tab(&mut self, id: AreaId, i: usize) -> bool {
        let Some(a) = self.area_mut(id) else {
            return false;
        };
        if i >= a.tabs.len() {
            return false;
        }
        if a.tabs.len() == 1 {
            return self.close_area(id);
        }
        a.tabs.remove(i);
        if a.active > i || a.active >= a.tabs.len() {
            a.active = a.active.saturating_sub(1).min(a.tabs.len() - 1);
        }
        true
    }

    /// Move tab `i` of `from` into `to` (shown there). Within one area it moves to the end. An
    /// area left with no tabs closes.
    pub fn move_tab(&mut self, from: AreaId, i: usize, to: AreaId) -> bool {
        if self.area(to).is_none() {
            return false;
        }
        let Some(a) = self.area_mut(from) else {
            return false;
        };
        if i >= a.tabs.len() {
            return false;
        }
        if from == to {
            let p = a.tabs.remove(i);
            a.tabs.push(p);
            a.active = a.tabs.len() - 1;
            return true;
        }
        let p = a.tabs.remove(i);
        a.active = a.active.min(a.tabs.len().saturating_sub(1));
        let empty = a.tabs.is_empty();
        self.add_tab(to, p);
        if empty {
            self.close_area(from);
        }
        true
    }

    /// Swap what two areas hold (their places stay).
    pub fn swap_areas(&mut self, a: AreaId, b: AreaId) {
        let (Some(x), Some(y)) = (self.area(a).cloned(), self.area(b).cloned()) else {
            return;
        };
        if let Some(p) = self.area_mut(a) {
            (p.tabs, p.active, p.collapsed) = (y.tabs, y.active, y.collapsed);
        }
        if let Some(p) = self.area_mut(b) {
            (p.tabs, p.active, p.collapsed) = (x.tabs, x.active, x.collapsed);
        }
    }

    // ---- geometry ------------------------------------------------------------------------

    /// Where each area would be in a window of `w` x `h` (the maximized area fills it). The
    /// view lays out with flexbox; this is the same arithmetic for tests and for hit-testing
    /// outside the view.
    pub fn layout(&self, w: f32, h: f32) -> Vec<(AreaId, Rect)> {
        let whole = Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
        };
        if let Some(m) = self.maximized {
            return vec![(m, whole)];
        }
        fn go(n: &Node, r: Rect, header_h: f32, out: &mut Vec<(AreaId, Rect)>) {
            match n {
                Node::Area(a) => out.push((
                    a.id,
                    if a.collapsed {
                        Rect {
                            h: header_h.min(r.h),
                            ..r
                        }
                    } else {
                        r
                    },
                )),
                Node::Split(s) => {
                    let (ca, cb) = (collapsed(&s.a), collapsed(&s.b));
                    let total = match s.axis {
                        Axis::Row => r.w,
                        Axis::Column => r.h,
                    } - BORDER;
                    let first = if s.axis == Axis::Column && ca {
                        header_h
                    } else if s.axis == Axis::Column && cb {
                        total - header_h
                    } else {
                        total * s.ratio
                    }
                    .clamp(0.0, total.max(0.0));
                    let (ra, rb) = match s.axis {
                        Axis::Row => (
                            Rect { w: first, ..r },
                            Rect {
                                x: r.x + first + BORDER,
                                w: total - first,
                                ..r
                            },
                        ),
                        Axis::Column => (
                            Rect { h: first, ..r },
                            Rect {
                                y: r.y + first + BORDER,
                                h: total - first,
                                ..r
                            },
                        ),
                    };
                    go(&s.a, ra, header_h, out);
                    go(&s.b, rb, header_h, out);
                }
            }
        }
        fn collapsed(n: &Node) -> bool {
            matches!(n, Node::Area(a) if a.collapsed)
        }
        let mut out = Vec::new();
        go(&self.root, whole, self.header_h, &mut out);
        out
    }

    // ---- snapshot ------------------------------------------------------------------------

    /// The layout as text: `dock1 focus=2 max=- (H 0.25 (A 1 0 0 5 6) (V 0.5 (A 2 0 0 7) ..))`.
    /// Plain text so the app can put it in its own settings file.
    pub fn snapshot(&self) -> String {
        fn go(n: &Node, out: &mut String) {
            match n {
                Node::Area(a) => {
                    out.push_str(&format!("(A {} {} {}", a.id.0, a.active, a.collapsed as u8));
                    for t in &a.tabs {
                        out.push_str(&format!(" {t}"));
                    }
                    out.push(')');
                }
                Node::Split(s) => {
                    let ax = if s.axis == Axis::Row { 'H' } else { 'V' };
                    out.push_str(&format!("({ax} {} ", s.ratio));
                    go(&s.a, out);
                    out.push(' ');
                    go(&s.b, out);
                    out.push(')');
                }
            }
        }
        let mut s = format!(
            "dock1 focus={} max={} ",
            self.focus.0,
            self.maximized.map_or("-".to_string(), |m| m.0.to_string())
        );
        go(&self.root, &mut s);
        s
    }

    /// A workspace from [`Workspace::snapshot`] text. Anything malformed is an error, never a
    /// half-built layout.
    pub fn restore(text: &str) -> Result<Workspace, SnapshotError> {
        let spaced = text.replace('(', " ( ").replace(')', " ) ");
        let mut t = spaced.split_whitespace().peekable();
        let bad = |m: &str| SnapshotError(m.to_string());
        if t.next() != Some("dock1") {
            return Err(bad("not a dock1 snapshot"));
        }
        let kv = |s: Option<&str>, key: &str| -> Result<String, SnapshotError> {
            s.and_then(|s| s.strip_prefix(key))
                .and_then(|s| s.strip_prefix('='))
                .map(str::to_string)
                .ok_or_else(|| SnapshotError(format!("missing {key}")))
        };
        let focus: u32 = kv(t.next(), "focus")?
            .parse()
            .map_err(|_| bad("bad focus"))?;
        let max = kv(t.next(), "max")?;
        let maximized = match max.as_str() {
            "-" => None,
            m => Some(AreaId(m.parse().map_err(|_| bad("bad max"))?)),
        };
        fn num<T: std::str::FromStr>(s: Option<&str>) -> Result<T, SnapshotError> {
            s.and_then(|s| s.parse().ok())
                .ok_or_else(|| SnapshotError("expected a number".into()))
        }
        fn node<'a>(
            t: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>,
            next: &mut u32,
            depth: usize,
        ) -> Result<Node, SnapshotError> {
            let err = |m: &str| SnapshotError(m.to_string());
            if depth > 64 {
                return Err(err("nested too deep"));
            }
            if t.next() != Some("(") {
                return Err(err("expected ("));
            }
            let n = match t.next() {
                Some("A") => {
                    let id: u32 = num(t.next())?;
                    let active: usize = num(t.next())?;
                    let collapsed: u8 = num(t.next())?;
                    let mut tabs = Vec::new();
                    while t.peek().is_some_and(|s| *s != ")") {
                        tabs.push(num::<u32>(t.next())?);
                    }
                    if tabs.is_empty() || active >= tabs.len() {
                        return Err(err("an area needs tabs and a valid active tab"));
                    }
                    Node::Area(Area {
                        id: AreaId(id),
                        tabs,
                        active,
                        collapsed: collapsed != 0,
                    })
                }
                Some(ax @ ("H" | "V")) => {
                    let ratio: f32 = num(t.next())?;
                    if !(ratio > 0.0 && ratio < 1.0) {
                        return Err(err("ratio outside 0..1"));
                    }
                    let a = node(t, next, depth + 1)?;
                    let b = node(t, next, depth + 1)?;
                    Node::Split(Split {
                        id: 0,
                        axis: if ax == "H" { Axis::Row } else { Axis::Column },
                        ratio,
                        a: Box::new(a),
                        b: Box::new(b),
                    })
                }
                _ => return Err(err("expected A, H or V")),
            };
            if t.next() != Some(")") {
                return Err(err("expected )"));
            }
            Ok(n)
        }
        let mut next = 0;
        let mut root = node(&mut t, &mut next, 0)?;
        if t.next().is_some() {
            return Err(bad("trailing text"));
        }
        let mut ids: Vec<u32> = Vec::new();
        {
            let mut v = Vec::new();
            root.areas(&mut v);
            ids.extend(v.iter().map(|a| a.id.0));
        }
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        if sorted.windows(2).any(|w| w[0] == w[1]) {
            return Err(bad("duplicate area ids"));
        }
        let mut next = sorted.last().map_or(0, |m| m + 1);
        fn renumber(n: &mut Node, next: &mut u32) {
            if let Node::Split(s) = n {
                s.id = *next;
                *next += 1;
                renumber(&mut s.a, next);
                renumber(&mut s.b, next);
            }
        }
        renumber(&mut root, &mut next);
        let focus = AreaId(focus);
        let has = |id: AreaId| ids.contains(&id.0);
        Ok(Workspace {
            focus: if has(focus) { focus } else { AreaId(ids[0]) },
            maximized: maximized.filter(|m| has(*m)),
            root,
            next,
            menu: None,
            painted: Painted::default(),
            corner: None,
            header_h: HEADER_H,
        })
    }
}

/// A corner of an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    /// top-left
    TopLeft,
    /// top-right
    TopRight,
    /// bottom-right
    BottomRight,
    /// bottom-left
    BottomLeft,
}

impl Corner {
    /// The four corners.
    pub const ALL: [Corner; 4] = [
        Corner::TopLeft,
        Corner::TopRight,
        Corner::BottomRight,
        Corner::BottomLeft,
    ];

    fn left(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::BottomLeft)
    }

    fn top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::TopRight)
    }
}

/// A drag that began on an area's corner (Blender's "action zone").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CornerDrag {
    /// the area whose corner was grabbed
    pub area: AreaId,
    /// which corner
    pub corner: Corner,
    /// where the pointer went down, window space
    pub from: (f32, f32),
    /// where it is now
    pub pos: (f32, f32),
}

/// What releasing the pointer would do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intent {
    /// nothing (still inside the dead zone, or over something that cannot be joined)
    None,
    /// cut the area; the new half is the one the pointer swept over, on the corner's side
    Split {
        /// the area
        area: AreaId,
        /// `Row`: a vertical cut, the halves side by side
        axis: Axis,
        /// the first side's share
        ratio: f32,
        /// whether the new half is the first side (the corner was left or top)
        new_first: bool,
    },
    /// the dragged area takes over its neighbor's space; the neighbor is closed
    Join {
        /// the area that grows
        keep: AreaId,
        /// the area that goes
        remove: AreaId,
    },
}

/// Movement under this many px decides nothing.
pub const DEAD_ZONE: f32 = 8.0;

fn contains(r: &Rect, p: (f32, f32)) -> bool {
    p.0 >= r.x && p.0 < r.x + r.w && p.1 >= r.y && p.1 < r.y + r.h
}

/// What a corner drag means: pure, so it is tested without a window. `src` is the grabbed
/// area's rectangle, `others` the rectangles of the other areas, `sibling` the one area it may
/// join (its sibling in the tree, when that is a single area, so the edges line up exactly).
pub fn corner_intent(
    d: &CornerDrag,
    src: Rect,
    others: &[(AreaId, Rect)],
    sibling: Option<AreaId>,
) -> Intent {
    let (dx, dy) = (d.pos.0 - d.from.0, d.pos.1 - d.from.1);
    if contains(&src, d.pos) {
        if dx.abs().max(dy.abs()) < DEAD_ZONE {
            return Intent::None;
        }
        let lo = MIN_RATIO;
        let hi = 1.0 - MIN_RATIO;
        if dx.abs() >= dy.abs() {
            let from_corner = if d.corner.left() {
                (d.pos.0 - src.x) / src.w
            } else {
                (src.x + src.w - d.pos.0) / src.w
            };
            let share = from_corner.clamp(lo, hi);
            Intent::Split {
                area: d.area,
                axis: Axis::Row,
                ratio: if d.corner.left() { share } else { 1.0 - share },
                new_first: d.corner.left(),
            }
        } else {
            let from_corner = if d.corner.top() {
                (d.pos.1 - src.y) / src.h
            } else {
                (src.y + src.h - d.pos.1) / src.h
            };
            let share = from_corner.clamp(lo, hi);
            Intent::Split {
                area: d.area,
                axis: Axis::Column,
                ratio: if d.corner.top() { share } else { 1.0 - share },
                new_first: d.corner.top(),
            }
        }
    } else {
        match others.iter().find(|(_, r)| contains(r, d.pos)) {
            Some((id, _)) if Some(*id) == sibling => Intent::Join {
                keep: d.area,
                remove: *id,
            },
            _ => Intent::None,
        }
    }
}

impl Workspace {
    /// The area that shares a split with `id` when that side is a single area.
    pub fn sibling_area(&self, id: AreaId) -> Option<AreaId> {
        fn go(n: &Node, id: AreaId) -> Option<AreaId> {
            let Node::Split(s) = n else { return None };
            match (&*s.a, &*s.b) {
                (Node::Area(a), Node::Area(b)) if a.id == id => Some(b.id),
                (Node::Area(a), Node::Area(b)) if b.id == id => Some(a.id),
                _ => go(&s.a, id).or_else(|| go(&s.b, id)),
            }
        }
        go(&self.root, id)
    }

    /// Every pair of areas that can be joined: the two halves of a split that are both single
    /// areas, in layout order. The view tints each pair with its own color.
    pub fn sibling_pairs(&self) -> Vec<(AreaId, AreaId)> {
        fn go(n: &Node, out: &mut Vec<(AreaId, AreaId)>) {
            let Node::Split(s) = n else { return };
            if let (Node::Area(a), Node::Area(b)) = (&*s.a, &*s.b) {
                out.push((a.id, b.id));
            }
            go(&s.a, out);
            go(&s.b, out);
        }
        let mut v = Vec::new();
        go(&self.root, &mut v);
        v
    }

    /// Start a corner drag at window position `pos`.
    pub fn begin_corner(&mut self, area: AreaId, corner: Corner, pos: (f32, f32)) {
        if self.area(area).is_some() && self.maximized.is_none() {
            self.focus = area;
            self.corner = Some(CornerDrag {
                area,
                corner,
                from: pos,
                pos,
            });
        }
    }

    /// The corner drag in progress.
    pub fn corner_drag(&self) -> Option<&CornerDrag> {
        self.corner.as_ref()
    }

    /// Move the pointer of the corner drag in progress.
    pub fn drag_corner(&mut self, pos: (f32, f32)) {
        if let Some(c) = &mut self.corner {
            c.pos = pos;
        }
    }

    /// What releasing now would do (`None` when no drag is in progress). Uses where the view
    /// last painted each area.
    pub fn corner_intent(&self) -> Intent {
        let Some(d) = &self.corner else {
            return Intent::None;
        };
        let rects = self.painted.areas.borrow();
        let Some(src) = rects.get(&d.area.0).copied() else {
            return Intent::None;
        };
        let others: Vec<(AreaId, Rect)> = rects
            .iter()
            // the cache can hold areas that were closed since
            .filter(|(id, _)| **id != d.area.0 && self.area(AreaId(**id)).is_some())
            .map(|(id, r)| (AreaId(*id), *r))
            .collect();
        corner_intent(d, src, &others, self.sibling_area(d.area))
    }

    /// Finish the corner drag: carry out its intent (`commit`) or drop it. Returns what was done.
    pub fn end_corner(&mut self, commit: bool) -> Intent {
        let intent = if commit {
            self.corner_intent()
        } else {
            Intent::None
        };
        self.corner = None;
        match intent {
            Intent::None => {}
            Intent::Split {
                area,
                axis,
                ratio,
                new_first,
            } => {
                let Some(p) = self.area(area).map(Area::panel) else {
                    return Intent::None;
                };
                if let Some(new) = self.split(area, axis, ratio, p) {
                    if new_first {
                        // the new half goes first: swap what the two places hold
                        self.swap_areas(area, new);
                        self.focus = area;
                    }
                }
            }
            Intent::Join { keep, remove } => {
                self.close_area(remove);
                self.focus = keep;
            }
        }
        intent
    }
}

/// A snapshot that could not be restored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotError(pub String);

impl std::fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "bad workspace snapshot: {}", self.0)
    }
}

impl std::error::Error for SnapshotError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Canvas center, inspector right, library bottom-left.
    fn shell() -> (Workspace, AreaId, AreaId, AreaId) {
        let mut w = Workspace::new(0);
        let canvas = AreaId(0);
        let right = w.split(canvas, Axis::Row, 0.75, 1).unwrap();
        let lib = w.split(canvas, Axis::Column, 0.7, 2).unwrap();
        (w, canvas, right, lib)
    }

    #[test]
    fn splitting_keeps_the_old_area_first_and_focuses_the_new_one() {
        let (w, canvas, right, lib) = shell();
        assert_eq!(w.areas().len(), 3);
        assert_eq!(w.focus(), lib);
        let ids: Vec<_> = w.areas().iter().map(|a| a.id).collect();
        assert_eq!(ids, vec![canvas, lib, right]);
    }

    #[test]
    fn layout_tiles_the_window_without_gaps_or_overlap() {
        let (w, _, _, _) = shell();
        let l = w.layout(1000.0, 600.0);
        assert_eq!(l.len(), 3);
        let area: f32 = l.iter().map(|(_, r)| r.w * r.h).sum();
        // everything but the two borders
        let borders = BORDER * 600.0 + BORDER * (1000.0 - BORDER) * 0.75;
        assert!((area - (1000.0 * 600.0 - borders)).abs() < 600.0);
        for (i, (_, a)) in l.iter().enumerate() {
            for (_, b) in &l[i + 1..] {
                let ox = a.x < b.x + b.w && b.x < a.x + a.w;
                let oy = a.y < b.y + b.h && b.y < a.y + a.h;
                assert!(!(ox && oy), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn closing_an_area_gives_its_space_to_the_sibling() {
        let (mut w, canvas, right, lib) = shell();
        assert!(w.close_area(lib));
        assert_eq!(w.areas().len(), 2);
        let r = w.layout(1000.0, 600.0);
        let canvas_h = r.iter().find(|(i, _)| *i == canvas).unwrap().1.h;
        assert_eq!(canvas_h, 600.0);
        assert!(w.close_area(right));
        assert!(!w.close_area(canvas), "the last area stays");
    }

    #[test]
    fn ratios_are_clamped_and_a_collapsed_area_keeps_only_its_header() {
        let (mut w, canvas, _, lib) = shell();
        let Node::Split(s) = &w.root else { panic!() };
        let id = s.id;
        w.set_ratio(id, 5.0);
        let Node::Split(s) = &w.root else { panic!() };
        assert_eq!(s.ratio, 1.0 - MIN_RATIO);
        w.toggle_collapse(lib);
        let l = w.layout(1000.0, 600.0);
        let lib_h = l.iter().find(|(i, _)| *i == lib).unwrap().1.h;
        assert_eq!(lib_h, HEADER_H);
        let _ = canvas;
    }

    #[test]
    fn tabs_add_activate_close_and_move() {
        let (mut w, canvas, right, _) = shell();
        w.add_tab(canvas, 7);
        w.add_tab(canvas, 8);
        assert_eq!(w.area(canvas).unwrap().tabs, vec![0, 7, 8]);
        assert_eq!(w.area(canvas).unwrap().panel(), 8);
        // adding a panel the area has just shows it
        w.add_tab(canvas, 7);
        assert_eq!(w.area(canvas).unwrap().tabs.len(), 3);
        assert_eq!(w.area(canvas).unwrap().panel(), 7);
        assert!(w.close_tab(canvas, 1));
        assert_eq!(w.area(canvas).unwrap().tabs, vec![0, 8]);
        // moving the only tab of an area closes the area
        assert!(w.move_tab(right, 0, canvas));
        assert!(w.area(right).is_none());
        assert_eq!(w.area(canvas).unwrap().panel(), 1);
        // the editor-type switch replaces the shown panel
        w.set_panel(canvas, 9);
        assert!(w.area(canvas).unwrap().tabs.contains(&9));
        assert!(!w.area(canvas).unwrap().tabs.contains(&1));
    }

    #[test]
    fn maximizing_fills_the_window_and_closing_it_restores() {
        let (mut w, canvas, _, lib) = shell();
        w.toggle_maximize(canvas);
        assert_eq!(w.layout(800.0, 600.0).len(), 1);
        w.toggle_maximize(canvas);
        assert_eq!(w.layout(800.0, 600.0).len(), 3);
        w.toggle_maximize(lib);
        w.close_area(lib);
        assert_eq!(w.maximized(), None);
    }

    #[test]
    fn swapping_exchanges_contents_not_places() {
        let (mut w, canvas, right, _) = shell();
        w.swap_areas(canvas, right);
        assert_eq!(w.area(canvas).unwrap().panel(), 1);
        assert_eq!(w.area(right).unwrap().panel(), 0);
    }

    #[test]
    fn a_snapshot_round_trips_and_survives_edits() {
        let (mut w, canvas, _, lib) = shell();
        w.add_tab(canvas, 7);
        w.toggle_collapse(lib);
        w.toggle_maximize(canvas);
        let s = w.snapshot();
        let r = Workspace::restore(&s).unwrap();
        assert_eq!(r.snapshot(), s);
        assert_eq!(r.areas().len(), 3);
        assert_eq!(r.maximized(), Some(canvas));
        assert!(r.area(lib).unwrap().collapsed);
        // a restored workspace keeps working: ids do not collide
        let mut r = r;
        let n = r.split(canvas, Axis::Row, 0.5, 3).unwrap();
        assert!(r.areas().iter().filter(|a| a.id == n).count() == 1);
    }

    #[test]
    fn bad_snapshots_are_errors() {
        for s in [
            "",
            "dock2 focus=0 max=- (A 0 0 0 1)",
            "dock1 focus=0 max=- (A 0 0 0)",
            "dock1 focus=0 max=- (A 0 3 0 1)",
            "dock1 focus=0 max=- (H 1.5 (A 0 0 0 1) (A 1 0 0 1))",
            "dock1 focus=0 max=- (H 0.5 (A 0 0 0 1) (A 0 0 0 1))",
            "dock1 focus=0 max=- (H 0.5 (A 0 0 0 1) (A 1 0 0 1)",
            "dock1 focus=0 max=- (A 0 0 0 1) junk",
        ] {
            assert!(Workspace::restore(s).is_err(), "{s:?}");
        }
        // a focus that does not exist falls back to the first area
        let w = Workspace::restore("dock1 focus=9 max=7 (A 3 0 0 1)").unwrap();
        assert_eq!((w.focus(), w.maximized()), (AreaId(3), None));
    }

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    fn drag(corner: Corner, from: (f32, f32), pos: (f32, f32)) -> CornerDrag {
        CornerDrag {
            area: AreaId(1),
            corner,
            from,
            pos,
        }
    }

    #[test]
    fn a_small_move_from_a_corner_does_nothing() {
        let src = r(0.0, 0.0, 200.0, 100.0);
        let d = drag(Corner::TopLeft, (1.0, 1.0), (4.0, 3.0));
        assert_eq!(corner_intent(&d, src, &[], None), Intent::None);
    }

    #[test]
    fn dragging_in_from_a_left_corner_splits_with_the_new_half_first() {
        let src = r(0.0, 0.0, 200.0, 100.0);
        let d = drag(Corner::TopLeft, (1.0, 1.0), (50.0, 10.0));
        match corner_intent(&d, src, &[], None) {
            Intent::Split {
                axis,
                ratio,
                new_first,
                ..
            } => {
                assert_eq!(axis, Axis::Row);
                assert!(new_first);
                assert!((ratio - 0.25).abs() < 1e-4);
            }
            i => panic!("{i:?}"),
        }
    }

    #[test]
    fn dragging_up_from_a_bottom_corner_splits_horizontally_new_half_last() {
        let src = r(0.0, 0.0, 200.0, 100.0);
        let d = drag(Corner::BottomRight, (199.0, 99.0), (190.0, 60.0));
        match corner_intent(&d, src, &[], None) {
            Intent::Split {
                axis,
                ratio,
                new_first,
                ..
            } => {
                assert_eq!(axis, Axis::Column);
                assert!(!new_first);
                // the new bottom half is 40 % of the height, so the first side keeps 60 %
                assert!((ratio - 0.6).abs() < 1e-3, "{ratio}");
            }
            i => panic!("{i:?}"),
        }
    }

    #[test]
    fn dragging_out_into_the_sibling_joins_and_into_anything_else_does_nothing() {
        let src = r(0.0, 0.0, 100.0, 100.0);
        let others = [
            (AreaId(2), r(105.0, 0.0, 100.0, 100.0)),
            (AreaId(3), r(0.0, 105.0, 100.0, 50.0)),
        ];
        let d = drag(Corner::TopRight, (99.0, 1.0), (150.0, 40.0));
        assert_eq!(
            corner_intent(&d, src, &others, Some(AreaId(2))),
            Intent::Join {
                keep: AreaId(1),
                remove: AreaId(2)
            }
        );
        let d = drag(Corner::BottomLeft, (1.0, 99.0), (30.0, 120.0));
        assert_eq!(
            corner_intent(&d, src, &others, Some(AreaId(2))),
            Intent::None
        );
        // the gap between areas is nothing
        let d = drag(Corner::TopRight, (99.0, 1.0), (102.0, 40.0));
        assert_eq!(
            corner_intent(&d, src, &others, Some(AreaId(2))),
            Intent::None
        );
    }

    #[test]
    fn only_a_lone_sibling_can_be_joined() {
        let (w, canvas, right, lib) = shell();
        // tree: H(V(canvas, lib), right)
        assert_eq!(w.sibling_area(canvas), Some(lib));
        assert_eq!(w.sibling_area(lib), Some(canvas));
        assert_eq!(w.sibling_area(right), None, "its sibling is two areas");
    }

    fn with_rects(w: &Workspace) {
        let mut m = w.painted.areas.borrow_mut();
        for (id, rc) in w.layout(1000.0, 600.0) {
            m.insert(id.0, rc);
        }
    }

    #[test]
    fn releasing_a_split_adds_an_area_on_the_swept_side() {
        let (mut w, canvas, _, _) = shell();
        with_rects(&w);
        let rc = w
            .layout(1000.0, 600.0)
            .into_iter()
            .find(|(i, _)| *i == canvas)
            .unwrap()
            .1;
        w.begin_corner(canvas, Corner::TopLeft, (rc.x + 1.0, rc.y + 1.0));
        w.drag_corner((rc.x + rc.w * 0.3, rc.y + 20.0));
        let done = w.end_corner(true);
        assert!(matches!(
            done,
            Intent::Split {
                new_first: true,
                ..
            }
        ));
        assert_eq!(w.areas().len(), 4);
        assert!(w.corner_drag().is_none());
        // the places keep their ids but the new half is first: both show panel 0
        assert_eq!(w.area(canvas).unwrap().panel(), 0);
    }

    #[test]
    fn releasing_a_join_closes_the_neighbor() {
        let (mut w, canvas, _, lib) = shell();
        with_rects(&w);
        let (rc, rl) = {
            let l = w.layout(1000.0, 600.0);
            let f = |id| l.iter().find(|(i, _)| *i == id).unwrap().1;
            (f(canvas), f(lib))
        };
        w.begin_corner(
            canvas,
            Corner::BottomRight,
            (rc.x + rc.w - 1.0, rc.y + rc.h - 1.0),
        );
        w.drag_corner((rl.x + 10.0, rl.y + 10.0));
        assert_eq!(
            w.corner_intent(),
            Intent::Join {
                keep: canvas,
                remove: lib
            }
        );
        w.end_corner(true);
        assert_eq!(w.areas().len(), 2);
        assert!(w.area(lib).is_none());
        assert_eq!(w.focus(), canvas);
    }

    #[test]
    fn cancelling_a_corner_drag_changes_nothing() {
        let (mut w, canvas, _, _) = shell();
        with_rects(&w);
        w.begin_corner(canvas, Corner::TopLeft, (1.0, 1.0));
        w.drag_corner((100.0, 100.0));
        assert_eq!(w.end_corner(false), Intent::None);
        assert_eq!(w.areas().len(), 3);
    }

    #[test]
    fn sibling_pairs_are_the_splits_of_two_single_areas() {
        let (w, canvas, right, lib) = shell();
        // H(V(canvas, lib), right): only canvas and lib can be joined
        assert_eq!(w.sibling_pairs(), vec![(canvas, lib)]);
        assert!(
            w.sibling_pairs()
                .iter()
                .all(|&(a, b)| a != right && b != right)
        );
        let one = Workspace::new(0);
        assert!(one.sibling_pairs().is_empty());
        // every pair is one the corner drag accepts
        for (a, b) in w.sibling_pairs() {
            assert_eq!(w.sibling_area(a), Some(b));
        }
    }
}
