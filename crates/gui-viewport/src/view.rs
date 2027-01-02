//! The viewport's state, painting and the plugin that wires it onto an element.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gui_core::{
    AuxPhase, Color, Corners, DrawCmd, Image, Key, KeyEvent, Modifiers, MouseButton, Point, Rect,
    request_repaint,
};
use gui_ui::{Element, Plugin};

use crate::geom::{
    Gesture, Handle, Mods, P, SCALE_HANDLES, View, Xform, ZOOM_MAX, ZOOM_MIN, handle_pos, hit,
    snap_move, MIN_SIZE,
};

/// A layer as the viewport needs to know it: where it is, and whether it may be touched.
/// The pixels stay with the host, which composites them (see [`Viewport::set_image`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerBox {
    /// The host's id for the layer.
    pub id: u64,
    /// Placement on the canvas.
    pub xf: Xform,
    /// A locked layer can be selected but not transformed.
    pub locked: bool,
    /// A hidden layer cannot be picked.
    pub visible: bool,
}

impl LayerBox {
    /// A visible, unlocked layer.
    pub fn new(id: u64, xf: Xform) -> LayerBox {
        LayerBox {
            id,
            xf,
            locked: false,
            visible: true,
        }
    }
}

/// What the user did. Turn these into messages with [`ImageView::on_event`].
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The selection changed (a click, a shift-click toggle, or a deselect on
    /// empty space). Carries the whole selection — the anchor layer first,
    /// then the extras. The viewport has already changed its own selection;
    /// mirror it in the layer list.
    Select(Vec<u64>),
    /// Layers are being dragged right now (one entry per moved layer, so a
    /// multi-selection transform reports all of them). Recomposite for a live
    /// preview, but do not make an undo step: wait for [`Event::Committed`].
    /// Also sent when Esc puts the layers back.
    Transforming {
        /// per layer: `(id, where it is now)`
        changes: Vec<(u64, Xform)>,
    },
    /// A transform finished (pointer released, or an arrow-key nudge): one
    /// entry per moved layer. One undo step.
    Committed {
        /// per layer: `(id, where it was before the gesture, where it is now)`
        changes: Vec<(u64, Xform, Xform)>,
    },
    /// The zoom changed (wheel, fit, 1:1, ...): refresh the "100 %" label.
    Zoomed(f32),
    /// Ctrl+Z while the viewport owns the keys: the app's keymap never sees
    /// it (see `own_keys`), so surface it here for the host to undo.
    Undo,
    /// Ctrl+Y / Ctrl+Shift+Z while the viewport owns the keys.
    Redo,
    /// A node gizmo handle (see [`Gizmo`]) was grabbed: the host should open
    /// its undo gesture.
    GizmoGrabbed {
        /// the host's own handle id
        handle: usize,
    },
    /// A grabbed node gizmo handle moved. The host turns it into new parameter
    /// values. Sent while the pointer moves; do not make an undo step per event.
    GizmoDragged {
        /// the host's own handle id
        handle: usize,
        /// the pointer's position in canvas (image) px
        at: P,
    },
    /// The grabbed node gizmo handle was released (or Esc cancelled it): the
    /// host closes its undo gesture.
    GizmoReleased {
        /// the host's own handle id
        handle: usize,
    },
}

/// Extra on-canvas handles for a node's parameters — a gradient's stops, an
/// iris blur's focus ellipse — drawn over the canvas and dragged back to the
/// host, which owns the geometry and writes the resulting values. The viewport
/// hit-tests the handles, paints them through [`Gizmo::paint`] and reports
/// grabs/drags/releases as [`Event::GizmoGrabbed`]/[`Event::GizmoDragged`]/
/// [`Event::GizmoReleased`]; it knows nothing about what a handle means.
///
/// Set one with [`Viewport::set_gizmo`]; it takes the pointer before the layer
/// under it, like the legacy canvas's node handles did.
pub trait Gizmo {
    /// The handles' positions in canvas (image) px, in priority order, each
    /// with the host's handle id.
    fn handles(&self) -> Vec<(usize, P)>;
    /// Paint the gizmo over the canvas. `at` maps a canvas point to window px
    /// (the same space the other [`DrawCmd`]s use); `hot` is the handle under
    /// the pointer, or the one being dragged.
    fn paint(&self, at: &dyn Fn(P) -> (f32, f32), hot: Option<usize>, out: &mut Vec<DrawCmd>);
    /// How close (window px) the pointer must be to grab a handle.
    fn reach(&self) -> f32 {
        10.0
    }
}

enum Drag {
    None,
    Pan { from: P, origin: P, moved: bool },
    Transform {
        g: Gesture,
        /// the layers the transform acts on (selected, visible, unlocked)
        ids: Vec<u64>,
        /// their placements when the drag began (parallel to `ids`)
        starts: Vec<Xform>,
        /// `Some`: the gesture runs on this box — the union of the selection
        /// (several layers selected). `None`: it runs on the single layer's
        /// own placement, so a rotated layer scales in its own frame.
        frame: Option<Xform>,
    },
    /// A node gizmo handle (see [`Gizmo`]) is being dragged.
    Gizmo { handle: usize },
}

/// The axis-aligned box covering every given placement: the group's gizmo.
fn union_box(xfs: &[Xform]) -> Xform {
    let mut b = xfs[0].bounds();
    for x in &xfs[1..] {
        let c = x.bounds();
        b = (b.0.min(c.0), b.1.min(c.1), b.2.max(c.2), b.3.max(c.3));
    }
    Xform::from_rect(b.0, b.1, b.2 - b.0, b.3 - b.1)
}

/// The viewport's state. Reach it with [`ImageView::with`].
pub struct Viewport {
    canvas: (f32, f32),
    image: Option<Image>,
    layers: Vec<LayerBox>,
    /// The anchor layer of the selection (the one whose box the Layer list
    /// shows as primary); `None` when nothing is selected.
    selected: Option<u64>,
    /// Extra selected layers beyond the anchor, in the order they were added
    /// (shift-clicks). The selection is `selected` + `also`.
    also: Vec<u64>,
    view: View,
    size: (f32, f32),
    fit_pending: bool,
    drag: Drag,
    mouse: P,
    hover: Option<Handle>,
    /// The node gizmo overlay (see [`Gizmo`]), if the host set one.
    gizmo: Option<Rc<dyn Gizmo>>,
    /// The gizmo handle under the pointer, or the one being dragged.
    gizmo_hot: Option<usize>,
    dirty: bool,
    reported_zoom: f32,
    /// Scale keeps the aspect ratio (Shift inverts it while dragging). Default on.
    pub keep_ratio: bool,
    /// Moving snaps to the canvas edges and center. Default on.
    pub snap: bool,
    /// Largest zoom `fit` picks (1.0: small canvases are shown at 100 %, not enlarged).
    pub fit_max: f32,
}

const MARGIN: f32 = 24.0;
const SNAP_PX: f32 = 6.0;

impl Viewport {
    fn new(canvas: (f32, f32)) -> Viewport {
        Viewport {
            canvas,
            image: None,
            layers: Vec::new(),
            selected: None,
            also: Vec::new(),
            view: View {
                origin: (0.0, 0.0),
                zoom: 1.0,
            },
            size: (0.0, 0.0),
            fit_pending: true,
            drag: Drag::None,
            mouse: (0.0, 0.0),
            hover: None,
            gizmo: None,
            gizmo_hot: None,
            dirty: false,
            reported_zoom: 0.0,
            keep_ratio: true,
            snap: true,
            fit_max: 1.0,
        }
    }

    /// Set (or clear, with `None`) the node gizmo overlay (see [`Gizmo`]). The
    /// gizmo's handles take the pointer before the layer under them and are
    /// painted over everything; drags on them surface as the
    /// [`Event::GizmoGrabbed`]/[`Event::GizmoDragged`]/[`Event::GizmoReleased`]
    /// events.
    pub fn set_gizmo(&mut self, gizmo: Option<Rc<dyn Gizmo>>) {
        self.gizmo = gizmo;
        // keep `gizmo_hot` / an in-flight `Drag::Gizmo`: the host re-pushes the
        // same logical gizmo (updated values) while a handle is being dragged,
        // and handle ids are stable, so the drag must survive the swap.
        if self.gizmo.is_none() {
            self.gizmo_hot = None;
            if let Drag::Gizmo { .. } = self.drag {
                self.drag = Drag::None;
            }
        }
        self.dirty = true;
    }

    /// The node gizmo handle under the pointer (window px), if any: the closest
    /// within [`Gizmo::reach`], the earlier one when they overlap.
    fn gizmo_pick(&self, p: P) -> Option<usize> {
        let g = self.gizmo.as_ref()?;
        let reach = g.reach();
        let mut best: Option<(usize, f32)> = None;
        for &(h, cp) in &g.handles() {
            let q = self.view.to_screen(cp);
            let d = (q.0 - p.0).hypot(q.1 - p.1);
            if d <= reach && best.is_none_or(|(_, bd)| d + 0.5 < bd) {
                best = Some((h, d));
            }
        }
        best.map(|(h, _)| h)
    }

    /// The canvas size, image px.
    pub fn canvas_size(&self) -> (f32, f32) {
        self.canvas
    }

    /// Change the canvas size (and refit).
    pub fn set_canvas_size(&mut self, w: f32, h: f32) {
        self.canvas = (w, h);
        self.fit();
    }

    /// Show this composited image over the canvas. Its pixels are stretched over the whole
    /// canvas, so it can be a reduced-size preview. It is drawn as is: layers, blending and
    /// rotation are the host's.
    pub fn set_image(&mut self, image: Option<Image>) {
        self.image = image;
        self.dirty = true;
    }

    /// The layers, bottom first (the last is on top and is picked first).
    pub fn set_layers(&mut self, layers: Vec<LayerBox>) {
        self.layers = layers;
        let gone = |id: u64| !self.layers.iter().any(|l| l.id == id);
        if self.selected.is_some_and(|s| gone(s)) {
            self.selected = None;
        }
        self.also.retain(|s| !gone(*s));
        self.dirty = true;
    }

    /// The layers.
    pub fn layers(&self) -> &[LayerBox] {
        &self.layers
    }

    /// Select a single layer (or none), as the layer list does; any
    /// multi-selection is dropped.
    pub fn select(&mut self, id: Option<u64>) {
        if self.selected != id || !self.also.is_empty() {
            self.selected = id;
            self.also.clear();
            self.dirty = true;
        }
    }

    /// Select `primary` plus the extra `also` layers (a multi-selection),
    /// keeping ids that no longer have a layer out of the selection.
    pub fn set_selection(&mut self, primary: Option<u64>, also: &[u64]) {
        let live = |id: u64| self.layers.iter().any(|l| l.id == id);
        let primary = primary.filter(|&p| live(p));
        let mut also: Vec<u64> = also
            .iter()
            .copied()
            .filter(|&a| live(a) && Some(a) != primary)
            .collect();
        also.dedup();
        if self.selected != primary || self.also != also {
            self.selected = primary;
            self.also = also;
            self.dirty = true;
        }
    }

    /// The selected layer (the anchor).
    pub fn selected(&self) -> Option<u64> {
        self.selected
    }

    /// The whole selection: the anchor first, then the extras.
    pub fn selection(&self) -> Vec<u64> {
        self.selected
            .into_iter()
            .chain(self.also.iter().copied())
            .collect()
    }

    /// Whether `id` is part of the selection.
    pub fn is_selected(&self, id: u64) -> bool {
        self.selected == Some(id) || self.also.contains(&id)
    }

    /// Shift-click toggle, mirroring the layer list's shift-select: dropping
    /// the anchor promotes the most recent extra; dropping an extra removes
    /// it; adding to a non-empty selection appends; adding to an empty one
    /// makes the layer the anchor.
    fn toggle_selected(&mut self, id: u64) {
        if self.selected == Some(id) {
            self.selected = self.also.pop();
        } else if let Some(pos) = self.also.iter().position(|&u| u == id) {
            self.also.remove(pos);
        } else if self.selected.is_some() {
            self.also.push(id);
        } else {
            self.selected = Some(id);
        }
        self.dirty = true;
    }

    /// Where a layer is. A drag in progress is included.
    pub fn xform(&self, id: u64) -> Option<Xform> {
        self.layers.iter().find(|l| l.id == id).map(|l| l.xf)
    }

    /// Place a layer (the inspector's number fields do this). Does not send an event.
    pub fn set_xform(&mut self, id: u64, xf: Xform) {
        if let Some(l) = self.layers.iter_mut().find(|l| l.id == id) {
            l.xf = xf;
            self.dirty = true;
        }
    }

    /// Fit the canvas into the viewport (also `0` or Home with the viewport focused).
    pub fn fit(&mut self) {
        self.fit_pending = true;
        self.dirty = true;
    }

    /// Show the canvas at 100 %, centered ("1:1", also `1`).
    pub fn actual_size(&mut self) {
        self.zoom_to(1.0);
    }

    /// Zoom to `z` (1.0 = 100 %), centered on the canvas.
    pub fn zoom_to(&mut self, z: f32) {
        self.fit_pending = false;
        let z = z.clamp(ZOOM_MIN, ZOOM_MAX);
        self.view = View::centered(self.canvas.0, self.canvas.1, self.size.0, self.size.1, z);
        self.dirty = true;
    }

    /// Zoom by `factor` about the middle of the viewport (the toolbar's + and -).
    pub fn zoom_by(&mut self, factor: f32) {
        self.fit_pending = false;
        self.view
            .zoom_at((self.size.0 / 2.0, self.size.1 / 2.0), factor);
        self.dirty = true;
    }

    /// The zoom, 1.0 = 100 %.
    pub fn zoom(&self) -> f32 {
        self.view.zoom
    }

    /// A viewport point (local px) to image px.
    pub fn to_image(&self, p: P) -> P {
        self.view.to_image(p)
    }

    /// An image point to viewport px (local).
    pub fn to_screen(&self, p: P) -> P {
        self.view.to_screen(p)
    }

    fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    fn settle(&mut self) {
        if self.fit_pending && self.size.0 > 1.0 && self.size.1 > 1.0 {
            self.fit_pending = false;
            self.view = View::fit(
                self.canvas.0,
                self.canvas.1,
                self.size.0,
                self.size.1,
                MARGIN,
                self.fit_max,
            );
            self.dirty = true;
        }
    }

    fn zoom_event(&mut self) -> Option<Event> {
        if (self.view.zoom - self.reported_zoom).abs() > 1e-6 {
            self.reported_zoom = self.view.zoom;
            Some(Event::Zoomed(self.view.zoom))
        } else {
            None
        }
    }

    fn pick(&self, img: P) -> Option<&LayerBox> {
        self.layers
            .iter()
            .rev()
            .find(|l| l.visible && l.xf.contains(img))
    }

    /// The selected layers a transform can act on: visible and unlocked, in
    /// stack order.
    fn transformable(&self) -> Vec<u64> {
        self.layers
            .iter()
            .filter(|l| l.visible && !l.locked && self.is_selected(l.id))
            .map(|l| l.id)
            .collect()
    }

    /// The frame the transform gizmo sits on: the single selected layer's own
    /// box (so a rotated layer's gizmo stays aligned with it), or the union
    /// box of the transformable selection. `None` when nothing selected can
    /// be transformed — no gizmo is drawn and no handle is grabbed.
    fn gizmo_frame(&self) -> Option<Xform> {
        let ids = self.transformable();
        let xfs: Vec<Xform> = ids
            .iter()
            .filter_map(|id| self.layers.iter().find(|l| l.id == *id).map(|l| l.xf))
            .collect();
        if xfs.is_empty() {
            return None;
        }
        Some(if xfs.len() == 1 {
            xfs[0]
        } else {
            union_box(&xfs)
        })
    }

    /// Begin dragging the transformable selection with handle `h`, the
    /// pointer at image point `img`. One layer: the gesture runs on its own
    /// placement; several: on their union box, and the result is spread over
    /// every layer.
    fn transform_drag(&self, h: Handle, img: P) -> Drag {
        let ids = self.transformable();
        let starts: Vec<Xform> = ids
            .iter()
            .filter_map(|id| self.layers.iter().find(|l| l.id == *id).map(|l| l.xf))
            .collect();
        if ids.len() == 1 {
            Drag::Transform {
                g: Gesture::new(h, starts[0], img),
                ids,
                starts,
                frame: None,
            }
        } else {
            let frame = union_box(&starts);
            Drag::Transform {
                g: Gesture::new(h, frame, img),
                ids,
                starts,
                frame: Some(frame),
            }
        }
    }

    fn pointer_down(&mut self, p: P, size: (f32, f32), mods: Modifiers) -> Option<Event> {
        self.size = size;
        self.settle();
        self.mouse = p;
        let img = self.view.to_image(p);
        // a node gizmo handle (gradient stop, iris focus, ...) wins over
        // everything: it edits a node's parameters, not the layer placement
        if let Some(h) = self.gizmo_pick(p) {
            self.drag = Drag::Gizmo { handle: h };
            self.gizmo_hot = Some(h);
            self.dirty = true;
            return Some(Event::GizmoGrabbed { handle: h });
        }
        // a scale/rotate handle of the selection's gizmo wins over picking:
        // transform the whole selection through it
        if let Some(frame) = self.gizmo_frame() {
            if let Some(h) = hit(&frame, &self.view, p) {
                if matches!(h, Handle::Scale(..) | Handle::Rotate) {
                    self.drag = self.transform_drag(h, img);
                    return None;
                }
            }
        }
        if let Some(l) = self.pick(img).copied() {
            let before = self.selection();
            if mods.shift {
                self.toggle_selected(l.id);
            } else if !self.is_selected(l.id) {
                self.selected = Some(l.id);
                self.also.clear();
                self.dirty = true;
            }
            // pressing a layer that is already selected keeps the selection,
            // so the drag carries the whole group, Photoshop-style; shift
            // belongs to the selection (toggle), it never starts a drag
            if !mods.shift
                && self.is_selected(l.id)
                && !l.locked
                && !self.transformable().is_empty()
            {
                self.drag = self.transform_drag(Handle::Move, img);
            }
            let after = self.selection();
            return (after != before).then_some(Event::Select(after));
        }
        self.drag = Drag::Pan {
            from: p,
            origin: self.view.origin,
            moved: false,
        };
        None
    }

    fn pointer_drag(&mut self, p: P, mods: Modifiers) -> Option<Event> {
        self.mouse = p;
        let img = self.view.to_image(p);
        // take the drag out of the borrow: the transform arm writes layers
        let mut drag = std::mem::replace(&mut self.drag, Drag::None);
        let event = match &mut drag {
            Drag::None => None,
            Drag::Pan {
                from,
                origin,
                moved,
            } => {
                if (p.0 - from.0).hypot(p.1 - from.1) > 2.0 {
                    *moved = true;
                }
                self.view.origin = (origin.0 + p.0 - from.0, origin.1 + p.1 - from.1);
                self.fit_pending = false;
                self.dirty = true;
                None
            }
            Drag::Gizmo { handle } => Some(Event::GizmoDragged {
                handle: *handle,
                at: img,
            }),
            Drag::Transform {
                g,
                ids,
                starts,
                frame,
            } => {
                let (g, ids, starts, frame) = (*g, ids.clone(), starts.clone(), *frame);
                let m = Mods {
                    shift: mods.shift,
                    alt: mods.alt,
                };
                match frame {
                    None => {
                        let id = ids[0];
                        let mut xf = g.apply(img, m, self.keep_ratio);
                        if self.snap && g.handle == Handle::Move && !mods.ctrl {
                            xf = snap_move(
                                xf,
                                self.canvas.0,
                                self.canvas.1,
                                SNAP_PX / self.view.zoom,
                            );
                        }
                        self.set_xform(id, xf);
                        Some(Event::Transforming {
                            changes: vec![(id, xf)],
                        })
                    }
                    Some(frame) => {
                        let res = g.apply(img, m, self.keep_ratio);
                        let mut changes = Vec::with_capacity(ids.len());
                        match g.handle {
                            Handle::Move => {
                                let mut res = res;
                                if self.snap && !mods.ctrl {
                                    res = snap_move(
                                        res,
                                        self.canvas.0,
                                        self.canvas.1,
                                        SNAP_PX / self.view.zoom,
                                    );
                                }
                                let (dx, dy) = (res.cx - frame.cx, res.cy - frame.cy);
                                for (&id, s0) in ids.iter().zip(&starts) {
                                    let xf = Xform {
                                        cx: s0.cx + dx,
                                        cy: s0.cy + dy,
                                        ..*s0
                                    };
                                    self.set_xform(id, xf);
                                    changes.push((id, xf));
                                }
                            }
                            Handle::Rotate => {
                                let drot = res.rot - frame.rot;
                                let (sr, cr) = drot.sin_cos();
                                for (&id, s0) in ids.iter().zip(&starts) {
                                    let (dx, dy) = (s0.cx - frame.cx, s0.cy - frame.cy);
                                    let xf = Xform {
                                        cx: frame.cx + dx * cr - dy * sr,
                                        cy: frame.cy + dx * sr + dy * cr,
                                        rot: s0.rot + drot,
                                        ..*s0
                                    };
                                    self.set_xform(id, xf);
                                    changes.push((id, xf));
                                }
                            }
                            Handle::Scale(sx, sy) => {
                                let kx = res.w / frame.w.max(f32::EPSILON);
                                let ky = res.h / frame.h.max(f32::EPSILON);
                                // the point that stays put: the opposite
                                // handle, or the center with Alt
                                let anchor = if mods.alt {
                                    (frame.cx, frame.cy)
                                } else {
                                    frame.point((
                                        -sx as f32 * frame.w / 2.0,
                                        -sy as f32 * frame.h / 2.0,
                                    ))
                                };
                                for (&id, s0) in ids.iter().zip(&starts) {
                                    let xf = Xform {
                                        cx: anchor.0 + (s0.cx - anchor.0) * kx,
                                        cy: anchor.1 + (s0.cy - anchor.1) * ky,
                                        w: (s0.w * kx).max(MIN_SIZE),
                                        h: (s0.h * ky).max(MIN_SIZE),
                                        rot: s0.rot,
                                    };
                                    self.set_xform(id, xf);
                                    changes.push((id, xf));
                                }
                            }
                        }
                        Some(Event::Transforming { changes })
                    }
                }
            }
        };
        self.drag = drag;
        event
    }

    fn pointer_up(&mut self) -> Option<Event> {
        self.dirty = true;
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Transform { ids, starts, .. } => {
                let mut changes = Vec::new();
                for (&id, s0) in ids.iter().zip(&starts) {
                    if let Some(after) = self.xform(id) {
                        if after != *s0 {
                            changes.push((id, *s0, after));
                        }
                    }
                }
                (!changes.is_empty()).then_some(Event::Committed { changes })
            }
            Drag::Pan { moved: false, .. } if !self.selection().is_empty() => {
                // a click on empty canvas deselects
                self.selected = None;
                self.also.clear();
                Some(Event::Select(Vec::new()))
            }
            Drag::Gizmo { handle } => {
                self.gizmo_hot = None;
                Some(Event::GizmoReleased { handle })
            }
            _ => None,
        }
    }

    fn cancel(&mut self) -> Option<Event> {
        self.dirty = true;
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Transform { ids, starts, .. } => {
                let mut changes = Vec::new();
                for (&id, s0) in ids.iter().zip(&starts) {
                    self.set_xform(id, *s0);
                    changes.push((id, *s0));
                }
                Some(Event::Transforming { changes })
            }
            Drag::Pan { origin, .. } => {
                self.view.origin = origin;
                None
            }
            // Esc while dragging a node handle just lets go of it: the values
            // already written stay (the host closes the gesture on release)
            Drag::Gizmo { handle } => {
                self.gizmo_hot = None;
                Some(Event::GizmoReleased { handle })
            }
            Drag::None => None,
        }
    }

    fn pointer_move(&mut self, p: P) {
        self.mouse = p;
        let h = self.gizmo_frame().and_then(|f| hit(&f, &self.view, p));
        if h != self.hover {
            self.hover = h;
            self.dirty = true;
        }
        // the node gizmo handle under the pointer (kept while it is dragged)
        if !matches!(self.drag, Drag::Gizmo { .. }) {
            let g = self.gizmo_pick(p);
            if g != self.gizmo_hot {
                self.gizmo_hot = g;
                self.dirty = true;
            }
        }
    }

    fn wheel(&mut self, dx: f32, dy: f32, mods: Modifiers) -> Option<Event> {
        self.fit_pending = false;
        if mods.shift {
            self.view.origin.0 -= dy * 40.0;
        } else if mods.ctrl {
            self.view.origin.1 -= dy * 40.0;
        } else {
            self.view.origin.0 -= dx * 40.0;
            if dy != 0.0 {
                self.view.zoom_at(self.mouse, 1.1f32.powf(dy));
            }
        }
        self.dirty = true;
        self.zoom_event()
    }

    fn key_down(&mut self, k: &KeyEvent) -> Option<Event> {
        if k.mods.ctrl && !k.mods.alt {
            match k.key {
                Key::Char('z') | Key::Char('Z') => {
                    return Some(if k.mods.shift {
                        Event::Redo
                    } else {
                        Event::Undo
                    });
                }
                Key::Char('y') | Key::Char('Y') => return Some(Event::Redo),
                _ => {}
            }
        }
        let step = if k.mods.shift { 10.0 } else { 1.0 };
        let nudge = match k.key {
            Key::Left => Some((-step, 0.0)),
            Key::Right => Some((step, 0.0)),
            Key::Up => Some((0.0, -step)),
            Key::Down => Some((0.0, step)),
            _ => None,
        };
        if let Some((dx, dy)) = nudge {
            // nudge the whole selection, one layer at a time
            let ids = self.transformable();
            if ids.is_empty() {
                return None;
            }
            let mut changes = Vec::with_capacity(ids.len());
            for id in ids {
                let Some(l) = self.layers.iter().find(|l| l.id == id).copied() else {
                    continue;
                };
                let after = Xform {
                    cx: l.xf.cx + dx,
                    cy: l.xf.cy + dy,
                    ..l.xf
                };
                self.set_xform(id, after);
                changes.push((id, l.xf, after));
            }
            return (!changes.is_empty()).then_some(Event::Committed { changes });
        }
        match k.key {
            Key::Escape => self.cancel(),
            Key::Home | Key::Char('0') => {
                self.fit();
                None
            }
            Key::Char('1') => {
                self.actual_size();
                self.zoom_event()
            }
            Key::Char('=') | Key::Char('+') => {
                self.zoom_by(1.25);
                self.zoom_event()
            }
            Key::Char('-') => {
                self.zoom_by(0.8);
                self.zoom_event()
            }
            _ => None,
        }
    }
}

/// An image viewport: pan, zoom, a checkerboard under the canvas, and a transform gizmo on the
/// selection (shift-click adds layers to it; the gizmo then covers the whole selection and
/// transforms it as one group). It owns its [`Viewport`] state; clone the handle to keep one in
/// the app and put another on an element:
///
/// ```ignore
/// // in the app's state
/// view: ImageView<Msg>,
/// // in `view`
/// div().size(full()).plug(self.view.clone())
/// ```
///
/// Pointer, wheel and key events go straight to the state and the viewport repaints itself:
/// no `update` and no `view` run while the user pans, zooms or drags a layer. Only the
/// [`Event`]s the app asked for with [`ImageView::on_event`] become messages.
pub struct ImageView<M> {
    state: Rc<RefCell<Viewport>>,
    mods: Rc<Cell<Modifiers>>,
    on_event: Option<Rc<dyn Fn(&Event) -> Option<M>>>,
}

impl<M> Clone for ImageView<M> {
    fn clone(&self) -> Self {
        ImageView {
            state: self.state.clone(),
            mods: self.mods.clone(),
            on_event: self.on_event.clone(),
        }
    }
}

impl<M: 'static> ImageView<M> {
    /// A viewport for a canvas of `width × height` image px.
    pub fn new(width: f32, height: f32) -> Self {
        ImageView {
            state: Rc::new(RefCell::new(Viewport::new((width, height)))),
            mods: Rc::new(Cell::new(Modifiers::default())),
            on_event: None,
        }
    }

    /// Be told what the user does: turn an [`Event`] into a message (or `None` to ignore it).
    /// The callback may call [`ImageView::with`].
    pub fn on_event(mut self, f: impl Fn(&Event) -> Option<M> + 'static) -> Self {
        self.on_event = Some(Rc::new(f));
        self
    }

    /// Read or change the viewport state. Repaints if it changed. Do not call it from inside
    /// another `with` on the same viewport.
    pub fn with<R>(&self, f: impl FnOnce(&mut Viewport) -> R) -> R {
        let mut s = self.state.borrow_mut();
        let r = f(&mut s);
        if s.take_dirty() {
            request_repaint();
        }
        r
    }

    fn run(&self, f: impl FnOnce(&mut Viewport) -> Option<Event>) -> Option<M> {
        let ev = {
            let mut s = self.state.borrow_mut();
            let ev = f(&mut s);
            if s.take_dirty() {
                request_repaint();
            }
            ev
        };
        (self.on_event.as_ref()?)(&ev?)
    }
}

impl<M: 'static> Plugin<M> for ImageView<M> {
    fn attach(self, el: Element<M>) -> Element<M> {
        let (e_down, e_drag, e_up, e_move, e_cancel, e_key, e_aux, wheel) = (
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
        );
        let st = self.state.clone();
        el.focusable()
            .own_keys()
            .paint_with(move |rect, out| {
                let mut s = st.borrow_mut();
                s.size = (rect.w, rect.h);
                s.settle();
                paint(&s, rect, out);
                s.take_dirty();
                false
            })
            .on_pointer_down(move |p| {
                e_down.mods.set(p.mods);
                e_down.run(|s| s.pointer_down((p.local.x, p.local.y), p.size, p.mods))
            })
            .on_pointer_drag(move |p| {
                e_drag.mods.set(p.mods);
                e_drag.run(|s| s.pointer_drag((p.local.x, p.local.y), p.mods))
            })
            .on_pointer_up(move |_| e_up.run(|s| s.pointer_up()))
            .on_pointer_cancel(move || e_cancel.run(|s| s.cancel()))
            .on_mouse_move(move |p| {
                e_move.mods.set(p.mods);
                e_move.run(|s| {
                    s.pointer_move((p.local.x, p.local.y));
                    None
                })
            })
            .on_wheel_capture(move |dx, dy| {
                let mods = wheel.mods.get();
                // the zoom label is a message: send it, but always take the wheel
                wheel.run(|s| s.wheel(dx, dy, mods));
                true
            })
            .on_key_down(move |k| e_key.run(|s| s.key_down(k)))
            .on_aux_pointer(move |e| {
                let p = (e.pointer.local.x, e.pointer.local.y);
                e_aux.mods.set(e.pointer.mods);
                if e.button != MouseButton::Middle {
                    return None;
                }
                e_aux.run(|s| {
                    match e.phase {
                        AuxPhase::Down => {
                            s.size = e.pointer.size;
                            s.mouse = p;
                            s.drag = Drag::Pan {
                                from: p,
                                origin: s.view.origin,
                                moved: true,
                            };
                        }
                        AuxPhase::Drag => {
                            return s.pointer_drag(p, Modifiers::default());
                        }
                        AuxPhase::Up => {
                            s.drag = Drag::None;
                        }
                    }
                    None
                })
            })
    }
}

fn line(out: &mut Vec<DrawCmd>, a: P, b: P, w: f32, color: Color) {
    out.push(DrawCmd::Line {
        from: Point { x: a.0, y: a.1 },
        to: Point { x: b.0, y: b.1 },
        width: w,
        color,
    });
}

fn quad(out: &mut Vec<DrawCmd>, r: Rect, color: Color) {
    out.push(DrawCmd::Rect {
        rect: r,
        color,
        radius: Corners::ZERO,
        border_width: 0.0,
        border_color: Color::TRANSPARENT,
    });
}

fn paint(s: &Viewport, rect: Rect, out: &mut Vec<DrawCmd>) {
    use gui_widgets::theme as t;
    let accent = t::accent();
    out.push(DrawCmd::PushClip(rect));
    quad(out, rect, t::surface_lo());

    // the canvas on screen, window space
    let (ox, oy) = (rect.x + s.view.origin.0, rect.y + s.view.origin.1);
    let (cw, ch) = (s.canvas.0 * s.view.zoom, s.canvas.1 * s.view.zoom);
    let canvas = Rect {
        x: ox,
        y: oy,
        w: cw,
        h: ch,
    };
    let seen = canvas.intersect(&rect);
    if seen.w > 0.0 && seen.h > 0.0 {
        checkerboard(out, canvas, seen);
        if let Some(img) = &s.image {
            out.push(DrawCmd::Image {
                rect: canvas,
                image: img.clone(),
                tint: Color::WHITE,
                radius: Corners::ZERO,
            });
        }
        if s.view.zoom >= 8.0 {
            let z = s.view.zoom;
            let px0 = ((seen.x - ox) / z).floor().max(0.0) as i32;
            let px1 = ((seen.x + seen.w - ox) / z).ceil().min(s.canvas.0) as i32;
            let py0 = ((seen.y - oy) / z).floor().max(0.0) as i32;
            let py1 = ((seen.y + seen.h - oy) / z).ceil().min(s.canvas.1) as i32;
            let grid_col = Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.14,
            };
            for x in px0..=px1 {
                let sx = ox + x as f32 * z;
                line(out, (sx, seen.y), (sx, seen.y + seen.h), 1.0, grid_col);
            }
            for y in py0..=py1 {
                let sy = oy + y as f32 * z;
                line(out, (seen.x, sy), (seen.x + seen.w, sy), 1.0, grid_col);
            }
        }
    }
    out.push(DrawCmd::Rect {
        rect: canvas.inflate(0.5),
        color: Color::TRANSPARENT,
        radius: Corners::ZERO,
        border_width: 1.0,
        border_color: t::border_hi(),
    });

    // selection: an outline around every selected layer, and the transform
    // gizmo over the transformable selection (a single layer: its own box)
    let sel: Vec<&LayerBox> = s
        .layers
        .iter()
        .filter(|l| l.visible && s.is_selected(l.id))
        .collect();
    if !sel.is_empty() {
        let at = |p: P| {
            let q = s.view.to_screen(p);
            (rect.x + q.0, rect.y + q.1)
        };
        for l in &sel {
            let col = if l.locked { t::muted() } else { accent };
            let c = l.xf.corners();
            for i in 0..4 {
                line(out, at(c[i]), at(c[(i + 1) % 4]), 1.0, col);
            }
        }
        if let Some(frame) = s.gizmo_frame() {
            let ctr = |h: Handle| {
                let q = handle_pos(&frame, &s.view, h);
                (rect.x + q.0, rect.y + q.1)
            };
            let top = ctr(Handle::Scale(0, -1));
            let rot = ctr(Handle::Rotate);
            line(out, top, rot, 1.0, accent);
            let hot = |h: Handle| s.hover == Some(h);
            out.push(DrawCmd::Rect {
                rect: Rect {
                    x: rot.0 - 5.0,
                    y: rot.1 - 5.0,
                    w: 10.0,
                    h: 10.0,
                },
                color: if hot(Handle::Rotate) {
                    accent
                } else {
                    Color::WHITE
                },
                radius: Corners::all(5.0),
                border_width: 1.5,
                border_color: accent,
            });
            for &(sx, sy) in &SCALE_HANDLES {
                let h = Handle::Scale(sx, sy);
                let q = ctr(h);
                out.push(DrawCmd::Rect {
                    rect: Rect {
                        x: q.0 - 4.0,
                        y: q.1 - 4.0,
                        w: 8.0,
                        h: 8.0,
                    },
                    color: if hot(h) { accent } else { Color::WHITE },
                    radius: Corners::ZERO,
                    border_width: 1.5,
                    border_color: accent,
                });
            }
        }
    }
    // the node gizmo overlay (gradient stops, iris focus, ...), on top of the
    // layers and the transform gizmo; the host paints it through the callback
    if let Some(g) = &s.gizmo {
        let at = |p: P| {
            let q = s.view.to_screen(p);
            (rect.x + q.0, rect.y + q.1)
        };
        g.paint(&at, s.gizmo_hot, out);
    }
    out.push(DrawCmd::PopClip);
}

/// Light and dark squares of 10 screen px over the visible part of the canvas.
fn checkerboard(out: &mut Vec<DrawCmd>, _canvas: Rect, seen: Rect) {
    out.push(DrawCmd::Checker {
        rect: seen,
        cell: 10.0,
        a: Color::hex(0xcfcfcf),
        b: Color::hex(0x9a9a9a),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vp() -> Viewport {
        let mut v = Viewport::new((1000.0, 500.0));
        v.size = (1000.0, 500.0);
        v.view = View {
            origin: (0.0, 0.0),
            zoom: 1.0,
        };
        v.fit_pending = false;
        v.set_layers(vec![
            LayerBox::new(1, Xform::from_rect(0.0, 0.0, 400.0, 400.0)),
            LayerBox::new(2, Xform::from_rect(100.0, 100.0, 200.0, 200.0)),
        ]);
        v
    }

    fn none() -> Modifiers {
        Modifiers::default()
    }

    fn shift() -> Modifiers {
        Modifiers {
            shift: true,
            ctrl: false,
            alt: false,
        }
    }

    #[test]
    fn clicking_picks_the_top_layer_and_selects_it() {
        let mut v = vp();
        let e = v.pointer_down((150.0, 150.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::Select(vec![2])));
        assert_eq!(v.selected(), Some(2));
        assert!(matches!(v.drag, Drag::Transform { .. }));
        v.pointer_up();
        // below layer 2, only layer 1
        let e = v.pointer_down((20.0, 20.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::Select(vec![1])));
    }

    #[test]
    fn a_drag_is_live_then_one_commit() {
        let mut v = vp();
        v.select(Some(2));
        v.pointer_down((200.0, 200.0), (1000.0, 500.0), none());
        let e = v.pointer_drag((260.0, 230.0), none());
        assert!(matches!(e, Some(Event::Transforming { changes, .. }) if changes.len() == 1 && changes[0].0 == 2));
        let x = v.xform(2).unwrap();
        assert_eq!((x.cx, x.cy), (260.0, 230.0));
        match v.pointer_up() {
            Some(Event::Committed { changes }) => {
                assert_eq!(changes.len(), 1);
                let (id, before, after) = changes[0];
                assert_eq!(id, 2);
                assert_eq!(before.cx, 200.0);
                assert_eq!(after.cx, 260.0);
            }
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn a_click_without_moving_commits_nothing() {
        let mut v = vp();
        v.select(Some(2));
        v.pointer_down((200.0, 200.0), (1000.0, 500.0), none());
        assert_eq!(v.pointer_up(), None);
    }

    #[test]
    fn escape_puts_the_layer_back() {
        let mut v = vp();
        v.select(Some(2));
        v.pointer_down((200.0, 200.0), (1000.0, 500.0), none());
        v.pointer_drag((300.0, 300.0), none());
        let e = v.cancel();
        assert!(matches!(e, Some(Event::Transforming { changes, .. }) if changes.len() == 1 && changes[0].0 == 2));
        assert_eq!(v.xform(2).unwrap().cx, 200.0);
        assert_eq!(v.pointer_up(), None);
    }

    #[test]
    fn empty_space_pans_and_a_plain_click_deselects() {
        let mut v = vp();
        v.select(Some(2));
        v.pointer_down((900.0, 400.0), (1000.0, 500.0), none());
        v.pointer_drag((910.0, 410.0), none());
        assert_eq!(v.view.origin, (10.0, 10.0));
        assert_eq!(v.pointer_up(), None);
        assert_eq!(v.selected(), Some(2));
        v.pointer_down((900.0, 400.0), (1000.0, 500.0), none());
        assert_eq!(v.pointer_up(), Some(Event::Select(Vec::new())));
        assert_eq!(v.selected(), None);
        assert!(v.selection().is_empty());
    }

    #[test]
    fn a_locked_layer_is_selected_but_not_moved() {
        let mut v = vp();
        let mut l = v.layers()[1];
        l.locked = true;
        v.set_layers(vec![v.layers()[0], l]);
        let e = v.pointer_down((150.0, 150.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::Select(vec![2])));
        assert!(matches!(v.drag, Drag::None));
    }

    #[test]
    fn a_hidden_layer_cannot_be_picked() {
        let mut v = vp();
        let mut l = v.layers()[1];
        l.visible = false;
        v.set_layers(vec![v.layers()[0], l]);
        let e = v.pointer_down((150.0, 150.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::Select(vec![1])));
    }

    #[test]
    fn dragging_a_handle_scales() {
        let mut v = vp();
        v.select(Some(2));
        v.keep_ratio = false;
        // the bottom-right corner of layer 2 is at (300, 300)
        v.pointer_down((300.0, 300.0), (1000.0, 500.0), none());
        assert!(matches!(
            v.drag,
            Drag::Transform {
                g: Gesture {
                    handle: Handle::Scale(1, 1),
                    ..
                },
                ..
            }
        ));
        v.pointer_drag((400.0, 350.0), none());
        let x = v.xform(2).unwrap();
        assert_eq!((x.w, x.h), (300.0, 250.0));
    }

    #[test]
    fn arrows_nudge_and_commit() {
        let mut v = vp();
        v.select(Some(2));
        let k = |key, shift| KeyEvent {
            key,
            mods: Modifiers {
                shift,
                ctrl: false,
                alt: false,
            },
            repeat: false,
        };
        let e = v.key_down(&k(Key::Right, false));
        assert!(matches!(e, Some(Event::Committed { changes, .. }) if changes.len() == 1 && changes[0].0 == 2));
        assert_eq!(v.xform(2).unwrap().cx, 201.0);
        v.key_down(&k(Key::Down, true));
        assert_eq!(v.xform(2).unwrap().cy, 210.0);
    }

    #[test]
    fn shift_click_toggles_layers_into_a_multi_selection() {
        let mut v = vp();
        v.pointer_down((20.0, 20.0), (1000.0, 500.0), none());
        assert_eq!(v.selection(), vec![1]);
        // shift-click layer 2 adds it
        let e = v.pointer_down((150.0, 150.0), (1000.0, 500.0), shift());
        assert_eq!(e, Some(Event::Select(vec![1, 2])));
        assert_eq!(v.selection(), vec![1, 2]);
        // shift-click layer 2 again removes it
        let e = v.pointer_down((150.0, 150.0), (1000.0, 500.0), shift());
        assert_eq!(e, Some(Event::Select(vec![1])));
        // shift-click the anchor promotes the extra and keeps it selected
        v.set_selection(Some(1), &[2]);
        let e = v.pointer_down((20.0, 20.0), (1000.0, 500.0), shift());
        assert_eq!(e, Some(Event::Select(vec![2])));
        assert_eq!(v.selected(), Some(2));
        // a plain click on a selected layer keeps the (multi) selection
        v.set_selection(Some(1), &[2]);
        let e = v.pointer_down((150.0, 150.0), (1000.0, 500.0), none());
        assert_eq!(e, None);
        assert_eq!(v.selection(), vec![1, 2]);
        // a plain click on an unselected layer selects it alone
        v.set_selection(Some(2), &[]);
        let e = v.pointer_down((20.0, 20.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::Select(vec![1])));
        assert_eq!(v.selection(), vec![1]);
    }

    #[test]
    fn set_layers_drops_gone_ids_from_the_whole_selection() {
        let mut v = vp();
        v.set_selection(Some(2), &[1]);
        // layer 2 disappears: the anchor is dropped, the surviving extra stays
        v.set_layers(vec![LayerBox::new(1, Xform::from_rect(0.0, 0.0, 5.0, 5.0))]);
        assert_eq!(v.selected(), None);
        assert_eq!(v.selection(), vec![1]);
        // and a selection of gone ids empties out
        v.set_selection(Some(9), &[8]);
        assert!(v.selection().is_empty());
    }

    /// Two 100x100 layers: 1 at (0,0)-(100,100) (center 50,50), 2 at
    /// (200,200)-(300,300) (center 250,250). Union: (0,0)-(300,300).
    fn vp2() -> Viewport {
        let mut v = Viewport::new((1000.0, 500.0));
        v.size = (1000.0, 500.0);
        v.view = View {
            origin: (0.0, 0.0),
            zoom: 1.0,
        };
        v.fit_pending = false;
        v.set_layers(vec![
            LayerBox::new(1, Xform::from_rect(0.0, 0.0, 100.0, 100.0)),
            LayerBox::new(2, Xform::from_rect(200.0, 200.0, 100.0, 100.0)),
        ]);
        v
    }

    #[test]
    fn dragging_a_group_moves_every_selected_layer() {
        let mut v = vp2();
        v.set_selection(Some(2), &[1]);
        // press layer 2 (already selected): the drag carries the whole group
        v.pointer_down((250.0, 250.0), (1000.0, 500.0), none());
        assert!(matches!(v.drag, Drag::Transform { ref frame, .. } if frame.is_some()));
        let e = v.pointer_drag((280.0, 260.0), none());
        let changes = match e {
            Some(Event::Transforming { changes }) => changes,
            e => panic!("{e:?}"),
        };
        assert_eq!(changes.len(), 2);
        // both moved by the same delta (+30, +10)
        let x1 = v.xform(1).unwrap();
        let x2 = v.xform(2).unwrap();
        assert_eq!((x1.cx, x1.cy), (80.0, 60.0));
        assert_eq!((x2.cx, x2.cy), (280.0, 260.0));
        match v.pointer_up() {
            Some(Event::Committed { changes }) => assert_eq!(changes.len(), 2),
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn dragging_a_group_handle_scales_every_selected_layer() {
        let mut v = vp2();
        v.set_selection(Some(2), &[1]);
        v.keep_ratio = false;
        // the union (0,0)-(300,300) has its bottom-right corner at (300, 300)
        v.pointer_down((300.0, 300.0), (1000.0, 500.0), none());
        assert!(matches!(
            v.drag,
            Drag::Transform {
                g: Gesture {
                    handle: Handle::Scale(1, 1),
                    ..
                },
                ref frame,
                ..
            } if frame.is_some()
        ));
        v.pointer_drag((450.0, 450.0), none());
        // the group grew 300 -> 450 (1.5x) about the fixed top-left (0, 0)
        let x1 = v.xform(1).unwrap();
        let x2 = v.xform(2).unwrap();
        assert_eq!((x1.w, x1.h), (150.0, 150.0));
        assert_eq!((x1.cx, x1.cy), (75.0, 75.0));
        assert_eq!((x2.w, x2.h), (150.0, 150.0));
        assert_eq!((x2.cx, x2.cy), (375.0, 375.0));
    }

    #[test]
    fn arrows_nudge_the_whole_selection() {
        let mut v = vp();
        v.set_selection(Some(2), &[1]);
        let k = KeyEvent {
            key: Key::Right,
            mods: Modifiers::default(),
            repeat: false,
        };
        let e = v.key_down(&k);
        let changes = match e {
            Some(Event::Committed { changes }) => changes,
            e => panic!("{e:?}"),
        };
        assert_eq!(changes.len(), 2);
        assert_eq!(v.xform(1).unwrap().cx, 201.0);
        assert_eq!(v.xform(2).unwrap().cx, 201.0);
    }

    #[test]
    fn escape_restores_the_whole_group() {
        let mut v = vp();
        v.set_selection(Some(2), &[1]);
        v.pointer_down((200.0, 200.0), (1000.0, 500.0), none());
        v.pointer_drag((300.0, 300.0), none());
        let e = v.cancel();
        let changes = match e {
            Some(Event::Transforming { changes }) => changes,
            e => panic!("{e:?}"),
        };
        assert_eq!(changes.len(), 2);
        assert_eq!(v.xform(1).unwrap().cx, 200.0);
        assert_eq!(v.xform(2).unwrap().cx, 200.0);
    }

    #[test]
    fn ctrl_z_and_ctrl_y_surface_as_undo_redo() {
        let mut v = vp();
        let ke = |key, ctrl, shift| KeyEvent {
            key,
            mods: Modifiers {
                shift,
                ctrl,
                alt: false,
            },
            repeat: false,
        };
        assert_eq!(
            v.key_down(&ke(Key::Char('z'), true, false)),
            Some(Event::Undo)
        );
        assert_eq!(
            v.key_down(&ke(Key::Char('Z'), true, true)),
            Some(Event::Redo)
        );
        assert_eq!(
            v.key_down(&ke(Key::Char('y'), true, false)),
            Some(Event::Redo)
        );
        // without Ctrl these are not shortcuts
        assert_eq!(v.key_down(&ke(Key::Char('z'), false, false)), None);
    }

    #[test]
    fn the_wheel_zooms_about_the_pointer_and_reports_it() {
        let mut v = vp();
        v.mouse = (500.0, 250.0);
        let before = v.to_image((500.0, 250.0));
        let e = v.wheel(0.0, 3.0, none());
        assert!(matches!(e, Some(Event::Zoomed(z)) if z > 1.0));
        let after = v.to_image((500.0, 250.0));
        assert!((before.0 - after.0).abs() < 1e-2);
        // no change, no event
        assert_eq!(v.wheel(0.0, 0.0, none()), None);
    }

    #[test]
    fn fit_waits_for_a_size_then_centers() {
        let mut v = Viewport::new((1000.0, 500.0));
        v.settle();
        assert!(v.fit_pending, "size unknown yet");
        v.size = (548.0, 548.0);
        v.settle();
        assert!(!v.fit_pending);
        assert!((v.zoom() - 0.5).abs() < 1e-3);
        v.actual_size();
        assert_eq!(v.zoom(), 1.0);
    }

    #[test]
    fn replacing_the_layers_drops_a_selection_that_is_gone() {
        let mut v = vp();
        v.select(Some(2));
        v.set_layers(vec![LayerBox::new(1, Xform::from_rect(0.0, 0.0, 5.0, 5.0))]);
        assert_eq!(v.selected(), None);
    }

    /// A stand-in node gizmo: a set of handles, no painting.
    struct DotGizmo(Vec<(usize, P)>);
    impl Gizmo for DotGizmo {
        fn handles(&self) -> Vec<(usize, P)> {
            self.0.clone()
        }
        fn paint(&self, _at: &dyn Fn(P) -> (f32, f32), _hot: Option<usize>, _out: &mut Vec<DrawCmd>) {
        }
        fn reach(&self) -> f32 {
            10.0
        }
    }

    #[test]
    fn a_node_gizmo_handle_is_grabbed_dragged_and_released() {
        let mut v = vp();
        // a handle at (150, 150), which also sits over layer 2
        v.set_gizmo(Some(Rc::new(DotGizmo(vec![(7, (150.0, 150.0))]))));
        let e = v.pointer_down((150.0, 150.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::GizmoGrabbed { handle: 7 }));
        assert!(matches!(v.drag, Drag::Gizmo { handle: 7 }));
        // the layer under the handle is NOT selected by this press
        assert!(v.selection().is_empty());
        let e = v.pointer_drag((180.0, 160.0), none());
        assert_eq!(e, Some(Event::GizmoDragged {
            handle: 7,
            at: (180.0, 160.0)
        }));
        // re-pushing the (updated) gizmo keeps the drag alive
        v.set_gizmo(Some(Rc::new(DotGizmo(vec![(7, (180.0, 160.0))]))));
        assert!(matches!(v.drag, Drag::Gizmo { handle: 7 }));
        assert_eq!(v.pointer_up(), Some(Event::GizmoReleased { handle: 7 }));
    }

    #[test]
    fn a_press_away_from_a_gizmo_handle_falls_through_to_the_layer() {
        let mut v = vp();
        v.set_gizmo(Some(Rc::new(DotGizmo(vec![(7, (150.0, 150.0))]))));
        // (20, 20) is over layer 1 only, far from the handle
        let e = v.pointer_down((20.0, 20.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::Select(vec![1])));
    }

    #[test]
    fn escape_ends_a_gizmo_drag() {
        let mut v = vp();
        v.set_gizmo(Some(Rc::new(DotGizmo(vec![(7, (150.0, 150.0))]))));
        v.pointer_down((150.0, 150.0), (1000.0, 500.0), none());
        assert_eq!(v.cancel(), Some(Event::GizmoReleased { handle: 7 }));
        assert!(matches!(v.drag, Drag::None));
    }
}
