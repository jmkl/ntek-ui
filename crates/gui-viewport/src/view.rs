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
    snap_move,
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The user clicked a layer (`Some`) or empty space (`None`). The viewport has already
    /// changed its own selection; mirror it in the layer list.
    Select(Option<u64>),
    /// A layer is being dragged right now. Recomposite for a live preview, but do not make an
    /// undo step: wait for [`Event::Committed`]. Also sent when Esc puts a layer back.
    Transforming {
        /// which layer
        id: u64,
        /// where it is now
        xf: Xform,
    },
    /// A transform finished (pointer released, or an arrow-key nudge). One undo step.
    Committed {
        /// which layer
        id: u64,
        /// where it was before the gesture
        before: Xform,
        /// where it is now
        after: Xform,
    },
    /// The zoom changed (wheel, fit, 1:1, ...): refresh the "100 %" label.
    Zoomed(f32),
}

enum Drag {
    None,
    Pan { from: P, origin: P, moved: bool },
    Transform { g: Gesture, id: u64 },
}

/// The viewport's state. Reach it with [`ImageView::with`].
pub struct Viewport {
    canvas: (f32, f32),
    image: Option<Image>,
    layers: Vec<LayerBox>,
    selected: Option<u64>,
    view: View,
    size: (f32, f32),
    fit_pending: bool,
    drag: Drag,
    mouse: P,
    hover: Option<Handle>,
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
            view: View {
                origin: (0.0, 0.0),
                zoom: 1.0,
            },
            size: (0.0, 0.0),
            fit_pending: true,
            drag: Drag::None,
            mouse: (0.0, 0.0),
            hover: None,
            dirty: false,
            reported_zoom: 0.0,
            keep_ratio: true,
            snap: true,
            fit_max: 1.0,
        }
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
        if self
            .selected
            .is_some_and(|s| !self.layers.iter().any(|l| l.id == s))
        {
            self.selected = None;
        }
        self.dirty = true;
    }

    /// The layers.
    pub fn layers(&self) -> &[LayerBox] {
        &self.layers
    }

    /// Select a layer (or none), as the layer list does.
    pub fn select(&mut self, id: Option<u64>) {
        if self.selected != id {
            self.selected = id;
            self.dirty = true;
        }
    }

    /// The selected layer.
    pub fn selected(&self) -> Option<u64> {
        self.selected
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

    fn selected_box(&self) -> Option<&LayerBox> {
        let id = self.selected?;
        self.layers.iter().find(|l| l.id == id)
    }

    fn pick(&self, img: P) -> Option<&LayerBox> {
        self.layers
            .iter()
            .rev()
            .find(|l| l.visible && l.xf.contains(img))
    }

    fn pointer_down(&mut self, p: P, size: (f32, f32), mods: Modifiers) -> Option<Event> {
        self.size = size;
        self.settle();
        self.mouse = p;
        let img = self.view.to_image(p);
        if let Some(l) = self
            .selected_box()
            .filter(|l| !l.locked && l.visible)
            .copied()
        {
            if let Some(h) = hit(&l.xf, &self.view, p) {
                self.drag = Drag::Transform {
                    g: Gesture::new(h, l.xf, img),
                    id: l.id,
                };
                return None;
            }
        }
        if let Some(l) = self.pick(img).copied() {
            let changed = self.selected != Some(l.id);
            self.selected = Some(l.id);
            self.dirty = true;
            if !l.locked {
                self.drag = Drag::Transform {
                    g: Gesture::new(Handle::Move, l.xf, img),
                    id: l.id,
                };
            }
            let _ = mods;
            return changed.then_some(Event::Select(Some(l.id)));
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
        match &mut self.drag {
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
            Drag::Transform { g, id } => {
                let (g, id) = (*g, *id);
                let m = Mods {
                    shift: mods.shift,
                    alt: mods.alt,
                };
                let mut xf = g.apply(img, m, self.keep_ratio);
                if self.snap && g.handle == Handle::Move && !mods.ctrl {
                    xf = snap_move(xf, self.canvas.0, self.canvas.1, SNAP_PX / self.view.zoom);
                }
                self.set_xform(id, xf);
                Some(Event::Transforming { id, xf })
            }
        }
    }

    fn pointer_up(&mut self) -> Option<Event> {
        self.dirty = true;
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Transform { g, id } => {
                let after = self.xform(id)?;
                (after != g.start).then_some(Event::Committed {
                    id,
                    before: g.start,
                    after,
                })
            }
            Drag::Pan { moved: false, .. } if self.selected.is_some() => {
                // a click on empty canvas deselects
                self.selected = None;
                Some(Event::Select(None))
            }
            _ => None,
        }
    }

    fn cancel(&mut self) -> Option<Event> {
        self.dirty = true;
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Transform { g, id } => {
                self.set_xform(id, g.start);
                Some(Event::Transforming { id, xf: g.start })
            }
            Drag::Pan { origin, .. } => {
                self.view.origin = origin;
                None
            }
            Drag::None => None,
        }
    }

    fn pointer_move(&mut self, p: P) {
        self.mouse = p;
        let h = self
            .selected_box()
            .filter(|l| !l.locked && l.visible)
            .and_then(|l| hit(&l.xf, &self.view, p));
        if h != self.hover {
            self.hover = h;
            self.dirty = true;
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
        let step = if k.mods.shift { 10.0 } else { 1.0 };
        let nudge = match k.key {
            Key::Left => Some((-step, 0.0)),
            Key::Right => Some((step, 0.0)),
            Key::Up => Some((0.0, -step)),
            Key::Down => Some((0.0, step)),
            _ => None,
        };
        if let Some((dx, dy)) = nudge {
            let l = self.selected_box().filter(|l| !l.locked).copied()?;
            let after = Xform {
                cx: l.xf.cx + dx,
                cy: l.xf.cy + dy,
                ..l.xf
            };
            self.set_xform(l.id, after);
            return Some(Event::Committed {
                id: l.id,
                before: l.xf,
                after,
            });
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
/// selected layer. It owns its [`Viewport`] state; clone the handle to keep one in the app and
/// put another on an element:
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

    if let Some(l) = s.selected_box().filter(|l| l.visible) {
        let at = |p: P| {
            let q = s.view.to_screen(p);
            (rect.x + q.0, rect.y + q.1)
        };
        let c = l.xf.corners();
        let col = if l.locked { t::muted() } else { accent };
        for i in 0..4 {
            line(out, at(c[i]), at(c[(i + 1) % 4]), 1.0, col);
        }
        if !l.locked {
            let ctr = |h: Handle| {
                let q = handle_pos(&l.xf, &s.view, h);
                (rect.x + q.0, rect.y + q.1)
            };
            let top = ctr(Handle::Scale(0, -1));
            let rot = ctr(Handle::Rotate);
            line(out, top, rot, 1.0, col);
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

    #[test]
    fn clicking_picks_the_top_layer_and_selects_it() {
        let mut v = vp();
        let e = v.pointer_down((150.0, 150.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::Select(Some(2))));
        assert_eq!(v.selected(), Some(2));
        assert!(matches!(v.drag, Drag::Transform { .. }));
        v.pointer_up();
        // below layer 2, only layer 1
        let e = v.pointer_down((20.0, 20.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::Select(Some(1))));
    }

    #[test]
    fn a_drag_is_live_then_one_commit() {
        let mut v = vp();
        v.select(Some(2));
        v.pointer_down((200.0, 200.0), (1000.0, 500.0), none());
        let e = v.pointer_drag((260.0, 230.0), none());
        assert!(matches!(e, Some(Event::Transforming { id: 2, .. })));
        let x = v.xform(2).unwrap();
        assert_eq!((x.cx, x.cy), (260.0, 230.0));
        match v.pointer_up() {
            Some(Event::Committed {
                id: 2,
                before,
                after,
            }) => {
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
        assert!(matches!(e, Some(Event::Transforming { id: 2, .. })));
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
        assert_eq!(v.pointer_up(), Some(Event::Select(None)));
        assert_eq!(v.selected(), None);
    }

    #[test]
    fn a_locked_layer_is_selected_but_not_moved() {
        let mut v = vp();
        let mut l = v.layers()[1];
        l.locked = true;
        v.set_layers(vec![v.layers()[0], l]);
        let e = v.pointer_down((150.0, 150.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::Select(Some(2))));
        assert!(matches!(v.drag, Drag::None));
    }

    #[test]
    fn a_hidden_layer_cannot_be_picked() {
        let mut v = vp();
        let mut l = v.layers()[1];
        l.visible = false;
        v.set_layers(vec![v.layers()[0], l]);
        let e = v.pointer_down((150.0, 150.0), (1000.0, 500.0), none());
        assert_eq!(e, Some(Event::Select(Some(1))));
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
        assert!(matches!(e, Some(Event::Committed { id: 2, .. })));
        assert_eq!(v.xform(2).unwrap().cx, 201.0);
        v.key_down(&k(Key::Down, true));
        assert_eq!(v.xform(2).unwrap().cy, 210.0);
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
}
