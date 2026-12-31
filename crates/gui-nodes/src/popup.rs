//! The popups the canvas draws over everything: the drop-down list and the color picker.
//! Geometry in canvas px (they do not zoom with the graph), and the HSV math.

use gui_core::Color;

/// Height of one drop-down / menu item at scale 1, px.
pub const ITEM_H: f32 = 22.0;
/// Preset swatches in the color picker.
pub const PRESETS: [u32; 8] = [
    0xffffff, 0x9ca3af, 0x111827, 0xef4444, 0xf59e0b, 0x22c55e, 0x3b82f6, 0xa855f7,
];
/// Width of the add menu's main list at scale 1, px.
pub const MENU_W: f32 = 190.0;
/// Width of its category submenu at scale 1, px.
pub const SUB_W: f32 = 210.0;
/// Most rows the add menu shows at once (search results are cut here).
pub const MENU_ROWS: usize = 14;

/// (x, y, w, h)
pub type R = (f32, f32, f32, f32);

/// Whether `p` is inside `r`.
pub fn inside(r: R, p: (f32, f32)) -> bool {
    p.0 >= r.0 && p.0 <= r.0 + r.2 && p.1 >= r.1 && p.1 <= r.1 + r.3
}

/// Fit a box of `size` at `anchor` (the field's bottom-left) inside `bounds`: below the field
/// if it fits, else above it (`field_h` px up), else pushed in.
fn place(anchor: (f32, f32), field_h: f32, size: (f32, f32), bounds: (f32, f32)) -> R {
    let mut y = anchor.1 + 2.0;
    if y + size.1 > bounds.1 {
        y = anchor.1 - field_h - size.1 - 2.0;
    }
    let y = y.clamp(0.0, (bounds.1 - size.1).max(0.0));
    let x = anchor.0.clamp(0.0, (bounds.0 - size.0).max(0.0));
    (x, y, size.0, size.1)
}

/// The drop-down list's box. Popups are drawn at scale `s` (the canvas zoom, limited) so they
/// stay in proportion with the nodes they belong to.
pub fn dropdown_rect(
    anchor: (f32, f32),
    field: (f32, f32),
    n: usize,
    bounds: (f32, f32),
    s: f32,
) -> R {
    place(
        anchor,
        field.1,
        (field.0.max(120.0 * s), (n as f32 * ITEM_H + 6.0) * s),
        bounds,
    )
}

/// Item `i` of a drop-down whose box is `r`.
pub fn dropdown_item(r: R, i: usize, s: f32) -> R {
    (
        r.0 + 3.0 * s,
        r.1 + (3.0 + i as f32 * ITEM_H) * s,
        r.2 - 6.0 * s,
        ITEM_H * s,
    )
}

/// Which item `p` is over.
pub fn dropdown_at(r: R, n: usize, p: (f32, f32), s: f32) -> Option<usize> {
    (0..n).find(|i| inside(dropdown_item(r, *i, s), p))
}

/// The add menu's main panel for `rows` rows, with its search box on top, placed at the
/// pointer (`anchor`).
pub fn menu_main(anchor: (f32, f32), rows: usize, bounds: (f32, f32), s: f32) -> R {
    let h = (ITEM_H + 10.0 + rows.max(1) as f32 * ITEM_H) * s;
    let x = anchor.0.clamp(0.0, (bounds.0 - MENU_W * s).max(0.0));
    let y = anchor.1.clamp(0.0, (bounds.1 - h).max(0.0));
    (x, y, MENU_W * s, h)
}

/// The search box inside the main panel.
pub fn menu_search(r: R, s: f32) -> R {
    (
        r.0 + 5.0 * s,
        r.1 + 5.0 * s,
        r.2 - 10.0 * s,
        (ITEM_H - 2.0) * s,
    )
}

/// Row `i` of the main panel (below the search box).
pub fn menu_row(r: R, i: usize, s: f32) -> R {
    (
        r.0 + 3.0 * s,
        r.1 + (ITEM_H + 8.0 + i as f32 * ITEM_H) * s,
        r.2 - 6.0 * s,
        ITEM_H * s,
    )
}

/// Which main row `p` is over.
pub fn menu_row_at(r: R, rows: usize, p: (f32, f32), s: f32) -> Option<usize> {
    (0..rows).find(|i| inside(menu_row(r, *i, s), p))
}

/// The submenu beside main row `row_rect`, `rows` rows tall: to the right if it fits, else to
/// the left.
pub fn menu_sub(main: R, row_rect: R, rows: usize, bounds: (f32, f32), s: f32) -> R {
    let (w, h) = (SUB_W * s, (rows.max(1) as f32 * ITEM_H + 6.0) * s);
    let x = if main.0 + main.2 + w <= bounds.0 {
        main.0 + main.2 - 2.0
    } else {
        (main.0 - w + 2.0).max(0.0)
    };
    let y = (row_rect.1 - 3.0 * s).clamp(0.0, (bounds.1 - h).max(0.0));
    (x, y, w, h)
}

/// Row `i` of a submenu.
pub fn sub_row(r: R, i: usize, s: f32) -> R {
    (
        r.0 + 3.0 * s,
        r.1 + (3.0 + i as f32 * ITEM_H) * s,
        r.2 - 6.0 * s,
        ITEM_H * s,
    )
}

/// Which submenu row `p` is over.
pub fn sub_row_at(r: R, rows: usize, p: (f32, f32), s: f32) -> Option<usize> {
    (0..rows).find(|i| inside(sub_row(r, *i, s), p))
}

/// The color picker's parts.
pub struct ColorLayout {
    /// the whole panel
    pub panel: R,
    /// saturation (x) / value (y) square
    pub sv: R,
    /// hue strip
    pub hue: R,
    /// preset swatches
    pub swatches: Vec<R>,
}

/// Lay out the picker at scale `s`.
pub fn color_layout(anchor: (f32, f32), field_h: f32, bounds: (f32, f32), s: f32) -> ColorLayout {
    let panel = place(anchor, field_h, (176.0 * s, 178.0 * s), bounds);
    let (x, y) = (panel.0, panel.1);
    ColorLayout {
        panel,
        sv: (x + 8.0 * s, y + 8.0 * s, 160.0 * s, 112.0 * s),
        hue: (x + 8.0 * s, y + 128.0 * s, 160.0 * s, 14.0 * s),
        swatches: (0..PRESETS.len())
            .map(|i| {
                (
                    x + (8.0 + i as f32 * 20.0) * s,
                    y + 152.0 * s,
                    16.0 * s,
                    16.0 * s,
                )
            })
            .collect(),
    }
}

/// Hue (0..360), saturation and value (0..1) to a color.
pub fn hsv(h: f32, s: f32, v: f32) -> Color {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    Color {
        r: r + m,
        g: g + m,
        b: b + m,
        a: 1.0,
    }
}

/// A color's hue (0..360), saturation and value.
pub fn to_hsv(c: Color) -> (f32, f32, f32) {
    let mx = c.r.max(c.g).max(c.b);
    let mn = c.r.min(c.g).min(c.b);
    let d = mx - mn;
    let h = if d <= f32::EPSILON {
        0.0
    } else if mx == c.r {
        60.0 * (((c.g - c.b) / d).rem_euclid(6.0))
    } else if mx == c.g {
        60.0 * ((c.b - c.r) / d + 2.0)
    } else {
        60.0 * ((c.r - c.g) / d + 4.0)
    };
    (h, if mx <= f32::EPSILON { 0.0 } else { d / mx }, mx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips() {
        for c in [
            Color {
                r: 0.9,
                g: 0.2,
                b: 0.4,
                a: 1.0,
            },
            Color {
                r: 0.1,
                g: 0.8,
                b: 0.3,
                a: 1.0,
            },
            Color {
                r: 0.2,
                g: 0.3,
                b: 0.95,
                a: 1.0,
            },
        ] {
            let (h, s, v) = to_hsv(c);
            let d = hsv(h, s, v);
            assert!(
                (c.r - d.r).abs() < 1e-3 && (c.g - d.g).abs() < 1e-3 && (c.b - d.b).abs() < 1e-3
            );
        }
    }

    #[test]
    fn popups_stay_inside_the_canvas() {
        for s in [0.6, 1.0, 2.0] {
            let r = dropdown_rect((790.0, 590.0), (100.0, 20.0), 5, (800.0, 600.0), s);
            assert!(r.0 + r.2 <= 800.0 && r.1 >= 0.0 && r.1 + r.3 <= 600.0);
            let l = color_layout((10.0, 10.0), 20.0, (800.0, 600.0), s);
            assert!(inside(l.panel, (l.sv.0 + 1.0, l.sv.1 + 1.0)));
            assert_eq!(l.swatches.len(), PRESETS.len());
        }
    }

    #[test]
    fn popups_scale_with_the_zoom() {
        let a = color_layout((10.0, 10.0), 20.0, (2000.0, 2000.0), 1.0);
        let b = color_layout((10.0, 10.0), 20.0, (2000.0, 2000.0), 2.0);
        assert!((b.sv.2 / a.sv.2 - 2.0).abs() < 1e-4 && (b.panel.3 / a.panel.3 - 2.0).abs() < 1e-4);
    }

    #[test]
    fn the_menu_submenu_flips_when_there_is_no_room() {
        let main = menu_main((700.0, 10.0), 5, (800.0, 600.0), 1.0);
        let row = menu_row(main, 1, 1.0);
        let sub = menu_sub(main, row, 6, (800.0, 600.0), 1.0);
        assert!(
            sub.0 + sub.2 <= main.0 + 3.0,
            "opens to the left of the panel"
        );
    }
}
