//! The geometry of the viewport: where an image sits on screen, and the transform gizmo.
//!
//! Everything here is plain data and arithmetic, so it is tested without a window.

use std::f32::consts::{PI, TAU};

/// A point or vector, `(x, y)`.
pub type P = (f32, f32);

/// A layer's placement on the canvas, in image pixels: its center, its size and its rotation.
///
/// The center-based form makes rotating, and scaling about the center, plain arithmetic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xform {
    /// Center, image px.
    pub cx: f32,
    /// Center, image px.
    pub cy: f32,
    /// Width before rotation, image px.
    pub w: f32,
    /// Height before rotation, image px.
    pub h: f32,
    /// Clockwise rotation about the center, radians.
    pub rot: f32,
}

impl Xform {
    /// An unrotated box with its top-left corner at `(x, y)`.
    pub fn from_rect(x: f32, y: f32, w: f32, h: f32) -> Xform {
        Xform {
            cx: x + w / 2.0,
            cy: y + h / 2.0,
            w,
            h,
            rot: 0.0,
        }
    }

    /// The point at `(lx, ly)` in the layer's own frame (origin at its center, before rotation),
    /// in image px.
    pub fn point(&self, l: P) -> P {
        let (s, c) = self.rot.sin_cos();
        (self.cx + l.0 * c - l.1 * s, self.cy + l.0 * s + l.1 * c)
    }

    /// The inverse of [`Xform::point`]: an image-space point in the layer's own frame.
    pub fn local(&self, p: P) -> P {
        let (s, c) = self.rot.sin_cos();
        let (dx, dy) = (p.0 - self.cx, p.1 - self.cy);
        (dx * c + dy * s, -dx * s + dy * c)
    }

    /// The four corners, clockwise from the top-left, image px.
    pub fn corners(&self) -> [P; 4] {
        let (hw, hh) = (self.w / 2.0, self.h / 2.0);
        [
            self.point((-hw, -hh)),
            self.point((hw, -hh)),
            self.point((hw, hh)),
            self.point((-hw, hh)),
        ]
    }

    /// Whether an image-space point is inside the box.
    pub fn contains(&self, p: P) -> bool {
        let l = self.local(p);
        l.0.abs() <= self.w / 2.0 && l.1.abs() <= self.h / 2.0
    }

    /// The axis-aligned box around the rotated layer: `(left, top, right, bottom)`.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let c = self.corners();
        let mut b = (c[0].0, c[0].1, c[0].0, c[0].1);
        for p in &c[1..] {
            b = (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1));
        }
        b
    }
}

/// What the pointer grabbed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// The body: moves the layer.
    Move,
    /// A scale handle. `(sx, sy)` is its place on the box: `-1` left/top, `1` right/bottom,
    /// `0` the middle of that axis. `(0, 0)` does not occur.
    Scale(i8, i8),
    /// The round handle above the top edge: rotates.
    Rotate,
}

/// The eight scale handles, corners first.
pub const SCALE_HANDLES: [(i8, i8); 8] = [
    (-1, -1),
    (1, -1),
    (1, 1),
    (-1, 1),
    (0, -1),
    (1, 0),
    (0, 1),
    (-1, 0),
];

/// Where the canvas is on screen: image px `p` is at `origin + p * zoom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Screen position of image `(0, 0)`, logical px inside the viewport element.
    pub origin: P,
    /// Screen px per image px.
    pub zoom: f32,
}

/// The zoom range.
pub const ZOOM_MIN: f32 = 0.02;
/// The zoom range.
pub const ZOOM_MAX: f32 = 64.0;

impl View {
    /// Image px to screen px.
    pub fn to_screen(&self, p: P) -> P {
        (
            self.origin.0 + p.0 * self.zoom,
            self.origin.1 + p.1 * self.zoom,
        )
    }

    /// Screen px to image px.
    pub fn to_image(&self, p: P) -> P {
        (
            (p.0 - self.origin.0) / self.zoom,
            (p.1 - self.origin.1) / self.zoom,
        )
    }

    /// Zoom by `factor` keeping the image point under screen point `at` where it is.
    pub fn zoom_at(&mut self, at: P, factor: f32) {
        let z = (self.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        let img = self.to_image(at);
        self.zoom = z;
        self.origin = (at.0 - img.0 * z, at.1 - img.1 * z);
    }

    /// The view that fits an `iw × ih` canvas into `vw × vh` with `margin` px around it, centered.
    /// Never enlarges beyond `max_zoom`.
    pub fn fit(iw: f32, ih: f32, vw: f32, vh: f32, margin: f32, max_zoom: f32) -> View {
        let z = (((vw - 2.0 * margin) / iw.max(1.0)).min((vh - 2.0 * margin) / ih.max(1.0)))
            .clamp(ZOOM_MIN, max_zoom);
        View::centered(iw, ih, vw, vh, z)
    }

    /// The view at zoom `z` with the canvas centered.
    pub fn centered(iw: f32, ih: f32, vw: f32, vh: f32, z: f32) -> View {
        View {
            origin: ((vw - iw * z) / 2.0, (vh - ih * z) / 2.0),
            zoom: z,
        }
    }
}

/// Screen distance at which a handle is grabbed, px.
pub const GRAB: f32 = 7.0;
/// How far the rotate handle floats above the top edge, screen px.
pub const ROTATE_OFFSET: f32 = 26.0;

/// Where a handle is on screen.
pub fn handle_pos(xf: &Xform, view: &View, h: Handle) -> P {
    let (hw, hh) = (xf.w / 2.0, xf.h / 2.0);
    match h {
        Handle::Scale(sx, sy) => view.to_screen(xf.point((sx as f32 * hw, sy as f32 * hh))),
        Handle::Rotate => {
            let top = view.to_screen(xf.point((0.0, -hh)));
            // "up" of the layer, on screen
            let (s, c) = xf.rot.sin_cos();
            let up = (s, -c);
            (top.0 + up.0 * ROTATE_OFFSET, top.1 + up.1 * ROTATE_OFFSET)
        }
        Handle::Move => view.to_screen((xf.cx, xf.cy)),
    }
}

/// What is under the screen point `p` for a selected layer: a handle, the body, or nothing.
/// Handles win over the body, the rotate handle over the scale handles.
pub fn hit(xf: &Xform, view: &View, p: P) -> Option<Handle> {
    let near = |h: Handle| {
        let q = handle_pos(xf, view, h);
        (q.0 - p.0).hypot(q.1 - p.1) <= GRAB
    };
    if near(Handle::Rotate) {
        return Some(Handle::Rotate);
    }
    // corners before edges so a small box can still be grabbed by a corner
    if let Some(&(sx, sy)) = SCALE_HANDLES
        .iter()
        .find(|&&(sx, sy)| near(Handle::Scale(sx, sy)))
    {
        return Some(Handle::Scale(sx, sy));
    }
    xf.contains(view.to_image(p)).then_some(Handle::Move)
}

/// Smallest size a scale drag allows, image px.
pub const MIN_SIZE: f32 = 1.0;

/// How a drag is modified.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mods {
    /// Keep the aspect ratio (scale), lock to an axis (move) or snap to 15° steps (rotate).
    pub shift: bool,
    /// Scale about the center instead of the opposite handle.
    pub alt: bool,
}

/// A transform drag in progress.
#[derive(Clone, Copy, Debug)]
pub struct Gesture {
    /// What was grabbed.
    pub handle: Handle,
    /// The layer as it was when the drag began.
    pub start: Xform,
    /// The pointer when the drag began, image px.
    pub from: P,
}

impl Gesture {
    /// Begin dragging `handle` of `start`, with the pointer at `from` (image px).
    pub fn new(handle: Handle, start: Xform, from: P) -> Gesture {
        Gesture {
            handle,
            start,
            from,
        }
    }

    /// The layer for the pointer now at `to` (image px). `keep_ratio` is the layer's own setting;
    /// Shift inverts it for scaling.
    pub fn apply(&self, to: P, mods: Mods, keep_ratio: bool) -> Xform {
        let s = self.start;
        match self.handle {
            Handle::Move => {
                let (mut dx, mut dy) = (to.0 - self.from.0, to.1 - self.from.1);
                if mods.shift {
                    if dx.abs() >= dy.abs() {
                        dy = 0.0;
                    } else {
                        dx = 0.0;
                    }
                }
                Xform {
                    cx: s.cx + dx,
                    cy: s.cy + dy,
                    ..s
                }
            }
            Handle::Rotate => {
                let a0 = (self.from.1 - s.cy).atan2(self.from.0 - s.cx);
                let a1 = (to.1 - s.cy).atan2(to.0 - s.cx);
                let mut rot = s.rot + (a1 - a0);
                if mods.shift {
                    let step = PI / 12.0;
                    rot = (rot / step).round() * step;
                }
                Xform {
                    rot: rot.rem_euclid(TAU),
                    ..s
                }
            }
            Handle::Scale(sx, sy) => {
                let (fx, fy) = (sx as f32, sy as f32);
                // the point that stays put: the opposite handle, or the center with Alt
                let anchor = if mods.alt {
                    (s.cx, s.cy)
                } else {
                    s.point((-fx * s.w / 2.0, -fy * s.h / 2.0))
                };
                let rel = Xform {
                    cx: anchor.0,
                    cy: anchor.1,
                    ..s
                }
                .local(to);
                let k = if mods.alt { 2.0 } else { 1.0 };
                let mut w = if sx == 0 {
                    s.w
                } else {
                    (fx * rel.0 * k).max(MIN_SIZE)
                };
                let mut h = if sy == 0 {
                    s.h
                } else {
                    (fy * rel.1 * k).max(MIN_SIZE)
                };
                if keep_ratio != mods.shift && sx != 0 && sy != 0 {
                    let f = (w / s.w).max(h / s.h);
                    w = (s.w * f).max(MIN_SIZE);
                    h = (s.h * f).max(MIN_SIZE);
                }
                // an edge handle with the ratio kept scales the other axis too
                if keep_ratio != mods.shift && (sx == 0) != (sy == 0) {
                    let f = if sx == 0 { h / s.h } else { w / s.w };
                    w = (s.w * f).max(MIN_SIZE);
                    h = (s.h * f).max(MIN_SIZE);
                }
                // the moving edge ends up `w` (`h`) from the anchor, so the center is half-way;
                // an axis the handle does not touch grows about the center line
                let center = if mods.alt {
                    anchor
                } else {
                    let off = (
                        if sx == 0 { 0.0 } else { fx * w / 2.0 },
                        if sy == 0 { 0.0 } else { fy * h / 2.0 },
                    );
                    Xform {
                        cx: anchor.0,
                        cy: anchor.1,
                        w,
                        h,
                        rot: s.rot,
                    }
                    .point(off)
                };
                Xform {
                    cx: center.0,
                    cy: center.1,
                    w,
                    h,
                    rot: s.rot,
                }
            }
        }
    }
}

/// Snap `v` to the nearest of `targets` within `tol`; returns the shift to apply.
pub fn snap_delta(v: f32, targets: &[f32], tol: f32) -> Option<f32> {
    targets
        .iter()
        .map(|t| t - v)
        .filter(|d| d.abs() <= tol)
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
}

/// Snap an unrotated layer moved by a [`Handle::Move`] drag to the canvas edges and center:
/// its left, center and right edges against `0`, `cw / 2` and `cw` (same for the vertical
/// axis). `tol` is in image px. Returns the corrected layer. Rotated layers are not snapped.
pub fn snap_move(xf: Xform, cw: f32, ch: f32, tol: f32) -> Xform {
    if xf.rot.rem_euclid(TAU).abs() > 1e-4 {
        return xf;
    }
    let sx = snap_delta(xf.cx - xf.w / 2.0, &[0.0, cw / 2.0, cw], tol)
        .into_iter()
        .chain(snap_delta(xf.cx, &[cw / 2.0], tol))
        .chain(snap_delta(xf.cx + xf.w / 2.0, &[0.0, cw / 2.0, cw], tol))
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        .unwrap_or(0.0);
    let sy = snap_delta(xf.cy - xf.h / 2.0, &[0.0, ch / 2.0, ch], tol)
        .into_iter()
        .chain(snap_delta(xf.cy, &[ch / 2.0], tol))
        .chain(snap_delta(xf.cy + xf.h / 2.0, &[0.0, ch / 2.0, ch], tol))
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        .unwrap_or(0.0);
    Xform {
        cx: xf.cx + sx,
        cy: xf.cy + sy,
        ..xf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn local_inverts_point() {
        let x = Xform {
            cx: 50.0,
            cy: 40.0,
            w: 20.0,
            h: 10.0,
            rot: 0.7,
        };
        let p = x.point((3.0, -4.0));
        let l = x.local(p);
        assert!(close(l.0, 3.0) && close(l.1, -4.0));
        assert!(x.contains(p));
        assert!(!x.contains((500.0, 0.0)));
    }

    #[test]
    fn view_round_trips_and_zoom_keeps_the_point() {
        let mut v = View {
            origin: (10.0, 20.0),
            zoom: 0.5,
        };
        let img = v.to_image((100.0, 80.0));
        v.zoom_at((100.0, 80.0), 3.0);
        let back = v.to_image((100.0, 80.0));
        assert!(close(img.0, back.0) && close(img.1, back.1));
        assert!(close(v.zoom, 1.5));
        v.zoom_at((0.0, 0.0), 1e9);
        assert_eq!(v.zoom, ZOOM_MAX);
    }

    #[test]
    fn fit_centers_and_never_exceeds_max() {
        let v = View::fit(1000.0, 500.0, 500.0, 500.0, 0.0, 1.0);
        assert!(close(v.zoom, 0.5));
        assert!(close(v.origin.1, 125.0));
        let small = View::fit(10.0, 10.0, 500.0, 500.0, 0.0, 1.0);
        assert!(close(small.zoom, 1.0));
    }

    #[test]
    fn move_and_axis_lock() {
        let s = Xform::from_rect(0.0, 0.0, 10.0, 10.0);
        let g = Gesture::new(Handle::Move, s, (5.0, 5.0));
        let x = g.apply((15.0, 7.0), Mods::default(), true);
        assert!(close(x.cx, 15.0) && close(x.cy, 7.0));
        let x = g.apply(
            (15.0, 7.0),
            Mods {
                shift: true,
                alt: false,
            },
            true,
        );
        assert!(close(x.cx, 15.0) && close(x.cy, 5.0));
    }

    #[test]
    fn corner_scale_keeps_the_opposite_corner() {
        let s = Xform::from_rect(10.0, 10.0, 20.0, 10.0);
        let g = Gesture::new(Handle::Scale(1, 1), s, (30.0, 20.0));
        let x = g.apply((50.0, 40.0), Mods::default(), false);
        let c = x.corners();
        assert!(close(c[0].0, 10.0) && close(c[0].1, 10.0));
        assert!(close(x.w, 40.0) && close(x.h, 30.0));
    }

    #[test]
    fn corner_scale_keeps_ratio_when_asked() {
        let s = Xform::from_rect(0.0, 0.0, 20.0, 10.0);
        let g = Gesture::new(Handle::Scale(1, 1), s, (20.0, 10.0));
        let x = g.apply((40.0, 12.0), Mods::default(), true);
        assert!(close(x.w / x.h, 2.0));
        // shift inverts the setting
        let y = g.apply(
            (40.0, 12.0),
            Mods {
                shift: true,
                alt: false,
            },
            true,
        );
        assert!(close(y.w, 40.0) && close(y.h, 12.0));
        // and with the setting off, Shift keeps the ratio
        let z = g.apply(
            (40.0, 12.0),
            Mods {
                shift: true,
                alt: false,
            },
            false,
        );
        assert!(close(z.w / z.h, 2.0));
    }

    #[test]
    fn edge_scale_changes_one_axis() {
        let s = Xform::from_rect(0.0, 0.0, 20.0, 10.0);
        let g = Gesture::new(Handle::Scale(1, 0), s, (20.0, 5.0));
        let x = g.apply((30.0, 99.0), Mods::default(), false);
        assert!(close(x.w, 30.0) && close(x.h, 10.0));
        assert!(close(x.cx - x.w / 2.0, 0.0), "left edge stays");
        assert!(close(x.cy, 5.0));
    }

    #[test]
    fn edge_scale_with_ratio_scales_both() {
        let s = Xform::from_rect(0.0, 0.0, 20.0, 10.0);
        let g = Gesture::new(Handle::Scale(1, 0), s, (20.0, 5.0));
        let x = g.apply((40.0, 5.0), Mods::default(), true);
        assert!(close(x.w, 40.0) && close(x.h, 20.0));
        assert!(close(x.cx - x.w / 2.0, 0.0), "left edge stays");
    }

    #[test]
    fn alt_scales_about_the_center() {
        let s = Xform::from_rect(0.0, 0.0, 20.0, 10.0);
        let g = Gesture::new(Handle::Scale(1, 1), s, (20.0, 10.0));
        let x = g.apply(
            (30.0, 15.0),
            Mods {
                shift: false,
                alt: true,
            },
            false,
        );
        assert!(close(x.cx, 10.0) && close(x.cy, 5.0));
        assert!(close(x.w, 40.0) && close(x.h, 20.0));
    }

    #[test]
    fn scaling_a_rotated_layer_works_in_its_own_frame() {
        let s = Xform {
            cx: 0.0,
            cy: 0.0,
            w: 20.0,
            h: 10.0,
            rot: PI / 2.0,
        };
        // the right edge now points down on screen; drag it 10 px further down
        let tip = s.point((10.0, 0.0));
        let g = Gesture::new(Handle::Scale(1, 0), s, tip);
        let x = g.apply((tip.0, tip.1 + 10.0), Mods::default(), false);
        assert!(close(x.w, 30.0) && close(x.h, 10.0));
        let left = x.point((-x.w / 2.0, 0.0));
        let was = s.point((-10.0, 0.0));
        assert!(
            close(left.0, was.0) && close(left.1, was.1),
            "far edge stays"
        );
    }

    #[test]
    fn size_never_drops_below_the_minimum() {
        let s = Xform::from_rect(0.0, 0.0, 20.0, 10.0);
        let g = Gesture::new(Handle::Scale(1, 1), s, (20.0, 10.0));
        let x = g.apply((-50.0, -50.0), Mods::default(), false);
        assert!(close(x.w, MIN_SIZE) && close(x.h, MIN_SIZE));
    }

    #[test]
    fn rotate_follows_the_pointer_and_snaps() {
        let s = Xform::from_rect(-5.0, -5.0, 10.0, 10.0);
        let g = Gesture::new(Handle::Rotate, s, (0.0, -20.0));
        let x = g.apply((20.0, 0.0), Mods::default(), true);
        assert!(close(x.rot, PI / 2.0));
        let y = g.apply(
            (20.0, -4.0),
            Mods {
                shift: true,
                alt: false,
            },
            true,
        );
        assert!(
            close(y.rot, 5.0 * PI / 12.0),
            "78.7° snaps to 75°: {}",
            y.rot
        );
    }

    #[test]
    fn hit_prefers_handles_then_body() {
        let x = Xform::from_rect(0.0, 0.0, 100.0, 100.0);
        let v = View {
            origin: (0.0, 0.0),
            zoom: 1.0,
        };
        assert_eq!(hit(&x, &v, (100.0, 100.0)), Some(Handle::Scale(1, 1)));
        assert_eq!(hit(&x, &v, (50.0, 50.0)), Some(Handle::Move));
        assert_eq!(hit(&x, &v, (50.0, -ROTATE_OFFSET)), Some(Handle::Rotate));
        assert_eq!(hit(&x, &v, (300.0, 300.0)), None);
    }

    #[test]
    fn snap_pulls_to_the_canvas_edges_and_center() {
        let x = Xform::from_rect(2.0, 3.0, 40.0, 20.0);
        let s = snap_move(x, 100.0, 100.0, 5.0);
        assert!(close(s.cx - s.w / 2.0, 0.0), "left edge to 0");
        assert!(close(s.cy - s.h / 2.0, 0.0), "top edge to 0");
        let far = Xform::from_rect(30.0, 40.0, 10.0, 10.0);
        assert_eq!(snap_move(far, 100.0, 100.0, 5.0), far);
        let mid = Xform::from_rect(28.0, 10.0, 40.0, 10.0);
        assert!(close(snap_move(mid, 100.0, 100.0, 5.0).cx, 50.0));
    }
}
