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
    Web,
    Responsive,
}

impl Page {
    const ALL: [Page; 9] = [
        Page::Layout,
        Page::Controls,
        Page::Inputs,
        Page::Display,
        Page::Navigation,
        Page::Data,
        Page::Overlays,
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
}

impl Gallery {
    fn new() -> Self {
        Self {
            page: Page::Layout,
            checks: [true, false, false],
            radio: 0,
            toggle: true,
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
                        .bg(t::SURFACE_LO)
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
                        .bg(t::SURFACE_LO)
                        .overflow_x_scroll()
                        .children(Page::ALL.iter().map(|p| self.nav_item(*p))),
                )
                .child(content)
        };

        div()
            .size_full()
            .flex_col()
            .bg(t::BG)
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
                    w::muted(format!("{} x {} px", cx.width as i32, cx.height as i32)),
                    w::badge(format!("{:?}", cx.breakpoint()), t::ACCENT),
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
                t::ACCENT.with_alpha(0.28)
            } else {
                Color::TRANSPARENT
            })
            .hover(|s| s.bg(t::SURFACE_HI))
            .focus(|s| s.border(2.0).border_color(t::FOCUS))
            .transition(120.0)
            .child(
                text(p.name())
                    .nowrap()
                    .text_color(if sel { t::TEXT } else { t::MUTED }),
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
        .bg(t::SURFACE_DEEP)
        .border(1.0)
        .border_color(t::BORDER)
}

fn captioned(caption: &str, el: Element<Msg>) -> Element<Msg> {
    div()
        .flex_col()
        .gap(1.0)
        .child(w::muted(caption.to_string()))
        .child(el)
}

const PALETTE: [Color; 5] = [t::ACCENT, t::SUCCESS, t::WARNING, t::DANGER, t::ACCENT_LO];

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
                    .child(tile("A", PALETTE[0]))
                    .child(tile("B", PALETTE[1]))
                    .child(tile("C", PALETTE[2])),
            )
        };
        let direction = div()
            .flex_row()
            .gap(4.0)
            .child(captioned("flex_row", three(0)))
            .child(captioned("flex_col", three(1)));

        let row = |j: u8| -> Element<Msg> {
            let r = frame(div().w_full().flex_row())
                .child(tile("A", PALETTE[0]))
                .child(tile("B", PALETTE[1]))
                .child(tile("C", PALETTE[2]));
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
                    .child(tile("short", PALETTE[0]))
                    .child(tile("tall", PALETTE[1]).h(14.0))
                    .child(tile("mid", PALETTE[2]).h(10.0)),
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
                .child(tile("fixed w(20)", PALETTE[3]).w(20.0))
                .child(tile("grow 1", PALETTE[0]).flex_grow(1.0).basis(0.0))
                .child(tile("grow 2", PALETTE[1]).flex_grow(2.0).basis(0.0)),
        );

        let wrap = frame(
            div()
                .w_full()
                .flex_row()
                .flex_wrap()
                .gap(2.0)
                .children((0..14).map(|i| tile(&format!("tag {i}"), PALETTE[i % 5]).id(i))),
        );

        let overlay = frame(
            div()
                .w_full()
                .h(20.0)
                .child(tile("content", t::SURFACE_HI).w_full().h_full())
                .child(
                    div()
                        .absolute()
                        .top(2.0)
                        .right(2.0)
                        .child(w::badge("absolute top/right", t::DANGER)),
                ),
        );

        let limits = frame(
            div()
                .w_full()
                .flex_col()
                .gap(2.0)
                .child(tile("max_w(60)", PALETTE[0]).max_w(60.0))
                .child(
                    tile("min_w(50) + margin ml(6)", PALETTE[1])
                        .min_w(50.0)
                        .ml(6.0),
                )
                .child(tile("w_frac(0.5)", PALETTE[2]).w_frac(0.5)),
        );

        let strip = frame(
            div()
                .w_full()
                .flex_row()
                .gap(2.0)
                .overflow_x_scroll()
                .children(
                    (0..16).map(|i| tile(&format!("card {i}"), PALETTE[i % 5]).w(26.0).id(i)),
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
                        .bg(t::SURFACE)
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
            .child(w::progress(self.level as f32 / 10.0, t::ACCENT))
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
            .child(w::badge("info", t::ACCENT))
            .child(w::badge("success", t::SUCCESS))
            .child(w::badge("warning", t::WARNING))
            .child(w::badge("error", t::DANGER));

        let avatars = div()
            .flex_row()
            .items_center()
            .gap(3.0)
            .child(w::avatar("S", 6.0, PALETTE[0]))
            .child(w::avatar("MK", 8.0, PALETTE[1]))
            .child(w::avatar("JD", 11.0, PALETTE[2]))
            .child(w::avatar("XL", 14.0, PALETTE[3]));

        let bars = div()
            .flex_col()
            .gap(3.0)
            .child(w::progress(0.2, t::ACCENT))
            .child(w::progress(0.55, t::SUCCESS))
            .child(w::progress(0.9, t::WARNING));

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
            .bg(t::SURFACE_DEEP)
            .border(1.0)
            .border_color(t::BORDER)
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
                    .bg(PALETTE[i % 5].with_alpha(0.35))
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
                                    if on { t::SUCCESS } else { t::MUTED },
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
                            .then(|| w::badge("Visible at Lg and up", t::ACCENT)),
                    ),
            ))
    }
}

fn button(kind: ButtonKind, label: &str, disabled: bool) -> Element<Msg> {
    w::button_kind(kind, label.to_string(), Msg::Clicked, disabled)
}

fn main() {
    // frameless: the titlebar above is ours (drag, min/max/close, snap layouts come from the OS)
    run_with(
        "gui gallery",
        (1100, 760),
        WindowOptions { frameless: true },
        Gallery::new(),
    )
    .expect("window");
}
