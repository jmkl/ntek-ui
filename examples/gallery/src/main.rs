//! Widget + layout + responsive gallery. Resize the window across 640 / 768 / 1024 / 1280 px
//! and watch the navigation, grids and column counts change (the view is rebuilt on resize).

use gui::prelude::*;
use gui::widgets::{self as w, ButtonKind, TextField, theme as t};

// ------------------------------------------------------------------- state

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Layout,
    Controls,
    Inputs,
    Display,
    Navigation,
    Data,
    Overlays,
    Styling,
    Themes,
    Icons,
    Window,
    Web,
    Responsive,
}

impl Page {
    const ALL: [Page; 13] = [
        Page::Layout,
        Page::Controls,
        Page::Inputs,
        Page::Display,
        Page::Navigation,
        Page::Data,
        Page::Overlays,
        Page::Styling,
        Page::Themes,
        Page::Icons,
        Page::Window,
        Page::Web,
        Page::Responsive,
    ];
    fn name(self) -> &'static str {
        match self {
            Page::Layout => "Layout",
            Page::Controls => "Controls",
            Page::Inputs => "Inputs",
            Page::Display => "Display",
            Page::Navigation => "Navigation",
            Page::Data => "Data",
            Page::Overlays => "Overlays",
            Page::Styling => "Styling",
            Page::Icons => "Icons",
            Page::Themes => "Themes",
            Page::Window => "Window",
            Page::Web => "Web",
            Page::Responsive => "Responsive",
        }
    }
}

#[derive(Clone)]
enum Msg {
    Go(Page),
    Check(usize, bool),
    Radio(usize),
    Toggle(bool),
    Level(i32),
    Volume(f32),
    SelectToggle,
    SelectPick(usize),
    MenuToggle,
    MenuPick(&'static str),
    Dialog(bool),
    Tab(usize),
    Accordion(usize),
    Tree(usize),
    Pick(usize),
    Clicked,
    Name(TextField),
    Search(TextField),
    Bio(TextField),
    Submit,
    Site(usize),
    Theme,
    UseTheme(String),
    Panel,
    Fade(f32),
    Win(WinAct),
}

#[derive(Clone, Copy)]
enum WinAct {
    Size(f32, f32),
    Nudge,
    Center,
    Topmost(bool),
    Backdrop(gui::core::Backdrop),
    Title,
    Minimize,
    Maximize,
    Restore,
    Close,
    Refresh,
}

/// (id, depth, label, is_branch) in display order.
const TREE: &[(usize, usize, &str, bool)] = &[
    (0, 0, "src", true),
    (1, 1, "main.rs", false),
    (2, 1, "lib.rs", false),
    (3, 1, "ui", true),
    (4, 2, "ui.rs", false),
    (5, 2, "element.rs", false),
    (6, 0, "Cargo.toml", false),
    (7, 0, "README.md", false),
];

struct Gallery {
    page: Page,
    checks: [bool; 3],
    radio: usize,
    toggle: bool,
    /// the show/hide animation demo on the Icons page
    panel: bool,
    level: i32,
    volume: f32,
    select_open: bool,
    select: usize,
    menu_open: bool,
    dialog_open: bool,
    last_action: String,
    clicks: u32,
    tab: usize,
    open: [bool; 3],
    tree_open: [bool; 8],
    tree_sel: usize,
    picked: Option<usize>,
    name: TextField,
    search: TextField,
    bio: TextField,
    submitted: String,
    site: usize,
    fade: f32,
    title_n: u32,
    img: gui::core::Image,
}

/// A procedural 96x64 RGBA picture: a diagonal color ramp inside a soft-edged ellipse,
/// transparent outside it (exercises alpha, fit modes and tinting without a file).
fn demo_image() -> gui::core::Image {
    let (w, h) = (96u32, 64u32);
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / (w - 1) as f32, y as f32 / (h - 1) as f32);
            let (dx, dy) = ((fx - 0.5) * 2.0, (fy - 0.5) * 2.0);
            let r = (dx * dx + dy * dy).sqrt();
            let a = ((1.0 - r) * 6.0).clamp(0.0, 1.0);
            px.extend_from_slice(&[
                (255.0 * fx) as u8,
                (200.0 * (1.0 - fy) + 40.0) as u8,
                (255.0 * (1.0 - fx)) as u8,
                (255.0 * a) as u8,
            ]);
        }
    }
    gui::core::Image::from_rgba(w, h, px).expect("valid size")
}

impl Gallery {
    fn new() -> Self {
        Self {
            page: Page::Layout,
            checks: [true, false, false],
            radio: 0,
            toggle: true,
            panel: true,
            level: 4,
            volume: 0.35,
            select_open: false,
            select: 1,
            menu_open: false,
            dialog_open: false,
            last_action: "none yet".into(),
            clicks: 0,
            tab: 0,
            open: [true, false, false],
            tree_open: [true, false, true, false, false, false, false, false],
            tree_sel: 1,
            picked: Some(2),
            name: TextField::new(""),
            search: TextField::new(""),
            bio: TextField::new(
                "The quick brown fox jumps over the lazy dog.\nSecond paragraph: select with the mouse, double click a word, triple click a line.",
            ),
            submitted: "nothing yet".into(),
            site: 0,
            fade: 0.6,
            title_n: 0,
            img: demo_image(),
        }
    }
}

impl App for Gallery {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Go(p) => self.page = p,
            Msg::Check(i, v) => self.checks[i] = v,
            Msg::Radio(i) => self.radio = i,
            Msg::Toggle(v) => self.toggle = v,
            Msg::Level(d) => self.level = (self.level + d).clamp(0, 10),
            Msg::Volume(v) => self.volume = v,
            Msg::SelectToggle => self.select_open = !self.select_open,
            Msg::SelectPick(i) => {
                self.select = i;
                self.select_open = false;
            }
            Msg::MenuToggle => self.menu_open = !self.menu_open,
            Msg::MenuPick(a) => {
                self.last_action = a.to_string();
                self.menu_open = false;
            }
            Msg::Dialog(open) => self.dialog_open = open,
            Msg::Tab(i) => self.tab = i,
            Msg::Accordion(i) => self.open[i] = !self.open[i],
            Msg::Tree(id) => {
                self.tree_sel = id;
                self.tree_open[id] = !self.tree_open[id];
            }
            Msg::Pick(i) => self.picked = Some(i),
            Msg::Clicked => self.clicks += 1,
            Msg::Name(f) => self.name = f,
            Msg::Search(f) => self.search = f,
            Msg::Bio(f) => self.bio = f,
            Msg::Site(i) => self.site = i,
            Msg::Theme => t::toggle(),
            Msg::Panel => self.panel = !self.panel,
            Msg::UseTheme(name) => {
                t::apply(&name);
            }
            Msg::Win(a) => {
                let win = gui::core::window();
                match a {
                    WinAct::Size(w, h) => win.set_size(w, h),
                    WinAct::Nudge => {
                        let (x, y) = win.position();
                        win.set_position(x + 40.0, y + 40.0);
                    }
                    WinAct::Center => win.center(),
                    WinAct::Topmost(on) => win.set_topmost(on),
                    WinAct::Backdrop(b) => {
                        win.set_backdrop(b);
                    }
                    WinAct::Title => {
                        self.title_n += 1;
                        win.set_title(&format!("gui gallery #{}", self.title_n));
                    }
                    WinAct::Minimize => win.minimize(),
                    WinAct::Maximize => win.maximize(),
                    WinAct::Restore => win.restore(),
                    WinAct::Close => win.close(),
                    WinAct::Refresh => {}
                }
            }
            Msg::Fade(v) => self.fade = v,
            Msg::Submit => self.submitted = self.name.text().to_string(),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let wide = cx.at_least(Breakpoint::Md);
        let pad = if wide { 6.0 } else { 3.0 };

        let content = div()
            .flex_1()
            .min_w(0.0)
            .min_h(0.0)
            .overflow_y_scroll()
            .flex_col()
            .gap(4.0)
            .p(pad)
            .child(match self.page {
                Page::Layout => self.layout_page(),
                Page::Controls => self.controls_page(),
                Page::Inputs => self.inputs_page(cx),
                Page::Styling => self.styling_page(),
                Page::Icons => self.icons_page(),
                Page::Themes => self.themes_page(),
                Page::Window => self.window_page(),
                Page::Web => self.web_page(),
                Page::Display => self.display_page(),
                Page::Navigation => self.navigation_page(),
                Page::Data => self.data_page(),
                Page::Overlays => self.overlays_page(),
                Page::Responsive => self.responsive_page(cx),
            });

        // wide: sidebar. narrow: horizontally scrolling tab strip on top.
        let body = if wide {
            div()
                .flex_1()
                .min_h(0.0)
                .flex_row()
                .child(
                    div()
                        .w(44.0)
                        .flex_col()
                        .gap(1.0)
                        .p(2.0)
                        .bg(t::surface_lo())
                        .children(Page::ALL.iter().map(|p| self.nav_item(*p))),
                )
                .child(content)
        } else {
            div()
                .flex_1()
                .min_h(0.0)
                .flex_col()
                .child(
                    div()
                        .h(12.0)
                        .flex_row()
                        .items_center()
                        .gap(1.0)
                        .px(2.0)
                        .bg(t::surface_lo())
                        .overflow_x_scroll()
                        .children(Page::ALL.iter().map(|p| self.nav_item(*p))),
                )
                .child(content)
        };

        div()
            .size_full()
            .flex_col()
            // a system backdrop (Window page) shows through a transparent root
            .bg(if gui::core::window().is_translucent() {
                Color::TRANSPARENT
            } else {
                t::bg()
            })
            .overlay_if(self.dialog_open, || {
                w::dialog(
                    "Delete project?",
                    w::muted("This cannot be undone. Esc or a click outside cancels."),
                    vec![
                        w::button_kind(ButtonKind::Secondary, "Cancel", Msg::Dialog(false), false),
                        w::button_kind(ButtonKind::Danger, "Delete", Msg::Dialog(false), false),
                    ],
                    Msg::Dialog(false),
                )
            })
            .child(w::titlebar(
                "gui gallery",
                cx,
                vec![
                    w::button_kind(
                        ButtonKind::Secondary,
                        if t::current() == t::Theme::Dark {
                            "Light"
                        } else {
                            "Dark"
                        },
                        Msg::Theme,
                        false,
                    ),
                    w::muted(format!("{} x {} px", cx.width as i32, cx.height as i32)),
                    w::badge(format!("{:?}", cx.breakpoint()), t::accent()),
                ],
            ))
            .child(body)
    }
}

// --------------------------------------------------------------- chrome

impl Gallery {
    fn nav_item(&self, p: Page) -> Element<Msg> {
        let sel = self.page == p;
        div()
            .id(p as usize)
            .h(9.0)
            .px(3.0)
            .items_center()
            .rounded(1.5)
            .bg(if sel {
                t::accent().with_alpha(0.28)
            } else {
                Color::TRANSPARENT
            })
            .hover(|s| s.bg(t::surface_hi()))
            .focus(|s| s.border(2.0).border_color(t::focus()))
            .transition(120.0)
            .child(
                text(p.name())
                    .nowrap()
                    .text_color(if sel { t::text() } else { t::muted() }),
            )
            .on_click(Msg::Go(p))
    }
}

/// Titled card with a one-line description.
fn section(title: &str, desc: &str, body: Element<Msg>) -> Element<Msg> {
    w::card(
        title.to_string(),
        div()
            .flex_col()
            .gap(3.0)
            .child(w::muted(desc.to_string()))
            .child(body),
    )
}

fn tile(label: &str, color: Color) -> Element<Msg> {
    div()
        .h(8.0)
        .px(3.0)
        .items_center()
        .justify_center()
        .rounded(1.5)
        .bg(color)
        .child(
            text(label.to_string())
                .nowrap()
                .text_size(13.0)
                .text_color(Color::WHITE),
        )
}

fn frame(el: Element<Msg>) -> Element<Msg> {
    el.p(2.0)
        .rounded(2.0)
        .bg(t::surface_deep())
        .border(1.0)
        .border_color(t::border())
}

fn captioned(caption: &str, el: Element<Msg>) -> Element<Msg> {
    div()
        .flex_col()
        .gap(1.0)
        .child(w::muted(caption.to_string()))
        .child(el)
}

fn palette() -> [Color; 5] {
    [
        t::accent(),
        t::success(),
        t::warning(),
        t::danger(),
        t::accent_lo(),
    ]
}

// --------------------------------------------------------------- pages

impl Gallery {
    fn layout_page(&self) -> Element<Msg> {
        let three = |kind: u8| -> Element<Msg> {
            let base = if kind == 0 {
                div().flex_row()
            } else {
                div().flex_col()
            };
            frame(
                base.gap(2.0)
                    .child(tile("A", palette()[0]))
                    .child(tile("B", palette()[1]))
                    .child(tile("C", palette()[2])),
            )
        };
        let direction = div()
            .flex_row()
            .gap(4.0)
            .child(captioned("flex_row", three(0)))
            .child(captioned("flex_col", three(1)));

        let row = |j: u8| -> Element<Msg> {
            let r = frame(div().w_full().flex_row())
                .child(tile("A", palette()[0]))
                .child(tile("B", palette()[1]))
                .child(tile("C", palette()[2]));
            match j {
                0 => r,
                1 => r.justify_center(),
                2 => r.justify_end(),
                _ => r.justify_between(),
            }
        };
        let justify = div()
            .flex_col()
            .gap(2.0)
            .child(captioned("start (default)", row(0)))
            .child(captioned("justify_center", row(1)))
            .child(captioned("justify_end", row(2)))
            .child(captioned("justify_between", row(3)));

        let align = |name: &str, f: fn(Element<Msg>) -> Element<Msg>| {
            captioned(
                name,
                frame(f(div().h(24.0).flex_row().gap(2.0)))
                    .child(tile("short", palette()[0]))
                    .child(tile("tall", palette()[1]).h(14.0))
                    .child(tile("mid", palette()[2]).h(10.0)),
            )
        };
        let aligns = div()
            .flex_row()
            .flex_wrap()
            .gap(4.0)
            .child(align("items_start", |e| e.items_start()))
            .child(align("items_center", |e| e.items_center()))
            .child(align("items_end", |e| e.items_end()));

        let grow = frame(
            div()
                .w_full()
                .flex_row()
                .gap(2.0)
                .child(tile("fixed w(20)", palette()[3]).w(20.0))
                .child(tile("grow 1", palette()[0]).flex_grow(1.0).basis(0.0))
                .child(tile("grow 2", palette()[1]).flex_grow(2.0).basis(0.0)),
        );

        let wrap = frame(
            div()
                .w_full()
                .flex_row()
                .flex_wrap()
                .gap(2.0)
                .children((0..14).map(|i| tile(&format!("tag {i}"), palette()[i % 5]).id(i))),
        );

        let overlay = frame(
            div()
                .w_full()
                .h(20.0)
                .child(tile("content", t::surface_hi()).w_full().h_full())
                .child(
                    div()
                        .absolute()
                        .top(2.0)
                        .right(2.0)
                        .child(w::badge("absolute top/right", t::danger())),
                ),
        );

        let limits = frame(
            div()
                .w_full()
                .flex_col()
                .gap(2.0)
                .child(tile("max_w(60)", palette()[0]).max_w(60.0))
                .child(
                    tile("min_w(50) + margin ml(6)", palette()[1])
                        .min_w(50.0)
                        .ml(6.0),
                )
                .child(tile("w_frac(0.5)", palette()[2]).w_frac(0.5)),
        );

        let strip = frame(
            div()
                .w_full()
                .flex_row()
                .gap(2.0)
                .overflow_x_scroll()
                .children(
                    (0..16).map(|i| tile(&format!("card {i}"), palette()[i % 5]).w(26.0).id(i)),
                ),
        );
        let vscroll = frame(
            div()
                .w_full()
                .h(30.0)
                .flex_col()
                .gap(1.0)
                .overflow_y_scroll()
                .children((0..24).map(|i| {
                    div()
                        .id(i)
                        .h(7.0)
                        .px(2.0)
                        .items_center()
                        .rounded(1.0)
                        .bg(t::surface())
                        .child(w::label(format!("scroll row {i}")))
                })),
        );

        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Layout"))
            .child(section(
                "Direction",
                "flex_row / flex_col with gap.",
                direction,
            ))
            .child(section("Justify", "Main-axis distribution.", justify))
            .child(section("Align", "Cross-axis alignment.", aligns))
            .child(section(
                "Grow",
                "Fixed + proportional children (basis 0 + grow).",
                grow,
            ))
            .child(section("Wrap", "flex_wrap flows onto new lines.", wrap))
            .child(section(
                "Absolute",
                "Positioned against the parent box.",
                overlay,
            ))
            .child(section(
                "Limits",
                "min/max sizes, margin, fractions.",
                limits,
            ))
            .child(section(
                "Scroll",
                "Horizontal strip (wheel maps to x) and vertical list.",
                div().flex_col().gap(3.0).child(strip).child(vscroll),
            ))
    }

    fn controls_page(&self) -> Element<Msg> {
        let buttons = div()
            .flex_row()
            .flex_wrap()
            .gap(3.0)
            .child(button(ButtonKind::Primary, "Primary", false))
            .child(button(ButtonKind::Secondary, "Secondary", false))
            .child(button(ButtonKind::Ghost, "Ghost", false))
            .child(button(ButtonKind::Danger, "Danger", false))
            .child(button(ButtonKind::Primary, "Disabled", true))
            .child(w::muted(format!("clicks: {}", self.clicks)));

        let checks = div().flex_col().children(
            ["Notifications", "Auto-save", "Dark mode"]
                .iter()
                .enumerate()
                .map(|(i, l)| w::checkbox(*l, self.checks[i], move |v| Msg::Check(i, v)).id(i)),
        );
        let radios = div().flex_col().children(
            ["Small", "Medium", "Large"]
                .iter()
                .enumerate()
                .map(|(i, l)| w::radio(*l, self.radio == i, Msg::Radio(i)).id(i)),
        );
        let toggles = w::toggle("Enable feature", self.toggle, Msg::Toggle);

        let level = div()
            .flex_col()
            .gap(3.0)
            .child(w::progress(self.level as f32 / 10.0, t::accent()))
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .gap(3.0)
                    .child(w::button_kind(
                        ButtonKind::Secondary,
                        "-",
                        Msg::Level(-1),
                        false,
                    ))
                    .child(w::button_kind(
                        ButtonKind::Secondary,
                        "+",
                        Msg::Level(1),
                        false,
                    ))
                    .child(w::muted(format!("{} / 10", self.level))),
            );

        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Controls"))
            .child(section(
                "Buttons",
                "Hover, press, focus ring (Tab), disabled.",
                buttons,
            ))
            .child(section(
                "Selection",
                "Checkbox, radio, toggle. Space/Enter activate the focused one.",
                div()
                    .flex_row()
                    .flex_wrap()
                    .gap(8.0)
                    .child(checks)
                    .child(radios)
                    .child(toggles),
            ))
            .child(section(
                "Progress",
                "Display-only bar with +/- buttons.",
                level,
            ))
            .child(section(
                "Slider",
                "Drag (even outside the window), click, or Left/Right/Home/End. Esc while dragging is a no-op.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(w::slider(self.volume, Msg::Volume))
                    .child(w::muted(format!("volume {:.0}%", self.volume * 100.0))),
            ))
    }

    fn styling_page(&self) -> Element<Msg> {
        let swatch = |label: &str| {
            div()
                .w(30.0)
                .h(18.0)
                .items_center()
                .justify_center()
                .rounded(2.0)
                .bg(t::surface())
                .child(w::muted(label.to_string()))
        };
        let shadows = div()
            .flex_row()
            .flex_wrap()
            .gap(6.0)
            .p(4.0)
            .child(swatch("sm").shadow_sm())
            .child(swatch("md").shadow_md())
            .child(swatch("lg").shadow_lg())
            .child(
                swatch("hover me")
                    .shadow(0.0, 1.0, 4.0, t::shadow())
                    .hover(|s| s.shadow(0.0, 10.0, 24.0, t::shadow()))
                    .transition(160.0),
            )
            .child(
                swatch("spread")
                    .shadow(0.0, 0.0, 10.0, t::accent().with_alpha(0.8))
                    .shadow_spread(3.0),
            );

        let grad = |label: &str| {
            div()
                .w(30.0)
                .h(18.0)
                .items_center()
                .justify_center()
                .rounded(2.0)
                .child(text(label.to_string()).nowrap().text_color(Color::WHITE))
        };
        let gradients = div()
            .flex_row()
            .flex_wrap()
            .gap(4.0)
            .child(grad("vertical").gradient_y(t::accent_hi(), t::accent_lo()))
            .child(grad("horizontal").gradient_x(t::success(), t::accent()))
            .child(grad("135°").gradient(t::warning(), t::danger(), 135.0))
            .child(
                grad("to transparent")
                    .gradient_x(t::accent(), t::accent().with_alpha(0.0))
                    .border(1.0)
                    .border_color(t::accent()),
            )
            .child(
                div()
                    .h(10.0)
                    .px(5.0)
                    .items_center()
                    .rounded_full()
                    .gradient_y(t::accent_hi(), t::accent_lo())
                    .shadow(0.0, 3.0, 8.0, t::accent().with_alpha(0.45))
                    .hover(|s| s.gradient_y(t::accent(), t::accent_lo()))
                    .active(|s| s.opacity(0.85))
                    .transition(120.0)
                    .child(text("Pill button").nowrap().text_color(Color::WHITE))
                    .on_click(Msg::Clicked),
            );

        let stripes = div()
            .flex_row()
            .h(12.0)
            .rounded(2.0)
            .overflow_hidden()
            .children((0..12).map(|i| {
                div()
                    .flex_1()
                    .bg(if i % 2 == 0 {
                        t::surface_hi()
                    } else {
                        t::surface_hover()
                    })
                    .id(i)
            }));
        let fading = div()
            .flex_row()
            .gap(3.0)
            .opacity(self.fade)
            .child(tile("opacity", t::accent()))
            .child(tile("applies to", t::success()))
            .child(tile("the subtree", t::danger()));
        let opacity = div()
            .flex_col()
            .gap(2.0)
            .child(div().flex_col().gap(2.0).child(stripes).child(fading))
            .child(captioned(
                &format!("opacity {:.2}", self.fade),
                div().w(60.0).child(w::slider(self.fade, Msg::Fade)),
            ));

        let front = self.picked.unwrap_or(0).min(2);
        let card = |i: usize, label: &str, color: Color| {
            div()
                .id(i)
                .absolute()
                .left(i as f32 * 14.0)
                .top(i as f32 * 5.0)
                .w(36.0)
                .h(22.0)
                .rounded(2.0)
                .bg(color)
                .shadow_md()
                .z_index(if i == front { 10 } else { i as i32 })
                .p(2.0)
                .child(text(label.to_string()).text_color(Color::WHITE))
                .on_click(Msg::Pick(i))
        };
        let stack = div()
            .w(80.0)
            .h(36.0)
            .child(card(0, "first", t::accent()))
            .child(card(1, "second", t::success()))
            .child(card(2, "third", t::danger()));

        let pic = |fit: gui::core::ImageFit, label: &str| {
            captioned(
                label,
                gui::ui::image(self.img.clone())
                    .w_px(110.0)
                    .h_px(80.0)
                    .rounded(3.0)
                    .bg(t::surface_deep())
                    .border(1.0)
                    .border_color(t::border())
                    .overflow_hidden()
                    .image_fit(fit),
            )
        };
        use gui::core::ImageFit as F;
        let images = div()
            .flex_row()
            .flex_wrap()
            .gap(4.0)
            .child(pic(F::Fill, "Fill"))
            .child(pic(F::Contain, "Contain"))
            .child(pic(F::Cover, "Cover (cropped)"))
            .child(captioned(
                "Tinted + rounded",
                gui::ui::image(self.img.clone())
                    .w_px(110.0)
                    .h_px(80.0)
                    .rounded_full()
                    .image_fit(F::Cover)
                    .image_tint(t::accent_hi()),
            ));

        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Styling & rendering"))
            .child(w::muted(
                "Shadows, gradients, opacity, z-index and images, plus the light/dark switch \
                 in the title bar. Opacity here multiplies each shape's alpha, so overlapping \
                 children inside a faded group show through each other.",
            ))
            .child(section("Shadows", "Soft SDF shadows with offset, blur and spread; they animate with .transition().", shadows))
            .child(section("Gradients", "Two-stop linear gradients at any CSS angle, rounded and bordered; they tween on hover.", gradients))
            .child(section("Opacity", "Fades a whole subtree; fully transparent subtrees are skipped.", opacity))
            .child(section("Z-index", "Click a card to bring it to the front (paint and hit-test order agree).", stack))
            .child(section("Images", "RGBA textures with fit modes, tint and rounded corners. PNG files: Image::from_png(bytes).", images))
    }

    fn themes_page(&self) -> Element<Msg> {
        use t::{ColorName, color};
        let current = t::current_name();
        let picker = div()
            .flex_row()
            .flex_wrap()
            .gap(2.0)
            .children(t::names().into_iter().map(|n| {
                let kind = if n == current {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                w::button_kind(kind, n.clone(), Msg::UseTheme(n), false)
            }));
        // every DaisyUI color on its own swatch, labeled in its -content color
        let swatch = |n: ColorName| {
            let bg = n.color();
            // `-content` colors sit on their base color; show them on that base
            let (fill, fg) = match n {
                ColorName::PrimaryContent
                | ColorName::SecondaryContent
                | ColorName::AccentContent
                | ColorName::NeutralContent
                | ColorName::InfoContent
                | ColorName::SuccessContent
                | ColorName::WarningContent
                | ColorName::ErrorContent => (
                    ColorName::ALL[ColorName::ALL.iter().position(|&c| c == n).unwrap() - 1]
                        .color(),
                    bg,
                ),
                ColorName::BaseContent => (color::base_100(), bg),
                _ => (bg, n.content().color()),
            };
            div()
                .w(30.0)
                .h(14.0)
                .rounded(t::radius_box())
                .bg(fill)
                .border(1.0)
                .border_color(t::border())
                .items_center()
                .justify_center()
                .child(text(n.name()).nowrap().text_size(12.0).text_color(fg))
        };
        let tonal = |label: &str, n: ColorName| {
            w::button_kind(
                ButtonKind::Tonal(n),
                label.to_string(),
                Msg::Go(Page::Themes),
                false,
            )
        };
        let m = t::current_def().metrics;
        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Themes"))
            .child(w::muted(
                "A theme is the 20 DaisyUI colors plus corner radii and control size. Switch with \
                 theme::apply(name); define your own with theme::define(ThemeDef { .. }).",
            ))
            .child(section(
                "Themes",
                "dark, light, ocean, sand are built in; \"brand\" is defined in main()",
                picker,
            ))
            .child(section(
                "Color names",
                "theme::color::primary(), ColorName::parse(\"base-100\"), color_named(\"error-content\")",
                div()
                    .flex_row()
                    .flex_wrap()
                    .gap(2.0)
                    .children(ColorName::ALL.into_iter().map(swatch)),
            ))
            .child(section(
                "Buttons by color name",
                "ButtonKind::Tonal(ColorName::Accent) picks the fill and its -content text color",
                div()
                    .flex_row()
                    .flex_wrap()
                    .gap(2.0)
                    .child(tonal("secondary", ColorName::Secondary))
                    .child(tonal("accent", ColorName::Accent))
                    .child(tonal("neutral", ColorName::Neutral))
                    .child(tonal("info", ColorName::Info))
                    .child(tonal("success", ColorName::Success))
                    .child(tonal("warning", ColorName::Warning))
                    .child(w::button_kind(ButtonKind::Danger, "error", Msg::Go(Page::Themes), false)),
            ))
            .child(section(
                "Metrics and classes",
                "radius_box / radius_field / radius_selector, field_h; theme::define_class + .apply(&class)",
                div()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(3.0)
                    .child(w::muted(format!(
                        "box {:.1}  field {:.1}  selector {:.1}  field_h {:.1}",
                        m.radius_box, m.radius_field, m.radius_selector, m.field_h
                    )))
                    .child(
                        div()
                            .apply(&t::class("chip"))
                            .child(text("class \"chip\"").nowrap().text_color(color::accent_content())),
                    ),
            ))
    }

    fn icons_page(&self) -> Element<Msg> {
        use gui::Icon;
        macro_rules! ico {
            ($n:literal) => {
                gui::icon_svg(include_str!(concat!("../assets/icons/", $n, ".svg")))
            };
        }
        let names: [(&str, Icon); 12] = [
            ("house", ico!("house")),
            ("ellipsis", ico!("ellipsis")),
            ("folder-plus", ico!("folder-plus")),
            ("image-plus", ico!("image-plus")),
            ("link-2", ico!("link-2")),
            ("pipette", ico!("pipette")),
            ("redo-2", ico!("redo-2")),
            ("triangle-alert", ico!("triangle-alert")),
            ("type", ico!("type")),
            ("arrow-left-right", ico!("arrow-left-right")),
            ("circle-dashed", ico!("circle-dashed")),
            ("history-brush", ico!("history-brush")),
        ];
        let cell = |(name, ic): &(&str, Icon)| {
            div()
                .w(24.0)
                .flex_col()
                .items_center()
                .gap(2.0)
                .child(gui::ui::icon(ic.clone()).size(8.0).text_color(t::text()))
                .child(w::muted(name.to_string()))
        };
        let [home, _, folder, image, _, pipette, redo, alert, ..] = names.clone();
        let row = || div().flex_row().flex_wrap().items_center().gap(3.0);
        let palette = [t::accent(), t::danger(), rgb(0x22c55e), rgb(0xf59e0b)];
        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Icons"))
            .child(w::muted(
                "SVG icons are parsed once, rasterized as an alpha mask and tinted by the text \
                 color, so they follow themes, hover states and animations. Lucide set, ISC license.",
            ))
            .child(section(
                "Icon set",
                "gui::icon_svg(include_str!(\"house.svg\")) -> Icon; gui::ui::icon(icon).size(8.0)",
                div().flex_row().flex_wrap().gap(4.0).children(names.iter().map(cell)),
            ))
            .child(section(
                "Colors and sizes",
                ".text_color(..) / .icon_color(..); .size(n) resizes (rasterized crisp at any size)",
                row()
                    .children(palette.iter().map(|&c| {
                        gui::ui::icon(home.1.clone()).size(8.0).icon_color(c)
                    }))
                    .child(gui::ui::icon(home.1.clone()).size(4.0).text_color(t::text()))
                    .child(gui::ui::icon(home.1.clone()).size(6.0).text_color(t::text()))
                    .child(gui::ui::icon(home.1.clone()).size(12.0).text_color(t::text()))
                    .child(gui::ui::icon(redo.1.clone()).size(8.0).icon_rotate(90.0).text_color(t::text())),
            ))
            .child(section(
                "Buttons",
                "icon_button / icon_label_button: the icon recolors with hover, press and disabled",
                row()
                    .child(w::icon_button(ButtonKind::Primary, home.1.clone(), Msg::Go(Page::Icons), false))
                    .child(w::icon_button(ButtonKind::Secondary, pipette.1.clone(), Msg::Go(Page::Icons), false))
                    .child(w::icon_button(ButtonKind::Ghost, alert.1.clone(), Msg::Go(Page::Icons), false))
                    .child(w::icon_button(ButtonKind::Danger, alert.1.clone(), Msg::Go(Page::Icons), false))
                    .child(w::icon_button(ButtonKind::Secondary, home.1.clone(), Msg::Go(Page::Icons), true))
                    .child(w::icon_label_button(ButtonKind::Primary, folder.1.clone(), "New folder", Msg::Go(Page::Icons), false))
                    .child(w::icon_label_button(ButtonKind::Secondary, image.1.clone(), "Add image", Msg::Go(Page::Icons), false)),
            ))
            .child(section(
                "Animation",
                ".animate(Animation::spin(ms) | pulse | blink | fade_in | custom keyframes)",
                row()
                    .child(w::spinner().size(8.0))
                    .child(gui::ui::icon(names[10].1.clone()).size(8.0).text_color(t::text()).animate(Animation::spin(3000.0)))
                    .child(gui::ui::icon(alert.1.clone()).size(8.0).text_color(t::danger()).animate(Animation::pulse(900.0)))
                    .child(
                        div()
                            .size(10.0)
                            .rounded(2.0)
                            .animate(
                                Animation::new(1600.0)
                                    .repeat(Repeat::PingPong)
                                    .from(|k| k.bg(t::accent()))
                                    .to(|k| k.bg(rgb(0xf43f5e))),
                            ),
                    )
                    .child(
                        w::muted("fade in once".to_string())
                            .animate(Animation::fade_in(1200.0)),
                    ),
            ))
            .child(section(
                "Show and hide",
                ".enter(slide_in(..)) plays when an element appears, .exit(slide_out(..)) after the view stops returning it",
                div()
                    .flex_col()
                    .gap(3.0)
                    .child(
                        div().flex_row().child(w::button_kind(
                            ButtonKind::Secondary,
                            if self.panel { "Hide" } else { "Show" },
                            Msg::Panel,
                            false,
                        )),
                    )
                    .child(
                        div().h(24.0).children(self.panel.then(|| {
                            div()
                                .id(1)
                                .p(4.0)
                                .rounded(t::radius_box())
                                .bg(t::color::secondary())
                                .shadow_md()
                                .enter(Animation::slide_in(0.0, 16.0, 220.0))
                                .exit(Animation::slide_out(0.0, -16.0, 180.0))
                                .child(
                                    text("I animate in and out")
                                        .text_color(t::color::secondary_content()),
                                )
                        })),
                    ),
            ))
    }

    fn window_page(&self) -> Element<Msg> {
        use gui::core::Backdrop as B;
        let win = gui::core::window();
        let (w, h) = win.size();
        let (x, y) = win.position();
        let act = |label: &str, a: WinAct| {
            w::button_kind(ButtonKind::Secondary, label.to_string(), Msg::Win(a), false)
        };
        let row = || div().flex_row().flex_wrap().gap(2.0);
        let capable = std::env::var_os("GUI_TRANSPARENT").is_some();
        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Window API"))
            .child(w::muted(
                "gui::core::window() controls the native window from update(). Changes apply \
                 right after update returns, so use Refresh to re-read the values below.",
            ))
            .child(section(
                "State",
                "Read with window().size() / position() / is_topmost() / is_maximized() / backdrop().",
                div()
                    .flex_col()
                    .gap(1.0)
                    .child(text(format!("client size   {:.0} x {:.0}", w, h)).text_color(t::text()))
                    .child(text(format!("position      {:.0}, {:.0}", x, y)).text_color(t::text()))
                    .child(text(format!("topmost       {}", win.is_topmost())).text_color(t::text()))
                    .child(text(format!("maximized     {}", win.is_maximized())).text_color(t::text()))
                    .child(text(format!("backdrop      {:?}", win.backdrop())).text_color(t::text()))
                    .child(act("Refresh", WinAct::Refresh)),
            ))
            .child(section(
                "Size & position",
                "set_size(w, h) is the client area in logical px; set_position moves the frame.",
                row()
                    .child(act("800 x 600", WinAct::Size(800.0, 600.0)))
                    .child(act("1100 x 760", WinAct::Size(1100.0, 760.0)))
                    .child(act("1280 x 720", WinAct::Size(1280.0, 720.0)))
                    .child(act("Move +40,+40", WinAct::Nudge))
                    .child(act("Center", WinAct::Center)),
            ))
            .child(section(
                "Window state",
                "These are what a custom titlebar's own buttons would call.",
                row()
                    .child(w::toggle("Always on top", win.is_topmost(), |on| {
                        Msg::Win(WinAct::Topmost(on))
                    }))
                    .child(act("Minimize", WinAct::Minimize))
                    .child(act("Maximize", WinAct::Maximize))
                    .child(act("Restore", WinAct::Restore))
                    .child(act("Set title", WinAct::Title))
                    .child(w::button_kind(
                        ButtonKind::Danger,
                        "Close",
                        Msg::Win(WinAct::Close),
                        false,
                    )),
            ))
            .child(section(
                "Backdrop",
                if capable {
                    "System material behind the window (Windows 11 22H2+). The page background is transparent while one is active."
                } else {
                    "Needs a composited window: start with GUI_TRANSPARENT=1 (PowerShell: $env:GUI_TRANSPARENT=1) and run again."
                },
                row()
                    .child(act("Opaque", WinAct::Backdrop(B::Opaque)))
                    .child(act("Mica", WinAct::Backdrop(B::Mica)))
                    .child(act("Acrylic", WinAct::Backdrop(B::Acrylic)))
                    .child(act("Mica Alt", WinAct::Backdrop(B::Tabbed))),
            ))
    }

    fn web_page(&self) -> Element<Msg> {
        const SITES: [(&str, &str); 3] = [
            (
                "Microsoft Learn",
                "https://learn.microsoft.com/windows/dev-environment/",
            ),
            ("Example", "https://example.com"),
            ("Rust", "https://www.rust-lang.org"),
        ];
        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Web view"))
            .child(w::muted(
                "An embedded WebView2. It is a native window over this box: it draws above \
                 our own UI (dropdowns can't cover it; a modal hides it) and handles its own input.",
            ))
            .child(
                div()
                    .flex_row()
                    .flex_wrap()
                    .gap(2.0)
                    .children(SITES.iter().enumerate().map(|(i, (name, _))| {
                        let kind = if i == self.site {
                            ButtonKind::Primary
                        } else {
                            ButtonKind::Secondary
                        };
                        w::button_kind(kind, name.to_string(), Msg::Site(i), false).id(i)
                    })),
            )
            .child(w::webview(SITES[self.site].1).w_full().h(120.0))
    }

    fn inputs_page(&self, cx: &ViewCx) -> Element<Msg> {
        // an area wraps at a width we choose: follow the window (minus sidebar and padding)
        let area_w = (cx.width
            - if cx.at_least(Breakpoint::Md) {
                320.0
            } else {
                120.0
            })
        .clamp(200.0, 560.0);
        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Inputs"))
            .child(section(
                "Text input",
                "Type, select (shift+arrows, drag, double/triple click), ctrl+arrows jump words, \
                 ctrl+A/C/X/V use the clipboard. Enter submits.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        w::text_input(&self.name, Msg::Name)
                            .placeholder("Your name")
                            .on_submit(Msg::Submit)
                            .width(320.0)
                            .build(),
                    )
                    .child(w::muted(format!("submitted: {}", self.submitted)))
                    .child(
                        w::text_input(&self.search, Msg::Search)
                            .placeholder("Fills the row")
                            .build(),
                    )
                    .child(
                        w::text_input(&TextField::new("read only for now"), |_| Msg::Clicked)
                            .disabled(true)
                            .width(320.0)
                            .build(),
                    ),
            ))
            .child(section(
                "Text area",
                "Wraps at the box width, scrolls with the caret, Up/Down keep the column.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        w::text_area(&self.bio, Msg::Bio)
                            .width(area_w)
                            .rows(5)
                            .build(),
                    )
                    .child(w::muted(format!(
                        "{} chars, caret at byte {}",
                        self.bio.text().chars().count(),
                        self.bio.caret()
                    ))),
            ))
    }

    fn display_page(&self) -> Element<Msg> {
        let typo = div()
            .flex_col()
            .gap(1.0)
            .child(w::heading("Heading"))
            .child(w::subheading("Subheading"))
            .child(w::label("Body label text"))
            .child(w::muted("Muted caption text"));

        let badges = div()
            .flex_row()
            .flex_wrap()
            .gap(2.0)
            .child(w::badge("info", t::accent()))
            .child(w::badge("success", t::success()))
            .child(w::badge("warning", t::warning()))
            .child(w::badge("error", t::danger()));

        let avatars = div()
            .flex_row()
            .items_center()
            .gap(3.0)
            .child(w::avatar("S", 6.0, palette()[0]))
            .child(w::avatar("MK", 8.0, palette()[1]))
            .child(w::avatar("JD", 11.0, palette()[2]))
            .child(w::avatar("XL", 14.0, palette()[3]));

        let bars = div()
            .flex_col()
            .gap(3.0)
            .child(w::progress(0.2, t::accent()))
            .child(w::progress(0.55, t::success()))
            .child(w::progress(0.9, t::warning()));

        let seps = div().flex_col().gap(3.0).child(w::separator()).child(
            div()
                .h(8.0)
                .flex_row()
                .items_center()
                .gap(3.0)
                .child(w::label("Left"))
                .child(w::separator_v())
                .child(w::label("Middle"))
                .child(w::separator_v())
                .child(w::label("Right")),
        );

        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Display"))
            .child(section("Typography", "Four text roles.", typo))
            .child(section("Badges", "Pills with a tinted background.", badges))
            .child(section(
                "Avatars",
                "Any size, initials scale with it.",
                avatars,
            ))
            .child(section(
                "Progress",
                "Rounded fill, clipped to the track.",
                bars,
            ))
            .child(section("Separators", "Horizontal and vertical.", seps))
            .child(w::card(
                "Nested card",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(w::label("Cards compose: a card can hold any element."))
                    .child(w::card("Inner", w::muted("Inner body"))),
            ))
    }

    fn navigation_page(&self) -> Element<Msg> {
        let tabs = div()
            .flex_col()
            .gap(3.0)
            .child(w::tabs(
                &["Overview", "Details", "Settings"],
                self.tab,
                Msg::Tab,
            ))
            .child(w::label(match self.tab {
                0 => "Overview panel",
                1 => "Details panel",
                _ => "Settings panel",
            }));

        let acc = div().flex_col().gap(2.0).children(
            ["First", "Second", "Third"]
                .iter()
                .enumerate()
                .map(|(i, title)| {
                    w::accordion(
                        *title,
                        self.open[i],
                        w::muted(format!("Body of the {} section.", title.to_lowercase())),
                        Msg::Accordion(i),
                    )
                    .id(i)
                }),
        );

        let mut rows = Vec::new();
        let mut skip: Option<usize> = None;
        for &(id, depth, name, branch) in TREE {
            if let Some(d) = skip {
                if depth > d {
                    continue;
                }
                skip = None;
            }
            let exp = branch.then_some(self.tree_open[id]);
            if exp == Some(false) {
                skip = Some(depth);
            }
            rows.push(w::tree_row(depth, name, exp, self.tree_sel == id, Msg::Tree(id)).id(id));
        }
        let tree = div()
            .flex_col()
            .p(1.0)
            .rounded(2.0)
            .bg(t::surface_deep())
            .border(1.0)
            .border_color(t::border())
            .children(rows);

        let items: Vec<String> = (0..30).map(|i| format!("Item {i}")).collect();
        let list = w::list_view(&items, self.picked, 40.0, Msg::Pick);

        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Navigation"))
            .child(section("Tabs", "Segmented selector.", tabs))
            .child(section("Accordion", "Collapsible sections.", acc))
            .child(section(
                "Tree",
                "Indented rows; branches expand/collapse.",
                tree,
            ))
            .child(section(
                "List",
                "Scrollable single selection (30 items).",
                list,
            ))
    }

    fn data_page(&self) -> Element<Msg> {
        let rows: Vec<Vec<String>> = (0..8)
            .map(|i| {
                vec![
                    format!("Project {}", i + 1),
                    ["Active", "Paused", "Done"][i % 3].to_string(),
                    format!("{}", (i * 37) % 100),
                    format!("2026-0{}-1{}", i % 9 + 1, i % 9),
                ]
            })
            .collect();
        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Data"))
            .child(section(
                "Table",
                "Column weights 2:1:1:1. Rows hover; striped.",
                w::table(
                    &["Name", "Status", "Score", "Date"],
                    &rows,
                    &[2.0, 1.0, 1.0, 1.0],
                ),
            ))
    }

    fn overlays_page(&self) -> Element<Msg> {
        let options: Vec<String> = [
            "Small",
            "Medium",
            "Large",
            "Extra large",
            "Huge",
            "Gigantic",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let select = w::select(
            &options,
            self.select,
            self.select_open,
            44.0,
            Msg::SelectToggle,
            Msg::SelectPick,
        );

        let menu_btn = button(ButtonKind::Secondary, "Actions", false)
            .on_click(Msg::MenuToggle)
            .overlay_if(self.menu_open, || {
                gui::ui::Overlay::new(
                    w::menu(
                        36.0,
                        vec![
                            w::menu_item("Rename", Msg::MenuPick("rename")),
                            w::menu_item("Duplicate", Msg::MenuPick("duplicate")),
                            w::menu_item("Archive", Msg::MenuPick("archive")),
                        ],
                    ),
                    gui::ui::Placement::BelowEnd,
                )
                .on_dismiss(Msg::MenuToggle)
            });

        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Overlays"))
            .child(section(
                "Select",
                "Dropdown anchored under the trigger; flips above near the bottom edge. Click outside or Esc closes.",
                div().flex_row().gap(3.0).items_center().child(select),
            ))
            .child(section(
                "Menu",
                "Right-aligned under its button. Pressing the button again toggles.",
                div()
                    .flex_row()
                    .gap(3.0)
                    .items_center()
                    .child(menu_btn)
                    .child(w::muted(format!("last action: {}", self.last_action))),
            ))
            .child(section(
                "Dialog",
                "Modal: dims and blocks the page, traps Tab, returns focus when closed.",
                button(ButtonKind::Primary, "Open dialog", false).on_click(Msg::Dialog(true)),
            ))
    }

    fn responsive_page(&self, cx: &ViewCx) -> Element<Msg> {
        let cols = match cx.breakpoint() {
            Breakpoint::Xs => 1,
            Breakpoint::Sm => 2,
            Breakpoint::Md => 3,
            _ => 4,
        };
        let cards: Vec<Element<Msg>> = (0..12)
            .map(|i| w::card(format!("Card {}", i + 1), w::muted("Breakpoint columns")))
            .collect();
        // fixed column count chosen from the breakpoint
        let mut it = cards.into_iter();
        let mut grid = div().flex_col().gap(3.0);
        let mut r = 0;
        loop {
            let chunk: Vec<_> = it.by_ref().take(cols).collect();
            if chunk.is_empty() {
                break;
            }
            let n = chunk.len();
            let mut row = div().id(r).flex_row().gap(3.0);
            for (i, c) in chunk.into_iter().enumerate() {
                row = row.child(c.flex_1().min_w(0.0).id(i));
            }
            // pad the last row so cells keep the same width
            for i in n..cols {
                row = row.child(div().flex_1().id(100 + i));
            }
            grid = grid.child(row);
            r += 1;
        }

        // auto-fit: no breakpoints at all, the wrap does the work
        let auto = div()
            .flex_row()
            .flex_wrap()
            .gap(3.0)
            .children((0..9).map(|i| {
                div()
                    .id(i)
                    .basis(48.0)
                    .grow()
                    .h(16.0)
                    .items_center()
                    .justify_center()
                    .rounded(2.0)
                    .bg(palette()[i % 5].with_alpha(0.35))
                    .child(w::label(format!("{}", i + 1)))
            }));

        let info = div()
            .flex_col()
            .gap(2.0)
            .child(w::label(format!(
                "Window {} x {} px -> {:?} ({} columns)",
                cx.width as i32,
                cx.height as i32,
                cx.breakpoint(),
                cols
            )))
            .child(w::muted(
                "Breakpoints: Sm 640, Md 768, Lg 1024, Xl 1280. Below Md the sidebar becomes a top strip.",
            ))
            .child(
                div()
                    .flex_row()
                    .gap(2.0)
                    .children(
                        [Breakpoint::Sm, Breakpoint::Md, Breakpoint::Lg, Breakpoint::Xl]
                            .iter()
                            .enumerate()
                            .map(|(i, b)| {
                                let on = cx.at_least(*b);
                                w::badge(
                                    format!("{:?}+", b),
                                    if on { t::success() } else { t::muted() },
                                )
                                .id(i)
                            }),
                    ),
            );

        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Responsive"))
            .child(section(
                "Current size",
                "view() receives the window size and re-runs on resize.",
                info,
            ))
            .child(section(
                "Breakpoint columns",
                "1 / 2 / 3 / 4 columns by width.",
                grid,
            ))
            .child(section(
                "Auto-fit grid",
                "wrap + basis + grow: columns appear as space allows.",
                auto,
            ))
            .child(section(
                "Conditional content",
                "Show extra detail only on wide windows.",
                div()
                    .flex_row()
                    .gap(3.0)
                    .items_center()
                    .child(w::label("Always visible"))
                    .children(
                        cx.at_least(Breakpoint::Lg)
                            .then(|| w::badge("Visible at Lg and up", t::accent())),
                    ),
            ))
    }
}

fn button(kind: ButtonKind, label: &str, disabled: bool) -> Element<Msg> {
    w::button_kind(kind, label.to_string(), Msg::Clicked, disabled)
}

fn main() {
    // an app-defined theme: change a few tokens of a built-in, switch to it by name
    t::define(t::ThemeDef {
        name: "brand".into(),
        colors: t::Tokens {
            primary: rgb(0xf43f5e),
            secondary: rgb(0xfb923c),
            accent: rgb(0xfacc15),
            accent_content: rgb(0x1c1917),
            ..t::Tokens::dark()
        },
        metrics: t::Metrics {
            radius_field: 4.0,
            radius_box: 3.0,
            ..t::Metrics::default()
        },
        ..t::ThemeDef::dark()
    });
    // a reusable style that reads the active theme each time it is applied
    t::define_class("chip", || {
        StyleRefinement::default()
            .px(3.0)
            .py(1.0)
            .rounded_full()
            .bg(t::color::accent())
            .hover(|s| s.bg(t::lighten(t::color::accent(), 0.2)))
            .transition(120.0)
    });
    // frameless: the titlebar above is ours (drag, min/max/close, snap layouts come from the OS)
    run_with(
        "gui gallery",
        (1100, 760),
        WindowOptions {
            frameless: true,
            dark_mode: true,
            // GUI_TRANSPARENT=1 composites the window so the Window page can switch backdrops
            transparent: std::env::var_os("GUI_TRANSPARENT").is_some(),
            ..WindowOptions::default()
        },
        Gallery::new(),
    )
    .expect("window");
}
