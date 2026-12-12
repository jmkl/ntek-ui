//! Glass over the desktop: the whole window is a pane of frosted, bending glass over whatever is behind it.
//! Move the window over something colourful. Drag the top strip to move it; Esc closes.

use gui::prelude::*;
use gui::widgets::{self as w};

struct Demo {
    tab: usize,
    look: GlassParams,
    dark: bool,
}

#[derive(Clone)]
enum Msg {
    Tab(usize),
    Param(u8, f32),
    Theme,
    Close,
}

use gui::GlassParams;

const TABS: [&str; 4] = ["Photos", "Albums", "Shared", "Search"];
const TAB_W: f32 = 26.0; // scale units

impl App for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Tab(i) => self.tab = i,
            Msg::Param(which, v) => match which {
                0 => self.look.frost = v,
                1 => self.look.tint = v,
                2 => self.look.refraction = v,
                _ => self.look.saturation = v,
            },
            Msg::Theme => self.dark = !self.dark,
            Msg::Close => window().quit(),
        }
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        // text colour follows how bright it is behind the glass (measured by the renderer, a couple of frames late)
        let bright = gui::ui::backdrop_luma("main").unwrap_or(0.3);
        let ink = if self.dark && bright < 0.75 {
            Color::WHITE
        } else {
            rgb(0x0f172a)
        };
        let soft = ink.with_alpha(0.65);
        let glass = Glass::pane()
            .params(self.look)
            .dark(self.dark)
            .desktop()
            // the window is the glass: Windows rounds the corners itself
            .fill_window();

        let mut tabs = div().p(1.0).rounded(8.0).child(
            // a clear lens over the desktop picture, under the selected tab
            div()
                .absolute()
                .top(1.0)
                .left(1.0 + self.tab as f32 * TAB_W)
                .w(TAB_W)
                .h(9.0)
                .rounded(4.5)
                .glass_with(Glass::lens().params(self.look).dark(self.dark).desktop())
                .layout_transition(380.0)
                .ease(Easing::spring(0.35)),
        );
        for (i, n) in TABS.iter().enumerate() {
            tabs = tabs.child(
                div()
                    .w(TAB_W)
                    .h(9.0)
                    .items_center()
                    .justify_center()
                    .on_click(Msg::Tab(i))
                    .child(text(*n).text_color(ink)),
            );
        }

        let slider = |label: &str, which: u8, v: f32| {
            div()
                .flex_row()
                .items_center()
                .gap(3.0)
                .child(text(label.to_string()).text_color(soft).w(18.0))
                .child(
                    div()
                        .w(70.0)
                        .child(w::slider(v / 100.0, move |x, _| Msg::Param(which, x * 100.0))),
                )
        };

        div()
            .size_full()
            .glass_with(glass)
            .name("main")
            .flex_col()
            .on_key_down(|k| (k.key == Key::Escape).then_some(Msg::Close))
            .child(
                // the drag strip
                div()
                    .w_full()
                    .h(10.0)
                    .px(4.0)
                    .items_center()
                    .flex_row()
                    .window_drag()
                    .child(text("hyperglass").text_color(soft))
                    .child(div().flex_grow(1.0))
                    .child(
                        div()
                            .px(3.0)
                            .py(1.0)
                            .rounded(3.0)
                            .on_click(Msg::Theme)
                            .child(text(if self.dark { "Dark" } else { "Light" }).text_color(ink)),
                    ),
            )
            .child(
                div()
                    .flex_col()
                    .p(6.0)
                    .gap(5.0)
                    .child(
                        text("Glass over the desktop")
                            .text_size(28.0)
                            .text_color(ink),
                    )
                    .child(text("Move the window over something colourful.").text_color(soft))
                    .child(tabs)
                    .child(slider("Frost", 0, self.look.frost))
                    .child(slider("Tint", 1, self.look.tint))
                    .child(slider("Refraction", 2, self.look.refraction))
                    .child(slider("Saturation", 3, self.look.saturation))
                    .child(text(format!("behind the glass: {bright:.2}")).text_color(soft)),
            )
    }
}

fn main() {
    run_with(
        "hyperglass",
        (760, 520),
        WindowOptions {
            frameless: true,
            desktop_glass: true,
            dark_mode: true,
            ..WindowOptions::default()
        },
        Demo {
            tab: 0,
            look: GlassParams::DEFAULT,
            dark: true,
        },
    )
    .expect("window");
}
