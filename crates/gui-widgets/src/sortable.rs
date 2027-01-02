//! A list whose items are reordered by dragging.
//!
//! The container takes any elements (`div()`s with your own contents) and the app owns the order,
//! like every other piece of state: the widget reports a move, you apply it to your `Vec`.
//!
//! ```ignore
//! // state
//! sort: SortState,
//! layers: Vec<Layer>,
//!
//! // update
//! Msg::Sort(m) => {
//!     if let Some(Move { from, to }) = self.sort.apply(&m) {
//!         let item = self.layers.remove(from);
//!         self.layers.insert(to, item);
//!     }
//! }
//!
//! // view
//! sortable(&self.sort, Msg::Sort)
//!     .gap(1.0)
//!     .items(self.layers.iter().map(|l| layer_row(l)))
//! ```
//!
//! While a drag is on, the other items glide apart to open a hole where the item would land, and a
//! ghost of the item follows the pointer. The dragged item's own element stays where it is in the
//! tree (folded to nothing), so the pointer capture on its grip survives the whole drag.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gui_core::{Point, Rect};
use gui_style::{Styled, full, px};
use gui_ui::{Element, Overlay, Placement, div, text};

use crate::theme as t;

/// Pointer movement under this many px is a click, not a drag.
pub const DRAG_START: f32 = 4.0;

/// What the user did to a [`sortable`]. Feed it to [`SortState::apply`] in `update`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SortMsg {
    /// the pointer went down on item `index` (window space)
    Down {
        /// which item
        index: usize,
        /// where
        pos: (f32, f32),
    },
    /// the pointer moved (window space)
    Drag((f32, f32)),
    /// the pointer was released
    Up,
    /// the drag was interrupted
    Cancel,
}

/// One item moved: take it out of `from` and insert it at `to` (the index it has afterwards).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    /// where it was
    pub from: usize,
    /// where it goes
    pub to: usize,
}

#[derive(Clone, Copy, Debug)]
struct Active {
    index: usize,
    from: (f32, f32),
    pos: (f32, f32),
    started: bool,
}

/// How long the items take to glide into their new places, ms.
pub const GLIDE_MS: f32 = 140.0;

/// The drag in progress, and where the items were last painted. Keep one per list.
#[derive(Clone, Debug, Default)]
pub struct SortState {
    active: Option<Active>,
    /// Items dragged together with the active one (a multi-selection), as
    /// item indices. The app fills it in when the drag starts; the list folds
    /// them all and the drop moves them as one block. Cleared on release.
    group: Vec<usize>,
    /// where the items are now (the view fills it in as it paints)
    rects: Rc<RefCell<Vec<Rect>>>,
    /// where they were when the drag began: the drop gap is worked out against these, so the
    /// items gliding apart do not change the answer under the pointer
    slots: Vec<Rect>,
    /// whether the list lays out left to right (the view fills it in, like `rects`)
    horizontal: Rc<Cell<bool>>,
}

/// The gap a drop at `pos` lands in: `0` before the first item, `rects.len()` after the last.
/// An item's near half counts as before it. `horizontal` compares x instead of y.
pub fn drop_gap(rects: &[Rect], pos: (f32, f32), horizontal: bool) -> usize {
    rects
        .iter()
        .take_while(|r| {
            if horizontal {
                pos.0 >= r.x + r.w / 2.0
            } else {
                pos.1 >= r.y + r.h / 2.0
            }
        })
        .count()
}

/// The move that dropping item `from` into `gap` makes, or `None` if it would stay where it is.
pub fn gap_to_move(from: usize, gap: usize) -> Option<Move> {
    let to = if gap > from { gap - 1 } else { gap };
    (to != from).then_some(Move { from, to })
}

/// The smallest rect covering every rect in `rs`: the ghost's box for a group drag.
fn union_rects(rs: &[Rect]) -> Option<Rect> {
    let mut it = rs.iter();
    let first = it.next()?;
    let (mut x0, mut y0) = (first.x, first.y);
    let (mut x1, mut y1) = (first.x + first.w, first.y + first.h);
    for r in it {
        x0 = x0.min(r.x);
        y0 = y0.min(r.y);
        x1 = x1.max(r.x + r.w);
        y1 = y1.max(r.y + r.h);
    }
    Some(Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

impl SortState {
    /// A list with no drag in progress.
    pub fn new() -> SortState {
        SortState::default()
    }

    /// The index of the item being dragged (once the pointer has moved far enough).
    pub fn dragging(&self) -> Option<usize> {
        self.active.filter(|a| a.started).map(|a| a.index)
    }

    /// The items dragged together — the dragged one plus its [`SortState::set_group`]
    /// companions, sorted and deduped (`None` while nothing is being dragged).
    pub fn dragging_set(&self) -> Option<Vec<usize>> {
        let a = self.active.as_ref()?;
        if !a.started {
            return None;
        }
        let mut v = vec![a.index];
        v.extend(self.group.iter().copied().filter(|i| *i != a.index));
        v.sort_unstable();
        v.dedup();
        Some(v)
    }

    /// The items that ride along with the dragged one (a multi-selection moving
    /// as one block), as item indices. The app sets this when the drag starts;
    /// out-of-range indices are ignored while painting. A release clears it.
    pub fn set_group(&mut self, group: Vec<usize>) {
        self.group = group;
    }

    /// The gap the item would drop into now, `0..=len`.
    pub fn gap(&self) -> Option<usize> {
        let a = self.active.filter(|a| a.started)?;
        Some(drop_gap(&self.slots, a.pos, self.horizontal.get()))
    }

    /// Carry out what the user did. Returns the move when a drag ended over a different place.
    pub fn apply(&mut self, m: &SortMsg) -> Option<Move> {
        match *m {
            SortMsg::Down { index, pos } => {
                self.slots = self.rects.borrow().clone();
                self.active = Some(Active {
                    index,
                    from: pos,
                    pos,
                    started: false,
                });
                None
            }
            SortMsg::Drag(pos) => {
                if let Some(a) = &mut self.active {
                    a.pos = pos;
                    if !a.started {
                        a.started = (pos.0 - a.from.0).hypot(pos.1 - a.from.1) >= DRAG_START;
                    }
                }
                None
            }
            SortMsg::Up => {
                let gap = self.gap();
                let a = self.active.take();
                self.group.clear();
                gap_to_move(a?.index, gap?)
            }
            SortMsg::Cancel => {
                self.active = None;
                self.group.clear();
                None
            }
        }
    }
}

/// A reorderable list: add its items with [`Sortable::item`] / [`Sortable::items`], then use it
/// as an element. `wrap` turns a [`SortMsg`] into the app's message.
pub fn sortable<M: Clone + 'static>(
    state: &SortState,
    wrap: impl Fn(SortMsg) -> M + 'static,
) -> Sortable<M> {
    Sortable {
        state: state.clone(),
        wrap: Rc::new(wrap),
        items: Vec::new(),
        own_handle: Vec::new(),
        headers: Vec::new(),
        gap: 1.0,
        horizontal: false,
        handle: true,
        grip: None,
        ghost: None,
    }
}

/// See [`sortable`].
pub struct Sortable<M> {
    state: SortState,
    wrap: Rc<dyn Fn(SortMsg) -> M>,
    items: Vec<Element<M>>,
    /// per item: it brings its own drag handle ([`Sortable::item_with`])
    own_handle: Vec<bool>,
    /// per item: a row painted just *before* it ([`Sortable::headers`]) — a
    /// group heading, say. Painted, but not a sortable item: no rect goes into
    /// the drop maths and the move indices stay the item indices.
    headers: Vec<Option<Element<M>>>,
    gap: f32,
    horizontal: bool,
    handle: bool,
    grip: Option<Rc<dyn Fn(usize) -> Element<M>>>,
    ghost: Option<Rc<dyn Fn(usize) -> Element<M>>>,
}

/// Makes an element of an item the thing you grab: see [`Sortable::item_with`].
pub struct DragHandle<M> {
    index: usize,
    wrap: Rc<dyn Fn(SortMsg) -> M>,
}

impl<M: Clone + 'static> DragHandle<M> {
    /// Turn `e` into this item's drag handle (any element: a `div`, an icon, a label).
    pub fn attach(&self, e: impl Into<Element<M>>) -> Element<M> {
        attach_drag(e.into(), self.index, &self.wrap)
    }
}

/// The pointer handlers that make `e` start, follow and end the drag of item `index`; the same
/// element keeps the pointer capture for the whole drag.
fn attach_drag<M: Clone + 'static>(
    e: Element<M>,
    index: usize,
    wrap: &Rc<dyn Fn(SortMsg) -> M>,
) -> Element<M> {
    let (w_down, w_drag, w_up, w_cancel) = (wrap.clone(), wrap.clone(), wrap.clone(), wrap.clone());
    e.on_pointer_down(move |p| {
        Some(w_down(SortMsg::Down {
            index,
            pos: (p.pos.x, p.pos.y),
        }))
    })
    .on_pointer_drag(move |p| Some(w_drag(SortMsg::Drag((p.pos.x, p.pos.y)))))
    .on_pointer_up(move |_| Some(w_up(SortMsg::Up)))
    .on_pointer_cancel(move || Some(w_cancel(SortMsg::Cancel)))
}

impl<M: Clone + 'static> Sortable<M> {
    /// Add an item.
    pub fn item(mut self, e: impl Into<Element<M>>) -> Self {
        self.items.push(e.into());
        self.own_handle.push(false);
        self
    }

    /// Add an item that says itself which part of it starts the drag: `f` gets a [`DragHandle`]
    /// and wraps any element of the item with [`DragHandle::attach`]. That item gets no grip and
    /// is not draggable anywhere else.
    ///
    /// ```ignore
    /// .item_with(|h| {
    ///     div().flex_row().gap(2.0)
    ///         .child(h.attach(div().w(6.0).h(6.0).bg(rgb(0x64748b)).rounded(1.0)))   // the handle
    ///         .child(text(&layer.name))
    /// })
    /// ```
    pub fn item_with(mut self, f: impl FnOnce(DragHandle<M>) -> Element<M>) -> Self {
        let handle = DragHandle {
            index: self.items.len(),
            wrap: self.wrap.clone(),
        };
        self.items.push(f(handle));
        self.own_handle.push(true);
        self
    }

    /// Add several items.
    pub fn items<E: Into<Element<M>>>(mut self, it: impl IntoIterator<Item = E>) -> Self {
        for e in it {
            self = self.item(e);
        }
        self
    }

    /// A row painted just **before** each item, parallel to them: `headers[i]`
    /// is the row above item `i` (`None`: nothing). It is a heading, not a
    /// sortable item — it is not draggable, no rect of it enters the drop
    /// maths, and the move indices stay the item indices. A shorter list (or
    /// none) simply heads the first few items and nothing more.
    pub fn headers(mut self, h: Vec<Option<Element<M>>>) -> Self {
        self.headers = h;
        self
    }

    /// Space between items, scale units (default 1).
    pub fn gap(mut self, g: f32) -> Self {
        self.gap = g;
        self
    }

    /// Lay the items out left to right instead of top to bottom.
    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }

    /// What follows the pointer while item `i` is dragged: usually the same row the list shows
    /// for it, `|i| row(&items[i])`. It is shown at the item's size. The default is a plain
    /// translucent block.
    pub fn ghost(mut self, f: impl Fn(usize) -> Element<M> + 'static) -> Self {
        self.ghost = Some(Rc::new(f));
        self
    }

    /// Your own grip instead of the default ⠿ glyph: `f(i)` builds the element shown at the left
    /// of item `i` (an icon, a `div` with an SVG, ...); dragging it starts the drag. Give it its
    /// own size; it gets the pointer cursor.
    pub fn grip(mut self, f: impl Fn(usize) -> Element<M> + 'static) -> Self {
        self.grip = Some(Rc::new(f));
        self
    }

    /// Drag from anywhere on an item instead of from its grip. Buttons and other widgets inside
    /// an item keep working (they take the click), so use it when items have none of their own
    /// pointer handling, or leave the grip.
    pub fn whole_item(mut self) -> Self {
        self.handle = false;
        self
    }
}

impl<M: Clone + 'static> From<Sortable<M>> for Element<M> {
    fn from(s: Sortable<M>) -> Element<M> {
        let n = s.items.len();
        let (dragging, gap) = (s.state.dragging(), s.state.gap());
        // every item the drag carries: the dragged one plus its group
        let drag_set = s.state.dragging_set().unwrap_or_default();
        {
            let mut r = s.state.rects.borrow_mut();
            r.resize(
                n,
                Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 0.0,
                    h: 0.0,
                },
            );
        }
        let horizontal = s.horizontal;
        s.state.horizontal.set(horizontal);
        // the room the dragged items leave, and which item the hole opens before
        let size = drag_set
            .iter()
            .filter_map(|&i| s.state.slots.get(i))
            .fold(0.0, |acc, r| acc + if horizontal { r.w } else { r.h });
        let mut col = div().gap(s.gap);
        col = if horizontal {
            col.flex_row()
        } else {
            col.flex_col()
        };
        let mut headers = s.headers.into_iter();
        for (i, item) in s.items.into_iter().enumerate() {
            // this item's heading (a group header): painted, but not sortable
            if let Some(Some(h)) = headers.next() {
                col = col.child(h);
            }
            let rects = s.state.rects.clone();
            let own = s.own_handle[i];
            let folded = drag_set.contains(&i);
            // the grip (or the whole row) starts the drag; the same element keeps the capture
            let drag = |e: Element<M>| attach_drag(e, i, &s.wrap);
            let mut row = div().id(("sortable", i)).flex_row().gap(1.0);
            row = if horizontal {
                row.h(full())
            } else {
                row.w(full())
            };
            let body = div().flex_1().child(item);
            row = if own {
                // the item marks its own handle (`item_with`)
                row.child(body)
            } else if s.handle {
                let inner = match &s.grip {
                    Some(f) => f(i),
                    None => div()
                        .w(px(16.0))
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .child(text("\u{283f}").text_size(14.0).text_color(t::muted()))
                        .into(),
                };
                let grip = drag(inner.cursor(gui_core::CursorIcon::Pointer));
                row.child(grip).child(body)
            } else {
                drag(row).child(body)
            };
            if folded {
                // fold the dragged item to nothing; it stays in the tree so the capture holds
                row = if horizontal {
                    row.w(px(0.0)).min_w(px(0.0))
                } else {
                    row.h(px(0.0)).min_h(px(0.0))
                }
                .overflow_hidden();
            }
            // open the hole: before the item the drop would land in front of, or after the last
            let hole = |r: Element<M>, before: bool| match (horizontal, before) {
                (false, true) => r.mt(size / 4.0),
                (false, false) => r.mb(size / 4.0),
                (true, true) => r.ml(size / 4.0),
                (true, false) => r.mr(size / 4.0),
            };
            if gap == Some(i) {
                row = hole(row, true);
            } else if gap == Some(n) && i + 1 == n {
                row = hole(row, false);
            }
            // glide only while dragging. On release the app reorders its items, so each slot
            // shows different content at the place the hole had already pushed it to: gliding
            // then would replay the whole list sliding back, so the drop is a plain re-layout
            let row = if dragging.is_some() {
                row.layout_transition(GLIDE_MS)
            } else {
                row
            };
            let row = row.paint_with(move |r, _| {
                if let Some(slot) = rects.borrow_mut().get_mut(i) {
                    *slot = r;
                }
                false
            });
            col = col.child(row);
        }
        if let (Some(i), Some(a)) = (dragging, s.state.active) {
            // the ghost covers the whole dragged group, not just its anchor
            let slots: Vec<Rect> = drag_set
                .iter()
                .filter_map(|&j| s.state.slots.get(j).copied())
                .collect();
            if let Some(slot) = union_rects(&slots).or_else(|| s.state.slots.get(i).copied()) {
                // the ghost keeps the grab offset, and stays inside the list
                let (first, last) = (s.state.slots.first(), s.state.slots.last());
                let (x, y) = if horizontal {
                    let lo = first.map_or(slot.x, |r| r.x);
                    let hi = last.map_or(slot.x, |r| r.x + r.w) - slot.w;
                    ((slot.x + a.pos.0 - a.from.0).clamp(lo, hi.max(lo)), slot.y)
                } else {
                    let lo = first.map_or(slot.y, |r| r.y);
                    let hi = last.map_or(slot.y, |r| r.y + r.h) - slot.h;
                    (slot.x, (slot.y + a.pos.1 - a.from.1).clamp(lo, hi.max(lo)))
                };
                let inner = match &s.ghost {
                    Some(f) => f(i),
                    None => div(),
                };
                let ghost = div()
                    .w(px(slot.w))
                    .h(px(slot.h))
                    .overflow_hidden()
                    .rounded(1.0)
                    .bg(t::accent().with_alpha(0.22))
                    .border(1.0)
                    .border_color(t::accent())
                    .child(inner)
                    .click_through(true);
                col = col.overlay(Overlay::new(ghost, Placement::At(Point { x, y })));
            }
        }
        col
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: usize) -> Vec<Rect> {
        (0..n)
            .map(|i| Rect {
                x: 0.0,
                y: i as f32 * 20.0,
                w: 100.0,
                h: 18.0,
            })
            .collect()
    }

    #[test]
    fn the_gap_follows_the_item_midpoints() {
        let r = rows(3);
        assert_eq!(drop_gap(&r, (5.0, -50.0), false), 0);
        assert_eq!(drop_gap(&r, (5.0, 5.0), false), 0);
        assert_eq!(drop_gap(&r, (5.0, 12.0), false), 1);
        assert_eq!(drop_gap(&r, (5.0, 45.0), false), 2);
        assert_eq!(drop_gap(&r, (5.0, 500.0), false), 3);
        assert_eq!(drop_gap(&r, (10.0, 0.0), true), 0, "horizontal looks at x");
    }

    #[test]
    fn a_gap_becomes_the_index_after_removal() {
        assert_eq!(gap_to_move(0, 0), None);
        assert_eq!(gap_to_move(0, 1), None, "just after itself is where it is");
        assert_eq!(gap_to_move(0, 3), Some(Move { from: 0, to: 2 }));
        assert_eq!(gap_to_move(2, 0), Some(Move { from: 2, to: 0 }));
        assert_eq!(gap_to_move(2, 3), None);
        assert_eq!(gap_to_move(1, 0), Some(Move { from: 1, to: 0 }));
    }

    fn state(n: usize) -> SortState {
        let s = SortState::new();
        *s.rects.borrow_mut() = rows(n);
        s
    }

    #[test]
    fn a_click_is_not_a_drag() {
        let mut s = state(3);
        s.apply(&SortMsg::Down {
            index: 1,
            pos: (5.0, 25.0),
        });
        s.apply(&SortMsg::Drag((6.0, 26.0)));
        assert_eq!(s.dragging(), None);
        assert_eq!(s.apply(&SortMsg::Up), None);
    }

    #[test]
    fn dragging_to_the_end_moves_the_item() {
        let mut s = state(3);
        s.apply(&SortMsg::Down {
            index: 0,
            pos: (5.0, 5.0),
        });
        s.apply(&SortMsg::Drag((5.0, 60.0)));
        assert_eq!(s.dragging(), Some(0));
        assert_eq!(s.gap(), Some(3));
        assert_eq!(s.apply(&SortMsg::Up), Some(Move { from: 0, to: 2 }));
        assert_eq!(s.dragging(), None);
    }

    #[test]
    fn dropping_where_it_was_or_cancelling_moves_nothing() {
        let mut s = state(3);
        s.apply(&SortMsg::Down {
            index: 1,
            pos: (5.0, 25.0),
        });
        s.apply(&SortMsg::Drag((5.0, 28.0)));
        s.apply(&SortMsg::Drag((5.0, 31.0)));
        assert_eq!(s.apply(&SortMsg::Up), None);
        s.apply(&SortMsg::Down {
            index: 1,
            pos: (5.0, 25.0),
        });
        s.apply(&SortMsg::Drag((5.0, 70.0)));
        assert_eq!(s.apply(&SortMsg::Cancel), None);
        assert_eq!(s.dragging(), None);
    }

    #[test]
    fn the_widget_builds_for_every_state() {
        let mut s = state(2);
        let mk = |s: &SortState, whole: bool, h: bool| {
            let mut w = sortable(s, |_| 0u8).item(text("a")).item(text("b"));
            if whole {
                w = w.whole_item();
            }
            if h {
                w = w.horizontal();
            }
            let _: Element<u8> = w.into();
        };
        mk(&s, false, false);
        mk(&s, true, true);
        s.apply(&SortMsg::Down {
            index: 0,
            pos: (0.0, 0.0),
        });
        s.apply(&SortMsg::Drag((0.0, 100.0)));
        mk(&s, false, false);
    }

    #[test]
    fn a_drag_group_rides_along_with_the_anchor() {
        let mut s = state(3);
        s.apply(&SortMsg::Down {
            index: 0,
            pos: (5.0, 5.0),
        });
        s.set_group(vec![2]);
        s.apply(&SortMsg::Drag((5.0, 60.0)));
        assert_eq!(s.dragging(), Some(0));
        assert_eq!(s.dragging_set(), Some(vec![0, 2]));
        // the hole still follows the anchor's gap
        assert_eq!(s.gap(), Some(3));
        assert_eq!(s.apply(&SortMsg::Up), Some(Move { from: 0, to: 2 }));
        // the release clears the group
        assert_eq!(s.dragging_set(), None);
        s.apply(&SortMsg::Down {
            index: 1,
            pos: (5.0, 25.0),
        });
        s.set_group(vec![0]);
        s.apply(&SortMsg::Drag((5.0, 80.0)));
        assert_eq!(s.dragging_set(), Some(vec![0, 1]));
        assert_eq!(s.apply(&SortMsg::Cancel), None);
        assert_eq!(s.dragging_set(), None);
    }

    #[test]
    fn the_widget_builds_for_a_group_drag() {
        let mut s = state(3);
        s.apply(&SortMsg::Down {
            index: 0,
            pos: (0.0, 0.0),
        });
        s.set_group(vec![2]);
        s.apply(&SortMsg::Drag((0.0, 100.0)));
        let _: Element<u8> = sortable(&s, |_| 0u8)
            .item(text("a"))
            .item(text("b"))
            .item(text("c"))
            .ghost(|i| text(format!("{i}")))
            .into();
    }

    #[test]
    fn the_gap_uses_the_slots_from_when_the_drag_began() {
        let mut s = state(3);
        s.apply(&SortMsg::Down {
            index: 0,
            pos: (5.0, 5.0),
        });
        // the items glide apart: the live rectangles move, the answer must not
        *s.rects.borrow_mut() = rows(3)
            .into_iter()
            .map(|r| Rect {
                y: r.y + 100.0,
                ..r
            })
            .collect();
        s.apply(&SortMsg::Drag((5.0, 45.0)));
        assert_eq!(s.gap(), Some(2));
    }

    #[test]
    fn the_ghost_and_the_hole_build() {
        let mut s = state(3);
        s.apply(&SortMsg::Down {
            index: 1,
            pos: (5.0, 25.0),
        });
        s.apply(&SortMsg::Drag((5.0, 70.0)));
        for h in [false, true] {
            let mut w = sortable(&s, |_| 0u8)
                .item(text("a"))
                .item(text("b"))
                .item(text("c"))
                .ghost(|i| text(format!("{i}")));
            if h {
                w = w.horizontal();
            }
            let _: Element<u8> = w.into();
        }
    }

    fn cols(n: usize) -> Vec<Rect> {
        (0..n)
            .map(|i| Rect {
                x: i as f32 * 60.0,
                y: 0.0,
                w: 58.0,
                h: 20.0,
            })
            .collect()
    }

    #[test]
    fn a_horizontal_list_compares_x_not_y() {
        // regression: the state did not know the list was horizontal, so it compared the
        // pointer's y with the item midpoints and an item could not be dropped between others
        let mut s = SortState::new();
        *s.rects.borrow_mut() = cols(3);
        // painting the list tells the state which way it runs
        let _: Element<u8> = sortable(&s, |_| 0u8)
            .horizontal()
            .item(text("a"))
            .item(text("b"))
            .item(text("c"))
            .into();
        s.apply(&SortMsg::Down {
            index: 2,
            pos: (150.0, 10.0),
        });
        s.apply(&SortMsg::Drag((70.0, 10.0)));
        assert_eq!(s.gap(), Some(1), "between the first and the second");
        assert_eq!(s.apply(&SortMsg::Up), Some(Move { from: 2, to: 1 }));
    }

    #[test]
    fn custom_grips_and_marked_handles_build() {
        let s = state(2);
        let _: Element<u8> = sortable(&s, |_| 0u8)
            .grip(|i| text(format!("{i}")))
            .item(text("a"))
            .item(text("b"))
            .into();
        let _: Element<u8> = sortable(&s, |_| 0u8)
            .item_with(|h| div().child(h.attach(div())).child(text("a")))
            .item(text("b"))
            .into();
    }
}
