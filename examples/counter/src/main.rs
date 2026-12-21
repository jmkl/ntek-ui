use gui::prelude::*;

struct Counter {
    count: u32,
}

#[derive(Clone)]
enum Msg {
    Inc,
    Dec,
    Select(u32),
}

impl App for Counter {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Inc => self.count += 1,
            Msg::Dec => self.count = self.count.saturating_sub(1),
            Msg::Select(i) => self.count = i,
        }
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        div()
            .size(full())
            .flex_col()
            .p(6.0)
            .gap(4.0)
            // root handlers: ArrowUp/ArrowDown and the mouse wheel work anywhere
            .on_key_down(|k| match k.key {
                Key::Up => Some(Msg::Inc),
                Key::Down => Some(Msg::Dec),
                _ => None,
            })
            .on_wheel(|_dx, dy| match dy {
                d if d > 0.0 => Some(Msg::Inc),
                d if d < 0.0 => Some(Msg::Dec),
                _ => None,
            })
            .child(
                text(format!("Count: {}", self.count))
                    .text_size(24.0)
                    .text_color(rgb(0xe2e8f0)),
            )
            .child(
                div()
                    .flex_row()
                    .gap(2.0)
                    .child(button("-", Msg::Dec, 0x334155, 0x475569, 0x1e293b))
                    .child(button("+", Msg::Inc, 0x2563eb, 0x3b82f6, 0x1d4ed8)),
            )
            .child(div().flex_row().gap(1.0).children(
                (0..self.count.min(60)).map(|_| div().w(2.0).h(8.0).rounded(1.0).bg(rgb(0x22c55e))),
            ))
            // scroll container: wheel scrolls (smoothly); rows stay hoverable and clickable
            .child(
                div()
                    .w(64.0)
                    .h(40.0)
                    .p(1.0)
                    .gap(1.0)
                    .flex_col()
                    .rounded(2.0)
                    .bg(rgb(0x0b1220))
                    .overflow_y_scroll()
                    .children((0..40).map(row)),
            )
    }
}

fn row(i: u32) -> Element<Msg> {
    div()
        .id(i) // explicit identity: hover state follows the row, not its position
        .h(7.0)
        .px(2.0)
        .items_center()
        .rounded(1.0)
        .child(text(format!("Row {i}")).nowrap().text_color(rgb(0xcbd5e1)))
        .hover(|s| s.bg(rgb(0x1e293b)))
        .transition(100.0)
        .on_click_with(move || Msg::Select(i))
}

/// Click, Enter/Space when focused, Tab to reach it; hover/active/focus layers fade over 120ms.
fn button(label: &str, msg: Msg, base: u32, hover: u32, active: u32) -> Element<Msg> {
    div()
        .w(16.0)
        .h(10.0)
        .items_center()
        .justify_center()
        .child(text(label).nowrap().text_size(20.0))
        .rounded(2.0)
        .bg(rgb(base))
        .hover(move |s| s.bg(rgb(hover)))
        .active(move |s| s.bg(rgb(active)))
        .focus(|s| s.border(2.0).border_color(rgb(0x93c5fd)))
        .transition(120.0)
        .on_click(msg)
}

fn main() {
    run("counter", (640, 400), Counter { count: 0 }).expect("window");
}
