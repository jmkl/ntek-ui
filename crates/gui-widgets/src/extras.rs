//! More of the Liquid Glass reference set: search field, progress ring, color well, navigation
//! bar, action sheet, sheet and date picker. They work in every theme and take the glass look
//! under [`hyper`](crate::hyper).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gui_core::Color;
use gui_style::{Animation, Styled};
use gui_ui::{Element, Overlay, Placement, Widget, WidgetCx, div, icon, text};

use crate::built::{Built, WidgetExt};
use crate::color_picker::color_picker_list;
use crate::hyper;
use crate::text_field::{TextField, text_input};
use crate::theme as t;
use crate::tone::Tone;
use gui_style::{frac, full, px};

const SEARCH_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="2.2" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>"#;
const CLEAR_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="currentColor" stroke="none"><path fill-rule="evenodd" d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Zm-3.3 5.3L12 10.6l3.3-3.3 1.4 1.4-3.3 3.3 3.3 3.3-1.4 1.4-3.3-3.3-3.3 3.3-1.4-1.4 3.3-3.3-3.3-3.3 1.4-1.4Z"/></svg>"#;
const BACK_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="m15 18-6-6 6-6"/></svg>"#;

fn glass_or<M: 'static>(el: Element<M>, radius: f32) -> Element<M> {
    if hyper::active() {
        el.rounded(radius)
            .glass_with(hyper::pane().thin_rim(14.0).shadow(hyper::soft(0.16), 4.0, 16.0))
    } else {
        el.rounded(radius)
            .bg(t::surface_hi())
            .border(1.0)
            .border_color(t::border())
    }
}

// ------------------------------------------------------------------------ search field

/// A capsule text input with a magnifier and a clear button that shows while there is text:
/// `search_field(&self.query, Msg::Query).placeholder("Search")`.
pub struct SearchField<M> {
    field: TextField,
    on_change: Rc<dyn Fn(TextField) -> M>,
    placeholder: String,
}

impl<M: 'static> Widget<M> for SearchField<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let SearchField {
            field,
            on_change,
            placeholder,
        } = self;
        let clear = (!field.is_empty()).then(|| {
            let f = on_change.clone();
            icon(gui_core::icon_svg(CLEAR_SVG))
                .size(4.5)
                .text_color_themed(t::muted(), 0.7)
                .cursor(gui_core::CursorIcon::Pointer)
                .hover(|s| s.text_color(t::text()))
                .on_click_with(move || f(TextField::default()))
        });
        let input = text_input(&field, move |f| on_change(f))
            .placeholder(placeholder)
            .flex_1()
            .bg(Color::TRANSPARENT)
            .border(0.0)
            .focus(|s| s.border(0.0).border_color(Color::TRANSPARENT));
        let mut row = div()
            .h(sp.field_h)
            .px(3.0)
            .gap(1.5)
            .items_center()
            .rounded_full()
            .bg(if hyper::active() {
                hyper::control_fill()
            } else {
                t::surface_hi()
            })
            .child(
                icon(gui_core::icon_svg(SEARCH_SVG))
                    .size(4.5)
                    .text_color_themed(t::muted(), 0.7),
            )
            .child(input);
        if let Some(c) = clear {
            row = row.child(c);
        }
        row
    }
}

/// A search box (capsule, magnifier, clear button).
#[track_caller]
pub fn search_field<M: 'static>(
    field: &TextField,
    on_change: impl Fn(TextField) -> M + 'static,
) -> Built<SearchField<M>, M> {
    SearchField {
        field: field.clone(),
        on_change: Rc::new(on_change),
        placeholder: "Search".into(),
    }
    .build()
}

impl<M: 'static> Built<SearchField<M>, M> {
    /// Hint shown while empty (default "Search").
    pub fn placeholder(self, s: impl Into<String>) -> Self {
        let s = s.into();
        self.set(move |w| w.placeholder = s)
    }
}

// ------------------------------------------------------------------------ progress ring

thread_local! {
    static RINGS: RefCell<HashMap<u8, &'static str>> = RefCell::new(HashMap::new());
}

/// The ring's SVG for `pct` percent (cached; the icon API takes `&'static str`).
fn ring_svg(pct: u8) -> &'static str {
    RINGS.with(|r| {
        *r.borrow_mut().entry(pct).or_insert_with(|| {
            let c = 2.0 * std::f32::consts::PI * 9.0;
            let s = format!(
                r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3"><circle cx="12" cy="12" r="9" stroke-opacity="0.22"/><circle cx="12" cy="12" r="9" stroke-linecap="round" transform="rotate(-90 12 12)" stroke-dasharray="{:.2} {:.2}"/></svg>"#,
                c * pct as f32 / 100.0,
                c
            );
            Box::leak(s.into_boxed_str())
        })
    })
}

/// A circular progress indicator for `fraction` in 0..=1 (24 px; `.size(..)` resizes).
pub struct ProgressRing {
    fraction: f32,
    tone: Tone,
}

impl<M: 'static> Widget<M> for ProgressRing {
    fn view(self, _: &WidgetCx) -> Element<M> {
        let pct = (self.fraction.clamp(0.0, 1.0) * 100.0).round() as u8;
        icon(gui_core::icon_svg(ring_svg(pct))).text_color(self.tone.color())
    }
}

/// A progress ring.
#[track_caller]
pub fn progress_ring<M: 'static>(fraction: f32) -> Built<ProgressRing, M> {
    ProgressRing {
        fraction,
        tone: Tone::Primary,
    }
    .build()
}

impl<M: 'static> Built<ProgressRing, M> {
    /// The color role of the arc (default `Primary`).
    pub fn tone(self, tone: Tone) -> Self {
        self.set(move |w| w.tone = tone)
    }
}

// ------------------------------------------------------------------------ color well

thread_local! {
    static WELLS: RefCell<HashMap<u64, bool>> = RefCell::new(HashMap::new());
}

/// A round color swatch; clicking it opens a color picker popover and every change goes to
/// `on_change`: `color_well(self.accent, Msg::Accent)`.
pub struct ColorWell<M> {
    color: Color,
    on_change: Rc<dyn Fn(Color) -> M>,
    palette: Vec<Color>,
}

impl<M: 'static> Widget<M> for ColorWell<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let ColorWell {
            color,
            on_change,
            palette,
        } = self;
        let key = cx.id();
        let open = WELLS.with(|w| w.borrow().get(&key).copied().unwrap_or(false));
        let toggle = {
            let f = on_change.clone();
            move |to: bool| {
                WELLS.with(|w| w.borrow_mut().insert(key, to));
                f(color)
            }
        };
        let size = t::spec(cx).field_h;
        let mut well = div()
            .w(size)
            .h(size)
            .rounded_full()
            .bg(color)
            .border(2.0)
            .border_color(t::border_hi())
            .cursor(gui_core::CursorIcon::Pointer)
            .shadow(0.0, 1.0, 3.0, Color::BLACK.with_alpha(0.25));
        if !cx.disabled() {
            let t1 = toggle.clone();
            well = well.on_click_with(move || t1(!open));
        }
        well.overlay_if(open, move || {
            let f = on_change.clone();
            let mut pk = color_picker_list(&[color], move |v: Vec<Color>| f(v[0]));
            if !palette.is_empty() {
                pk = pk.palette(palette);
            }
            Overlay::new(pk, Placement::Below).on_dismiss_with(move || toggle(false))
        })
    }
}

/// A color swatch that opens a picker.
#[track_caller]
pub fn color_well<M: 'static>(
    color: Color,
    on_change: impl Fn(Color) -> M + 'static,
) -> Built<ColorWell<M>, M> {
    ColorWell {
        color,
        on_change: Rc::new(on_change),
        palette: Vec::new(),
    }
    .build()
}

impl<M: 'static> Built<ColorWell<M>, M> {
    /// Predefined colors in the popover (see `color_picker(..).palette`).
    pub fn palette(self, colors: impl Into<Vec<Color>>) -> Self {
        let c = colors.into();
        self.set(move |w| w.palette = c)
    }
}

// ------------------------------------------------------------------------ navigation bar

/// A bar with a back button, a centered title and actions on the right.
pub struct NavBar<M> {
    title: String,
    back: Option<(String, M)>,
    actions: Vec<Element<M>>,
}

impl<M: Clone + 'static> Widget<M> for NavBar<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let back = match self.back {
            Some((label, msg)) => div()
                .h(sp.field_h)
                .px(2.0)
                .gap(0.5)
                .items_center()
                .rounded_full()
                .hover(|s| s.bg(t::surface_hi()))
                .transition(100.0)
                .child(
                    icon(gui_core::icon_svg(BACK_SVG))
                        .size(5.0)
                        .text_color(t::accent()),
                )
                .child(text(label).text_color(t::accent()))
                .on_click(msg),
            None => div(),
        };
        let bar = div()
            .w(full())
            .h(sp.field_h + 3.0)
            .px(2.0)
            .items_center()
            // three equal columns keep the title in the middle whatever the sides hold
            .child(div().flex_1().child(back))
            .child(
                text(self.title)
                    .font_semibold()
                    .nowrap()
                    .text_color_themed(t::text(), 1.0),
            )
            .child(
                div()
                    .flex_1()
                    .flex_row()
                    .justify_end()
                    .gap(1.0)
                    .children(self.actions),
            );
        if hyper::active() {
            bar
        } else {
            div()
                .w(full())
                .flex_col()
                .bg(t::surface())
                .child(bar)
                .child(div().w(full()).h(px(1.0)).bg(t::border()))
        }
    }
}

/// `nav_bar("Settings").back("Home", Msg::Back).action(icon_button(..))`.
#[track_caller]
pub fn nav_bar<M: Clone + 'static>(title: impl Into<String>) -> Built<NavBar<M>, M> {
    NavBar {
        title: title.into(),
        back: None,
        actions: Vec::new(),
    }
    .build()
}

impl<M: Clone + 'static> Built<NavBar<M>, M> {
    /// A back button on the left with a label (often the previous screen's title).
    pub fn back(self, label: impl Into<String>, msg: M) -> Self {
        let l = label.into();
        self.set(move |w| w.back = Some((l, msg)))
    }

    /// A control on the right.
    pub fn action(self, el: impl Into<Element<M>>) -> Self {
        let e = el.into();
        self.set(move |w| w.actions.push(e))
    }
}

// ------------------------------------------------------------------------ action sheet

/// A modal list of choices that rises from the bottom, with a separate Cancel row. Attach with
/// `.overlay_if(open, || action_sheet(..).into_overlay())`.
pub struct ActionSheet<M> {
    title: Option<String>,
    items: Vec<(String, M, bool)>,
    cancel: M,
}

impl<M: Clone + 'static> Widget<M> for ActionSheet<M> {
    fn view(self, _: &WidgetCx) -> Element<M> {
        let row = |label: String, msg: M, tone: Option<Color>, bold: bool| {
            let mut tx = text(label).text_color(tone.unwrap_or_else(t::accent));
            if bold {
                tx = tx.font_semibold();
            }
            div()
                .w(full())
                .h(12.0)
                .items_center()
                .justify_center()
                .hover(|s| s.bg(t::surface_hi()))
                .active(|s| s.bg(t::surface_hover()))
                .transition(100.0)
                .child(tx)
                .on_click(msg)
        };
        let mut group = div().w(full()).flex_col().overflow_hidden();
        if let Some(title) = self.title {
            group = group.child(
                div().w(full()).py(3.0).items_center().justify_center().child(
                    text(title)
                        .text_size(12.0)
                        .text_color_themed(t::muted(), 0.8),
                ),
            );
        }
        for (i, (label, msg, destructive)) in self.items.into_iter().enumerate() {
            if i > 0 || group_has_title(&group) {
                group = group.child(div().w(full()).h(px(1.0)).bg(t::border()));
            }
            group = group.child(row(label, msg, destructive.then(t::color::error), false));
        }
        let r = if hyper::active() { 5.0 } else { t::radius_box() };
        let card = |el: Element<M>| {
            let el = el.rounded(r);
            if hyper::active() {
                el.glass_with(hyper::pane().thin_rim(14.0).shadow(hyper::soft(0.16), 4.0, 16.0))
            } else {
                el.bg(t::surface())
            }
        };
        div()
            .w(px(360.0))
            .flex_col()
            .gap(2.0)
            .enter(
                Animation::new(200.0)
                    .easing(gui_style::Easing::EaseOut)
                    .from(|k| k.translate(0.0, 40.0).opacity(0.0))
                    .to(|k| k.translate(0.0, 0.0).opacity(1.0)),
            )
            .child(card(group))
            .child(card(row("Cancel".into(), self.cancel, None, true)))
    }
}

fn group_has_title<M>(_: &Element<M>) -> bool {
    false
}

/// `action_sheet("Delete this photo?", Msg::CloseSheet).item("Delete", Msg::Delete).destructive()`
#[track_caller]
pub fn action_sheet<M: Clone + 'static>(
    title: impl Into<String>,
    cancel: M,
) -> Built<ActionSheet<M>, M> {
    let title = title.into();
    ActionSheet {
        title: (!title.is_empty()).then_some(title),
        items: Vec::new(),
        cancel,
    }
    .build()
}

impl<M: Clone + 'static> Built<ActionSheet<M>, M> {
    /// A choice; the row sends `msg`.
    pub fn item(self, label: impl Into<String>, msg: M) -> Self {
        let l = label.into();
        self.set(move |w| w.items.push((l, msg, false)))
    }

    /// Make the last item red (it deletes something).
    pub fn destructive(self) -> Self {
        self.set(|w| {
            if let Some(last) = w.items.last_mut() {
                last.2 = true;
            }
        })
    }

    /// The modal overlay: rises from the bottom center, a tap outside cancels.
    pub fn into_overlay(self) -> Overlay<M> {
        let cancel = self.widget.cancel.clone();
        Overlay::new(self.into_element(), Placement::Aligned(0.5, 1.0, 16.0))
            .modal()
            .on_dismiss(cancel)
    }
}

// ------------------------------------------------------------------------ sheet

/// A panel that slides up from the bottom of the window: half height by default, or `.full()`.
pub struct Sheet<M> {
    body: Element<M>,
    on_close: M,
    full: bool,
    width: f32,
}

impl<M: Clone + 'static> Widget<M> for Sheet<M> {
    fn view(self, _: &WidgetCx) -> Element<M> {
        let r = if hyper::active() { 6.0 } else { t::radius_box() * 1.5 };
        let mut el = div()
            .w(px(self.width))
            .h(frac(if self.full { 0.94 } else { 0.5 }))
            .flex_col()
            .items_center()
            .gap(2.0)
            .p(3.0)
            .rounded((r, r, 0.0, 0.0))
            .enter(
                Animation::new(240.0)
                    .easing(gui_style::Easing::EaseOut)
                    .from(|k| k.translate(0.0, 80.0).opacity(0.0))
                    .to(|k| k.translate(0.0, 0.0).opacity(1.0)),
            )
            .child(
                div()
                    .w(px(36.0))
                    .h(px(5.0))
                    .rounded_full()
                    .bg(t::muted().with_alpha(0.5))
                    .on_click(self.on_close.clone()),
            )
            .child(div().w(full()).flex_1().flex_col().child(self.body));
        el = if hyper::active() {
            el.glass_with(hyper::pane().thin_rim(14.0).shadow(hyper::soft(0.2), 6.0, 24.0))
        } else {
            el.bg(t::surface()).shadow(0.0, -4.0, 24.0, t::shadow())
        };
        el
    }
}

/// A bottom sheet: attach with `.overlay_if(open, || sheet(content, Msg::Close).into_overlay())`.
#[track_caller]
pub fn sheet<M: Clone + 'static>(
    body: impl Into<Element<M>>,
    on_close: M,
) -> Built<Sheet<M>, M> {
    Sheet {
        body: body.into(),
        on_close,
        full: false,
        width: 560.0,
    }
    .build()
}

impl<M: Clone + 'static> Built<Sheet<M>, M> {
    /// Almost the whole window height instead of half.
    pub fn full(self) -> Self {
        self.set(|w| w.full = true)
    }

    /// Width in logical px (default 560).
    pub fn width(self, px: f32) -> Self {
        self.set(move |w| w.width = px)
    }

    /// The modal overlay: slides up at the bottom center; a tap outside or on the grabber
    /// closes it.
    pub fn into_overlay(self) -> Overlay<M> {
        let close = self.widget.on_close.clone();
        Overlay::new(self.into_element(), Placement::Aligned(0.5, 1.0, 0.0))
            .modal()
            .on_dismiss(close)
    }
}

// ------------------------------------------------------------------------ date picker

/// A calendar date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    /// e.g. 2026
    pub year: i32,
    /// 1..=12
    pub month: u32,
    /// 1..=31
    pub day: u32,
}

impl Date {
    /// `month` 1..=12, `day` 1..=31 (clamped to the month's length).
    pub fn new(year: i32, month: u32, day: u32) -> Date {
        let month = month.clamp(1, 12);
        Date {
            year,
            month,
            day: day.clamp(1, days_in_month(year, month)),
        }
    }

    /// 0 = Sunday .. 6 = Saturday.
    pub fn weekday(self) -> u32 {
        weekday(self.year, self.month, self.day)
    }
}

/// Days in `month` (1..=12) of `year`.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

fn weekday(y: i32, m: u32, d: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 2, 4, 6, 1, 4];
    let m = m.clamp(1, 12);
    let y = if m < 3 { y - 1 } else { y };
    ((y + y / 4 - y / 100 + y / 400 + T[m as usize - 1] + d as i32).rem_euclid(7)) as u32
}

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

thread_local! {
    /// per call site: the month on show, and the date it was last synced to
    static CALENDARS: RefCell<HashMap<u64, ((i32, u32), Date)>> =
        RefCell::new(HashMap::new());
}

/// A month calendar; click a day to pick it, arrows change the month shown.
pub struct DatePicker<M> {
    date: Date,
    on_change: Rc<dyn Fn(Date) -> M>,
    monday_first: bool,
}

impl<M: 'static> Widget<M> for DatePicker<M> {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let DatePicker {
            date,
            on_change,
            monday_first,
        } = self;
        let key = cx.id();
        let shown = CALENDARS.with(|c| {
            let mut c = c.borrow_mut();
            let e = c.entry(key).or_insert(((date.year, date.month), date));
            if e.1 != date {
                *e = ((date.year, date.month), date);
            }
            e.0
        });
        let (y, m) = shown;
        let go = |dm: i32| {
            let f = on_change.clone();
            move || {
                let idx = y * 12 + (m as i32 - 1) + dm;
                let (ny, nm) = (idx.div_euclid(12), idx.rem_euclid(12) as u32 + 1);
                CALENDARS.with(|c| {
                    if let Some(e) = c.borrow_mut().get_mut(&key) {
                        e.0 = (ny, nm);
                    }
                });
                f(date)
            }
        };
        let nav = |glyph: &'static str, f: Box<dyn Fn() -> M>| {
            div()
                .w(8.0)
                .h(8.0)
                .items_center()
                .justify_center()
                .rounded_full()
                .hover(|s| s.bg(t::surface_hi()))
                .child(text(glyph).text_color(t::accent()).font_semibold())
                .on_click_with(move || f())
        };
        let cell_w = 10.0;
        let size = t::small_size(cx);
        let head = div()
            .w(full())
            .items_center()
            .child(nav("‹", Box::new(go(-1))))
            .child(
                div().flex_1().items_center().justify_center().child(
                    text(format!("{} {}", MONTHS[m as usize - 1], y))
                        .font_semibold()
                        .nowrap(),
                ),
            )
            .child(nav("›", Box::new(go(1))));

        let names = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
        let mut weekdays = div().flex_row();
        for i in 0..7 {
            let n = names[(i + monday_first as usize) % 7];
            weekdays = weekdays.child(
                div().w(cell_w).items_center().justify_center().child(
                    text(n)
                        .text_size(size * 0.9)
                        .text_color_themed(t::muted(), 0.7),
                ),
            );
        }

        let first = weekday(y, m, 1);
        let offset = ((first + 7 - monday_first as u32) % 7) as usize;
        let days = days_in_month(y, m) as usize;
        let mut grid = div().flex_col().gap(0.5);
        let mut n = 0usize;
        while n < offset + days {
            let mut row = div().flex_row();
            for col in 0..7 {
                let idx = n + col;
                let cell = if idx < offset || idx >= offset + days {
                    div().w(cell_w).h(cell_w)
                } else {
                    let d = (idx - offset + 1) as u32;
                    let picked = date == Date { year: y, month: m, day: d };
                    let f = on_change.clone();
                    let mut c = div()
                        .id(d)
                        .w(cell_w)
                        .h(cell_w)
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .transition(100.0)
                        .child(text(d.to_string()).text_size(size).text_color(if picked {
                            t::color::primary_content()
                        } else {
                            t::text()
                        }));
                    c = if picked {
                        c.bg(t::accent())
                    } else {
                        c.hover(|s| s.bg(t::surface_hi()))
                    };
                    c.on_click_with(move || f(Date::new(y, m, d)))
                };
                row = row.child(cell);
            }
            grid = grid.child(row);
            n += 7;
        }
        let root = div().flex_col().gap(2.0).p(3.0).child(head).child(weekdays).child(grid);
        glass_or(root, t::radius_box().min(5.0))
    }
}

/// A calendar for `date`: `date_picker(self.date, Msg::Date)`.
#[track_caller]
pub fn date_picker<M: 'static>(
    date: Date,
    on_change: impl Fn(Date) -> M + 'static,
) -> Built<DatePicker<M>, M> {
    DatePicker {
        date,
        on_change: Rc::new(on_change),
        monday_first: false,
    }
    .build()
}

impl<M: 'static> Built<DatePicker<M>, M> {
    /// Start weeks on Monday (default Sunday).
    pub fn monday_first(self, on: bool) -> Self {
        self.set(move |w| w.monday_first = on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_math() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
        // 2026-12-11 is a Friday, 2000-01-01 a Saturday
        assert_eq!(Date::new(2026, 12, 11).weekday(), 5);
        assert_eq!(Date::new(2000, 1, 1).weekday(), 6);
        assert_eq!(Date::new(2023, 2, 31).day, 28);
    }

    #[test]
    fn ring_svg_is_cached_per_percent() {
        assert!(std::ptr::eq(ring_svg(40), ring_svg(40)));
        assert!(ring_svg(40).contains("stroke-dasharray"));
    }

    #[test]
    fn widgets_build() {
        let cx = WidgetCx::root();
        let _: Element<()> = date_picker(Date::new(2026, 12, 11), |_| ()).widget.view(&cx);
        let _: Element<()> = progress_ring::<()>(0.4).widget.view(&cx);
        let _: Element<()> = nav_bar("T").widget.view(&cx);
        let _: Element<()> = search_field(&TextField::default(), |_| ()).widget.view(&cx);
        let _: Element<()> = action_sheet("t", ()).item("a", ()).widget.view(&cx);
    }
}
