//! A simple color picker: a saturation/brightness square, a hue strip, a row of predefined
//! (and recently used) colors, and one slot per color to assign. The app owns the colors:
//!
//! ```ignore
//! // three colors in an array: the message carries `[Color; 3]`
//! w::color_picker(&self.colors, Msg::Colors)
//!     .palette([rgb(0x0b3d0b), rgb(0xe6e6e6), rgb(0xc26a00)])
//!
//! // any number, in a Vec / slice: the message carries `Vec<Color>`
//! w::color_picker_list(&self.theme_colors, Msg::Colors)
//! ```
//!
//! Click a slot to choose which color the square, strip and swatches edit; a picked color
//! also goes to the recent row. The selected slot, the hue (which a gray cannot carry) and the
//! recent colors are remembered per call site, not by the app.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gui_core::{Color, PointerEvent};
use gui_style::{SCALE, Styled};
use gui_ui::{Element, Widget, WidgetCx, div, text};

use crate::built::{Built, WidgetExt};
use crate::text_field::{TextField, text_input};
use crate::theme as t;
use gui_style::{full, px};

#[derive(Default, Clone)]
struct State {
    sel: usize,
    hue: f32,
    recent: Vec<Color>,
    /// the hex input and the color it last showed / produced
    hex: TextField,
    hex_color: Option<Color>,
    /// the square's saturation / value with the color they made: black and grays lose them in
    /// RGB, so the marker would jump to the left edge
    sv: Option<(f32, f32, Color)>,
}

thread_local! {
    static STATES: RefCell<HashMap<u64, State>> = RefCell::new(HashMap::new());
}

fn with_state<R>(key: u64, f: impl FnOnce(&mut State) -> R) -> R {
    STATES.with(|s| f(s.borrow_mut().entry(key).or_default()))
}

/// Hue 0..360, saturation and value 0..1.
pub fn rgb_to_hsv(c: Color) -> (f32, f32, f32) {
    let (mx, mn) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let d = mx - mn;
    let h = if d <= 1e-6 {
        0.0
    } else if mx == c.r {
        60.0 * (((c.g - c.b) / d).rem_euclid(6.0))
    } else if mx == c.g {
        60.0 * ((c.b - c.r) / d + 2.0)
    } else {
        60.0 * ((c.r - c.g) / d + 4.0)
    };
    (h, if mx <= 1e-6 { 0.0 } else { d / mx }, mx)
}

/// The color with hue `h` (0..360), saturation `s` and value `v` (0..1).
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color {
    let (h, s, v) = (h.rem_euclid(360.0), s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color {
        r: r + m,
        g: g + m,
        b: b + m,
        a: 1.0,
    }
}

fn hex(c: Color) -> String {
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    format!("#{:02X}{:02X}{:02X}", b(c.r), b(c.g), b(c.b))
}

/// `#RRGGBB`, `RRGGBB`, `#RGB` or `RGB`.
fn parse_hex(s: &str) -> Option<Color> {
    let s = s.trim().trim_start_matches('#');
    if !s.is_ascii() || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    match s.len() {
        6 => Some(Color::hex(v)),
        3 => {
            let (r, g, b) = ((v >> 8) & 15, (v >> 4) & 15, v & 15);
            Some(Color::hex((r * 17) << 16 | (g * 17) << 8 | (b * 17)))
        }
        _ => None,
    }
}

fn same(a: Color, b: Color) -> bool {
    (a.r - b.r).abs() < 0.003 && (a.g - b.g).abs() < 0.003 && (a.b - b.b).abs() < 0.003
}

/// The picker widget; build it with `color_picker` or `color_picker_list`.
pub struct ColorPicker<M> {
    colors: Vec<Color>,
    on_change: Rc<dyn Fn(Vec<Color>) -> M>,
    palette: Vec<Color>,
    recent_max: usize,
    width: f32,
}

/// A picker for exactly `N` colors: `color_picker(&self.colors, Msg::Colors)` with
/// `colors: [Color; N]` and `Msg::Colors([Color; N])`.
#[track_caller]
pub fn color_picker<const N: usize, M: 'static>(
    colors: &[Color; N],
    on_change: impl Fn([Color; N]) -> M + 'static,
) -> Built<ColorPicker<M>, M> {
    color_picker_list(colors, move |v| {
        on_change(
            v.try_into()
                .unwrap_or_else(|_| unreachable!("N colors in, N out")),
        )
    })
}

/// A picker for any number of colors; the message carries a `Vec<Color>`.
#[track_caller]
pub fn color_picker_list<M: 'static>(
    colors: &[Color],
    on_change: impl Fn(Vec<Color>) -> M + 'static,
) -> Built<ColorPicker<M>, M> {
    ColorPicker {
        colors: colors.to_vec(),
        on_change: Rc::new(on_change),
        palette: Vec::new(),
        recent_max: 5,
        width: 248.0,
    }
    .build()
}

impl<M: 'static> Built<ColorPicker<M>, M> {
    /// Predefined colors, always shown in the swatch row (before the recent ones).
    pub fn palette(self, colors: impl Into<Vec<Color>>) -> Self {
        let c = colors.into();
        self.set(move |w| w.palette = c)
    }

    /// How many recently picked colors the swatch row remembers (default 5, 0 = none).
    pub fn recent(self, n: usize) -> Self {
        self.set(move |w| w.recent_max = n)
    }

    /// Width of the square and strip in logical px (default 248).
    pub fn width(self, px: f32) -> Self {
        self.set(move |w| w.width = px.max(120.0))
    }
}

impl<M: 'static> Widget<M> for ColorPicker<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let ColorPicker {
            colors,
            on_change,
            palette,
            recent_max,
            width: w,
        } = self;
        let key = cx.id();
        let n = colors.len();
        if n == 0 {
            return div();
        }
        let disabled = cx.disabled();
        let st = with_state(key, |s| {
            s.sel = s.sel.min(n - 1);
            let (h, sat, v) = rgb_to_hsv(colors[s.sel]);
            if sat > 0.01 && v > 0.01 {
                s.hue = h;
            }
            // the hex box follows the color unless the color came from the box itself
            if !s.hex_color.is_some_and(|c| same(c, colors[s.sel])) {
                s.hex = TextField::new(hex(colors[s.sel]));
                s.hex_color = Some(colors[s.sel]);
            }
            s.clone()
        });
        let (sel, hue) = (st.sel, st.hue);
        let cur = colors[sel];
        let (_, sat, val) = match st.sv {
            Some((s, v, c)) if same(c, cur) => (0.0, s, v),
            _ => rgb_to_hsv(cur),
        };
        let sq_h = (w * 0.72).round();

        // sets the selected color and hands the new list to the app
        let put = {
            let colors = colors.clone();
            let on_change = on_change.clone();
            move |c: Color, remember: bool| {
                let (sel, mut list) = (with_state(key, |s| s.sel), colors.clone());
                if sel < list.len() {
                    list[sel] = c;
                }
                if remember {
                    with_state(key, |s| {
                        s.recent.retain(|r| !same(*r, c));
                        s.recent.insert(0, c);
                        s.recent.truncate(recent_max);
                    });
                }
                on_change(list)
            }
        };

        // ---- saturation / value square
        let ring = 14.0;
        let marker = div()
            .absolute()
            .left((sat * w - ring / 2.0) / SCALE)
            .top(((1.0 - val) * sq_h - ring / 2.0) / SCALE)
            .w(px(ring))
            .h(px(ring))
            .rounded_full()
            .border(2.0)
            .border_color(Color::WHITE)
            .bg(cur)
            .shadow(0.0, 1.0, 4.0, Color::BLACK.with_alpha(0.5));
        // the marker sits outside the clipped gradient, so it stays a full circle at the corners
        let clipped = div()
            .absolute()
            .inset(0.0)
            .rounded(3.0)
            .overflow_hidden()
            // white to the pure hue, then transparent to black on top: two layers, not three,
            // so the antialiased edge does not stack up into a ragged outline
            .gradient_x(Color::WHITE, hsv_to_rgb(hue, 1.0, 1.0))
            .child(
                div()
                    .absolute()
                    .inset(0.0)
                    .rounded(3.0)
                    .gradient_y(Color::BLACK.with_alpha(0.0), Color::BLACK),
            );
        let mut square = div().w(px(w)).h(px(sq_h)).child(clipped).child(marker);
        if !disabled {
            let sq = {
                let put = put.clone();
                move |e: &PointerEvent| {
                    let s = (e.local.x / e.size.0.max(1.0)).clamp(0.0, 1.0);
                    let v = 1.0 - (e.local.y / e.size.1.max(1.0)).clamp(0.0, 1.0);
                    let c = hsv_to_rgb(with_state(key, |st| st.hue), s, v);
                    with_state(key, |st| st.sv = Some((s, v, c)));
                    put(c, false)
                }
            };
            let (d, m, u) = (sq.clone(), sq, put.clone());
            square = square
                .on_pointer_down(move |e| Some(d(e)))
                .on_pointer_drag(move |e| Some(m(e)))
                .on_pointer_up(move |_| Some(u(cur, true)));
        }

        // ---- hue strip
        let stops: Vec<Color> = (0..=6)
            .map(|i| hsv_to_rgb(i as f32 * 60.0, 1.0, 1.0))
            .collect();
        let mut bar = div()
            .w(px(w))
            .h(px(12.0))
            .rounded_full()
            .overflow_hidden()
            .flex_row();
        for i in 0..6 {
            // children are not clipped to the rounded bar: round the two ends themselves
            let r = match i {
                0 => (1.5, 0.0, 0.0, 1.5),
                5 => (0.0, 1.5, 1.5, 0.0),
                _ => (0.0, 0.0, 0.0, 0.0),
            };
            bar = bar.child(
                div()
                    .flex_1()
                    .h(full())
                    .rounded(r)
                    .gradient_x(stops[i], stops[i + 1]),
            );
        }
        let knob = 16.0;
        let strip = div().w(px(w)).h(px(knob)).items_center().child(bar).child(
            div()
                .absolute()
                .left((hue / 360.0 * (w - knob)) / SCALE)
                .top(0.0)
                .w(px(knob))
                .h(px(knob))
                .rounded_full()
                .bg(hsv_to_rgb(hue, 1.0, 1.0))
                .border(2.0)
                .border_color(Color::WHITE)
                .shadow(0.0, 1.0, 4.0, Color::BLACK.with_alpha(0.4)),
        );
        let mut strip = strip;
        if !disabled {
            let hue_at = {
                let put = put.clone();
                move |e: &PointerEvent| {
                    let f = ((e.local.x - 8.0) / (e.size.0 - 16.0).max(1.0)).clamp(0.0, 1.0);
                    let h = (f * 360.0).min(359.99);
                    with_state(key, |s| s.hue = h);
                    let (_, s, v) = rgb_to_hsv(cur);
                    // a gray has no hue to show: only the strip's own knob moves
                    put(
                        if s > 0.01 && v > 0.01 {
                            hsv_to_rgb(h, s, v)
                        } else {
                            cur
                        },
                        false,
                    )
                }
            };
            let (d, m, u) = (hue_at.clone(), hue_at, put.clone());
            strip = strip
                .on_pointer_down(move |e| Some(d(e)))
                .on_pointer_drag(move |e| Some(m(e)))
                .on_pointer_up(move |_| Some(u(cur, true)));
        }

        // ---- palette + recent swatches
        let swatch = |c: Color, size: f32, picked: bool| {
            div()
                .w(px(size))
                .h(px(size))
                .rounded(1.5)
                .bg(c)
                .border(if picked { 2.0 } else { 1.0 })
                .border_color(if picked { t::accent() } else { t::border() })
        };
        let mut row = div().flex_row().flex_wrap().gap(2.0).items_center();
        let mut any = false;
        for (i, c) in palette.iter().enumerate() {
            let put = put.clone();
            let c = *c;
            let mut s = swatch(c, 22.0, same(c, cur)).id(("pal", i));
            if !disabled {
                s = s.on_click_with(move || put(c, true));
            }
            row = row.child(s);
            any = true;
        }
        if !palette.is_empty() && !st.recent.is_empty() {
            row = row.child(div().w(px(1.0)).h(px(18.0)).bg(t::border()));
        }
        for (i, c) in st.recent.iter().enumerate() {
            let put = put.clone();
            let c = *c;
            let mut s = swatch(c, 22.0, same(c, cur)).id(("rec", i));
            if !disabled {
                s = s.on_click_with(move || put(c, true));
            }
            row = row.child(s);
            any = true;
        }

        // ---- hex entry: type or paste, the pointer follows
        let hex_input = {
            let (colors, on_change) = (colors.clone(), on_change.clone());
            text_input(&st.hex, move |f: TextField| {
                let mut list = colors.clone();
                with_state(key, |s| {
                    if let Some(c) = parse_hex(f.text()) {
                        s.hex_color = Some(c);
                        if s.sel < list.len() {
                            list[s.sel] = c;
                        }
                    }
                    s.hex = f;
                });
                on_change(list)
            })
            .placeholder("#RRGGBB")
            .w(px(w))
            .disabled(disabled)
        };

        // ---- the colors to assign
        let mut slots = div().flex_row().gap(3.0).items_start();
        for (i, c) in colors.iter().enumerate() {
            let on_change = on_change.clone();
            let list = colors.clone();
            let picked = i == sel;
            let mut cell = div()
                .id(("slot", i))
                .flex_col()
                .items_center()
                .gap(1.0)
                .child(
                    div()
                        .w(px(48.0))
                        .h(px(48.0))
                        .rounded(2.5)
                        .bg(*c)
                        .border(if picked { 2.0 } else { 1.0 })
                        .border_color(if picked { t::accent() } else { t::border() })
                        .transition(120.0),
                )
                .child(text(hex(*c)).text_size(10.0).text_color(t::text()));
            if !disabled {
                cell = cell.on_click_with(move || {
                    with_state(key, |s| s.sel = i);
                    on_change(list.clone())
                });
            }
            slots = slots.child(cell);
        }

        let mut root = div()
            .flex_col()
            .gap(3.0)
            .p(3.0)
            .w(px(w + 24.0))
            .rounded(t::radius_box().min(5.0))
            .bg(t::surface())
            .child(square)
            .child(strip);
        root = root.border(1.0).border_color(t::border());
        if any {
            root = root.child(row);
        }
        root = root.child(hex_input).child(slots);
        if disabled {
            root = root.opacity(0.5);
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips() {
        for c in [
            Color::hex(0x1634d3),
            Color::hex(0xc26a00),
            Color::hex(0x808080),
            Color::hex(0xffffff),
        ] {
            let (h, s, v) = rgb_to_hsv(c);
            assert!(same(hsv_to_rgb(h, s, v), c), "{c:?}");
        }
        assert!(same(hsv_to_rgb(0.0, 1.0, 1.0), Color::hex(0xff0000)));
        assert!(same(hsv_to_rgb(120.0, 1.0, 1.0), Color::hex(0x00ff00)));
        assert_eq!(hex(Color::hex(0x1634d3)), "#1634D3");
        assert!(same(parse_hex("#1634d3").unwrap(), Color::hex(0x1634d3)));
        assert!(same(parse_hex("f80").unwrap(), Color::hex(0xff8800)));
        assert!(parse_hex("#12").is_none() && parse_hex("zzzzzz").is_none());
    }

    #[test]
    fn array_form_gives_back_an_array() {
        let c = [Color::BLACK; 3];
        let _ = color_picker(&c, |a: [Color; 3]| a.len());
    }
}
