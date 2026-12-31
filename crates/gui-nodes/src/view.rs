//! Where things are: the pan/zoom transform and the fixed layout of a node (header, one row
//! per socket pair). Shared by hit-testing and painting so they can never disagree.

use crate::graph::{Dir, Field, Node, Port};

/// Header height, graph units.
pub const HEADER: f32 = 26.0;
/// Height of one socket row, graph units.
pub const ROW: f32 = 22.0;
/// Padding below the last row and beside value bars, graph units.
pub const PAD: f32 = 8.0;
/// Socket dot radius, graph units.
pub const PORT_R: f32 = 5.0;
/// Size of a reroute dot, graph units.
pub const REROUTE: f32 = 14.0;
/// Height of a button, drop-down, color swatch or one-line text box, graph units.
pub const FIELD_H: f32 = 20.0;
/// Minimum height of a text area, graph units.
pub const AREA_H: f32 = 56.0;
/// Minimum height of an image, graph units.
pub const IMAGE_H: f32 = 72.0;
/// Gap between fields, graph units.
pub const FIELD_GAP: f32 = 4.0;
/// Narrowest a node can be resized to, graph units.
pub const MIN_W: f32 = 100.0;
/// Size of the resize grip in the bottom-right corner, px.
pub const GRIP: f32 = 14.0;
/// Zoom limits.
pub const ZOOM_MIN: f32 = 0.1;
/// Zoom limits.
pub const ZOOM_MAX: f32 = 3.0;

/// Pan and zoom: `screen = graph * zoom + pan`, in the canvas' own pixel space (its top-left
/// is `(0, 0)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// screen position of the graph origin
    pub pan: (f32, f32),
    /// screen px per graph unit
    pub zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        View {
            pan: (0.0, 0.0),
            zoom: 1.0,
        }
    }
}

impl View {
    /// Graph point to canvas px.
    pub fn to_screen(&self, p: (f32, f32)) -> (f32, f32) {
        (p.0 * self.zoom + self.pan.0, p.1 * self.zoom + self.pan.1)
    }

    /// Canvas px to graph point.
    pub fn to_graph(&self, p: (f32, f32)) -> (f32, f32) {
        (
            (p.0 - self.pan.0) / self.zoom,
            (p.1 - self.pan.1) / self.zoom,
        )
    }

    /// Zoom by `factor` keeping the graph point under canvas point `at` where it is.
    pub fn zoom_at(&mut self, at: (f32, f32), factor: f32) {
        let g = self.to_graph(at);
        self.zoom = (self.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        self.pan = (at.0 - g.0 * self.zoom, at.1 - g.1 * self.zoom);
    }
}

/// Number of socket rows of a node: one per output, then one per input.
pub fn rows(n: &Node) -> usize {
    if n.reroute {
        0
    } else {
        (n.inputs.len() + n.outputs.len()).max(1)
    }
}

/// The row a socket sits on: outputs first, then the inputs below them, like Blender.
pub fn socket_row(n: &Node, dir: Dir, i: usize) -> usize {
    match dir {
        Dir::Out => i,
        Dir::In => n.outputs.len() + i,
    }
}

/// Where the fields start, relative to the node's top, graph units.
fn fields_top(n: &Node) -> f32 {
    HEADER + rows(n) as f32 * ROW + 2.0
}

/// Height of field `i`: its natural height, plus its share of the resize for stretching ones.
pub fn field_h(n: &Node, i: usize) -> f32 {
    let Some(f) = n.fields.get(i) else { return 0.0 };
    let base = match f {
        Field::Text {
            multiline: true, ..
        } => AREA_H,
        Field::Image(_) => IMAGE_H,
        Field::Custom(c) => c.height,
        _ => FIELD_H,
    };
    if f.flexible() {
        let k = n.fields.iter().filter(|f| f.flexible()).count().max(1) as f32;
        base + n.extra_h / k
    } else {
        base
    }
}

/// A node's height, graph units.
pub fn node_h(n: &Node) -> f32 {
    if n.reroute {
        return REROUTE;
    }
    if n.collapsed {
        return HEADER;
    }
    let fields: f32 = (0..n.fields.len()).map(|i| field_h(n, i) + FIELD_GAP).sum();
    let fields = if n.fields.is_empty() {
        0.0
    } else {
        fields + 2.0
    };
    HEADER + rows(n) as f32 * ROW + fields + PAD
}

/// Whether the node can be resized by its corner.
pub fn resizable(n: &Node) -> bool {
    !n.reroute && !n.collapsed
}

/// Field `i`'s box: (x, y, w, h), graph units.
pub fn field_rect(n: &Node, i: usize) -> (f32, f32, f32, f32) {
    let mut y = n.pos.1 + fields_top(n);
    for k in 0..i {
        y += field_h(n, k) + FIELD_GAP;
    }
    (n.pos.0 + PAD, y, n.width - 2.0 * PAD, field_h(n, i))
}

/// Center of row `i`, graph units (y).
pub fn row_y(n: &Node, i: usize) -> f32 {
    n.pos.1 + HEADER + (i as f32 + 0.5) * ROW
}

/// A socket's dot center, graph units. A reroute's two sockets are its one dot; a collapsed
/// node's sockets gather on its header.
pub fn port_pos(n: &Node, p: Port) -> (f32, f32) {
    if n.reroute {
        return (n.pos.0 + REROUTE * 0.5, n.pos.1 + REROUTE * 0.5);
    }
    let x = match p.dir {
        Dir::In => n.pos.0,
        Dir::Out => n.pos.0 + n.width,
    };
    if n.collapsed {
        return (x, n.pos.1 + HEADER * 0.5);
    }
    (x, row_y(n, socket_row(n, p.dir, p.index as usize)))
}

/// The value bar of input `i`: (x, y, w, h) in graph units. It spans the input's row.
pub fn value_bar(n: &Node, i: usize) -> (f32, f32, f32, f32) {
    let x = n.pos.0 + PAD + PORT_R;
    let w = n.width - 2.0 * (PAD + PORT_R);
    let r = socket_row(n, Dir::In, i);
    (x, row_y(n, r) - ROW * 0.5 + 2.0, w, ROW - 4.0)
}

/// Width of the arrow buttons at either end of a number widget, graph units.
pub const ARROW_W: f32 = 16.0;

/// Where on a number widget a point is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumZone {
    /// the left arrow: step down
    Dec,
    /// the middle: drag to change, click to type
    Mid,
    /// the right arrow: step up
    Inc,
}

/// The zone of a number widget `w` wide that `x` (from its left edge) falls in. Narrow widgets
/// have no arrows.
pub fn num_zone(w: f32, x: f32) -> NumZone {
    if w < 3.5 * ARROW_W {
        NumZone::Mid
    } else if x < ARROW_W {
        NumZone::Dec
    } else if x > w - ARROW_W {
        NumZone::Inc
    } else {
        NumZone::Mid
    }
}

/// A number as a widget shows it: whole for integers, three decimals otherwise.
pub fn fmt_value(v: f32, int: bool) -> String {
    if int {
        format!("{v:.0}")
    } else {
        format!("{v:.3}")
    }
}

/// A number as it is typed for editing: no trailing zeros.
pub fn fmt_edit(v: f32, int: bool) -> String {
    if int {
        return format!("{v:.0}");
    }
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// How much one arrow click or one pixel-ish of dragging changes a number: 1 for integers,
/// else a power of ten about a hundredth of the range (0.1 when unbounded).
pub fn num_step(lo: f32, hi: f32, int: bool) -> f32 {
    if int {
        return 1.0;
    }
    if hi > lo {
        10f32.powf(((hi - lo) / 100.0).log10().floor())
    } else {
        0.1
    }
}

/// Control points of the wire from output `a` to input `b` (screen px): horizontal tangents
/// whose length grows with the distance, like Blender's.
pub fn bezier(a: (f32, f32), b: (f32, f32), zoom: f32) -> [(f32, f32); 4] {
    let k = ((b.0 - a.0).abs() * 0.5).max(40.0 * zoom);
    [a, (a.0 + k, a.1), (b.0 - k, b.1), b]
}

/// A point on a cubic bezier.
pub fn bezier_at(c: &[(f32, f32); 4], t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let (a, b, c2, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (
        a * c[0].0 + b * c[1].0 + c2 * c[2].0 + d * c[3].0,
        a * c[0].1 + b * c[1].1 + c2 * c[2].1 + d * c[3].1,
    )
}

/// How many straight pieces a wire of this size needs: about one per 10 px of chord, 6..48.
pub fn segments(c: &[(f32, f32); 4]) -> usize {
    let len = (c[3].0 - c[0].0).hypot(c[3].1 - c[0].1);
    ((len / 10.0) as usize + 6).min(48)
}

/// Distance from `p` to segment `a`-`b`.
pub fn dist_seg(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 <= f32::EPSILON {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_round_trips() {
        let v = View {
            pan: (30.0, -12.0),
            zoom: 1.7,
        };
        let g = v.to_graph(v.to_screen((5.0, 9.0)));
        assert!((g.0 - 5.0).abs() < 1e-4 && (g.1 - 9.0).abs() < 1e-4);
    }

    #[test]
    fn zoom_keeps_cursor_point() {
        let mut v = View::default();
        let at = (200.0, 120.0);
        let before = v.to_graph(at);
        v.zoom_at(at, 1.5);
        let after = v.to_graph(at);
        assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3);
        v.zoom_at(at, 1000.0);
        assert_eq!(v.zoom, ZOOM_MAX);
    }

    #[test]
    fn segment_distance() {
        assert!((dist_seg((5.0, 3.0), (0.0, 0.0), (10.0, 0.0)) - 3.0).abs() < 1e-5);
        assert!((dist_seg((-4.0, 3.0), (0.0, 0.0), (10.0, 0.0)) - 5.0).abs() < 1e-5);
    }

    #[test]
    fn bezier_ends() {
        let c = bezier((0.0, 0.0), (100.0, 50.0), 1.0);
        assert_eq!(bezier_at(&c, 0.0), (0.0, 0.0));
        let e = bezier_at(&c, 1.0);
        assert!((e.0 - 100.0).abs() < 1e-4 && (e.1 - 50.0).abs() < 1e-4);
    }
}
