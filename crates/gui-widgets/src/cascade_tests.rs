//! The cascade as a user sees it: set once on an ancestor, the nearest setting wins, and a
//! widget written in user space gets all of it.

use crate::*;
use gui_core::{Event, Modifiers, MouseButton, Point, TextMeasure};
use gui_style::Styled;
use gui_ui::{App, Ui, ViewCx, div, rect_of, text};
use std::time::Instant;
use gui_style::{full, px};

struct Fixed;
impl TextMeasure for Fixed {
    fn measure(&mut self, s: &str, size: f32) -> (f32, f32) {
        (s.len() as f32 * size * 0.5, size)
    }
}

struct Page<F: Fn() -> gui_ui::Element<u8> + 'static>(F, Vec<u8>);
impl<F: Fn() -> gui_ui::Element<u8> + 'static> App for Page<F> {
    type Msg = u8;
    fn update(&mut self, m: u8) {
        self.1.push(m);
    }
    fn view(&self, _: &ViewCx) -> gui_ui::Element<u8> {
        (self.0)()
    }
}

fn height_of(name: &str, view: impl Fn() -> gui_ui::Element<u8> + 'static) -> f32 {
    let mut ui = Ui::new(Page(view, vec![]));
    ui.paint(400.0, 300.0, &mut Fixed, Instant::now());
    rect_of(name).unwrap_or_else(|| panic!("no {name}")).h
}

#[test]
fn density_set_on_an_ancestor_scales_the_widget() {
    let plain = height_of("b", || div().child(button("x", 1).name("b")).into());
    let big = height_of("b", || {
        div().density(2).child(button("x", 1).name("b")).into()
    });
    let small = height_of("b", || {
        div().density(-2).child(button("x", 1).name("b")).into()
    });
    assert!(small < plain && plain < big, "{small} {plain} {big}");
}

#[test]
fn sized_is_the_same_as_density() {
    let a = height_of("b", || {
        div().sized(Size::Lg).child(button("x", 1).name("b")).into()
    });
    let b = height_of("b", || {
        div()
            .density(Size::Lg.density())
            .child(button("x", 1).name("b"))
            .into()
    });
    assert_eq!(a, b);
}

#[test]
fn the_nearest_density_wins() {
    let inner_small = height_of("b", || {
        div()
            .density(2)
            .child(div().density(-2).child(button("x", 1).name("b")))
            .into()
    });
    let on_widget = height_of("b", || {
        div()
            .density(2)
            .child(button("x", 1).density(-2).name("b"))
            .into()
    });
    let small = height_of("b", || {
        div().density(-2).child(button("x", 1).name("b")).into()
    });
    assert_eq!(inner_small, small);
    assert_eq!(on_widget, small);
}

#[test]
fn an_explicit_size_on_the_widget_beats_the_cascade() {
    let h = height_of("b", || {
        div()
            .density(2)
            .child(button("x", 1).h(px(77.0)).name("b"))
            .into()
    });
    assert_eq!(h, 77.0);
}

fn click(ui: &mut Ui<impl App>, x: f32, y: f32) {
    let t = Instant::now();
    let pos = Point { x, y };
    let mods = Modifiers::default();
    ui.event_at(Event::MouseMove(pos), t);
    ui.event_at(
        Event::MouseDown {
            pos,
            button: MouseButton::Left,
            mods,
        },
        t,
    );
    ui.event_at(
        Event::MouseUp {
            pos,
            button: MouseButton::Left,
            mods,
        },
        t,
    );
}

#[test]
fn disabled_on_an_ancestor_disables_everything_below() {
    for (disabled, expect) in [(false, 1usize), (true, 0)] {
        let mut ui = Ui::new(Page(
            move || {
                div()
                    .size(full())
                    .disabled(disabled)
                    .child(button("x", 7).name("b"))
                    .into()
            },
            vec![],
        ));
        ui.paint(400.0, 300.0, &mut Fixed, Instant::now());
        let r = rect_of("b").unwrap();
        click(&mut ui, r.x + r.w / 2.0, r.y + r.h / 2.0);
        assert_eq!(ui.app.1.len(), expect, "disabled = {disabled}");
    }
}

/// A widget a user writes: reads the cascade and the theme, nothing hard-coded.
struct Chip(&'static str);
impl Widget<u8> for Chip {
    fn view(self, cx: &WidgetCx) -> gui_ui::Element<u8> {
        let spec = theme::spec(cx);
        div()
            .items_center()
            .h(spec.field_h)
            .px(spec.pad_x)
            .child(text(self.0).text_size(theme::body_size(cx)))
    }
}
fn chip(s: &'static str) -> Built<Chip, u8> {
    Chip(s).build()
}

#[test]
fn a_user_space_widget_follows_density_and_caller_overrides() {
    let plain = height_of("c", || div().child(chip("hi").name("c")).into());
    let big = height_of("c", || div().density(2).child(chip("hi").name("c")).into());
    let forced = height_of("c", || {
        div()
            .density(2)
            .child(chip("hi").h(px(50.0)).name("c"))
            .into()
    });
    assert!(big > plain, "{big} {plain}");
    assert_eq!(forced, 50.0);
}
