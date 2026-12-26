//! Widget + layout + responsive gallery. Resize the window across 640 / 768 / 1024 / 1280 px
//! and watch the navigation, grids and column counts change (the view is rebuilt on resize).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

mod shots;

use gui::prelude::*;
use gui::ui::rect_of;
use gui::widgets::{self as w, TextField, theme as t};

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
    Fonts,
    Sizes,
    Ranges,
    Motion,
    Liquid,
    Gallery,
    Window,
    Web,
    Responsive,
    Shots,
    Sync,
}

impl Page {
    const ALL: [Page; 21] = [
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
        Page::Fonts,
        Page::Sizes,
        Page::Ranges,
        Page::Motion,
        Page::Liquid,
        Page::Gallery,
        Page::Window,
        Page::Web,
        Page::Responsive,
        Page::Shots,
        Page::Sync,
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
            Page::Fonts => "Fonts",
            Page::Sizes => "Sizes",
            Page::Ranges => "Ranges",
            Page::Motion => "Motion",
            Page::Liquid => "Reference set",
            Page::Gallery => "Big grid",
            Page::Themes => "Themes",
            Page::Window => "Window",
            Page::Web => "Web",
            Page::Responsive => "Responsive",
            Page::Shots => "Shots",
            Page::Sync => "Sync / rebuild",
        }
    }
}

#[derive(Clone)]
enum Msg {
    Go(Page),
    Toast(u8),
    Undo,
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
    Sample(TextField),
    FontSize(f32),
    FocusDemo,
    Pop,
    GridFilter(TextField),
    GridActive(usize),
    GridGo(usize),
    GridPage(i32),
    Tray(TrayAct),
    Range(usize, RangeValue, bool),
    Colors([Color; 3]),
    Query(w::TextField),
    Day(w::Date),
    Well(Color),
    Sheet(bool),
    ActionSheet(bool),
    Spring,
    SpinCtl(&'static str),
    MotionTab(usize),
    Segment(usize),
    Shuffle,
    ItemAdd,
    ItemRemove(u32),
    Glide,
    Focus(&'static str),
    Fade(f32),
    Win(WinAct),
    // Sync page: every message here forces a view rebuild, which the retained tree
    // now patches in place (`Retained::sync`) instead of rebuilding from scratch
    SyncAdd,
    SyncRemove(u32),
    SyncClear,
    SyncRefill,
    SyncReverse,
    SyncShuffle,
    SyncExit,
    SyncComp,
    SyncDensity(i8),
    SyncBigText,
    SyncDisabled(bool),
    SyncVirtCount(usize),
    SyncVirtFilter(TextField),
    SyncVirtActive(usize),
    SyncVirtActivate(usize),
    SyncVirtMenu(Option<usize>),
    SyncField(TextField),
    SyncAutofocus(bool),
    SyncSlider(f32),
    SyncChurn,
    SyncMenu,
    SyncMenuPick(&'static str),
    SyncDialog(bool),
}

#[derive(Clone, Copy)]
enum TrayAct {
    Show,
    Hide,
    Notify,
    CloseHides(bool),
    ToggleWindow,
    ShowWindow,
    HideWindow,
    Quit,
}

const GRID_PAGE: usize = 600;

const SPIN_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="M21 12a9 9 0 1 1-6.2-8.55"/></svg>"#;

const TRAY_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="1" y="1" width="6" height="6" rx="1.5"/><rect x="9" y="1" width="6" height="6" rx="1.5"/><rect x="1" y="9" width="6" height="6" rx="1.5"/><rect x="9" y="9" width="6" height="6" rx="1.5"/></svg>"##;

#[derive(Clone, Copy)]
enum WinAct {
    Size(f32, f32),
    Nudge,
    Center,
    Topmost(bool),
    Shadow(bool),
    Backdrop(gui::core::Backdrop),
    /// no window color at all: the desktop shows through wherever the UI paints nothing
    Clear,
    /// a shader effect over the whole window (`gui::fx`): None switches it off
    Fx(Option<&'static str>),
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
    /// `GUI_SHOTS=<file>`: open on the Shots page and write the cell rectangles there
    shots: Option<std::path::PathBuf>,
    shots_json: RefCell<String>,
    checks: [bool; 3],
    radio: usize,
    toggle: bool,
    /// the show/hide animation demo on the Icons page
    panel: bool,
    /// Inputs page: the autofocus demo field is in the view only while this is on
    focus_demo: bool,
    /// Motion page
    pop: bool,
    /// Motion page: spring demo, spinner state text, shuffled list order
    spring: bool,
    spin_note: &'static str,
    motion_tab: usize,
    segment: usize,
    /// WinAct::Clear: the root paints no background
    bare: bool,
    /// the window-wide shader effect (Window page)
    fx: Option<&'static str>,
    shuffle: Vec<u32>,
    /// Big grid page: 3000 named thumbnails, made on first sight
    names: Rc<Vec<String>>,
    thumbs: Rc<RefCell<HashMap<usize, gui::core::Image>>>,
    grid_filter: TextField,
    grid_pick: Option<usize>,
    /// keyboard cursor: cell index within the current page
    grid_active: Option<usize>,
    grid_page: usize,
    close_hides: bool,
    /// Ranges page: one value per slider
    ranges: [RangeValue; 8],
    /// how many times a range slider reported a finished interaction (pointer released, key step)
    range_commits: u32,
    colors: [Color; 3],
    query: w::TextField,
    day: w::Date,
    well: Color,
    sheet_open: bool,
    action_open: bool,
    /// Sizes page text inputs
    size_text: TextField,
    items: Vec<u32>,
    next_item: u32,
    glide: bool,
    /// fonts loaded from assets/fonts at startup
    fonts: Vec<gui::font::LoadedFont>,
    /// Fonts page: the editable sample text
    sample: TextField,
    font_size: f32,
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
    // Sync page: dynamic list (explicit ids), exit-space mode, component kind cycle
    sync_items: Vec<u32>,
    sync_next: u32,
    sync_exit: usize,
    sync_comp_kind: u8,
    /// Sync page cascade demo: ancestor text size / density / disabled / provided value
    sync_density: i8,
    sync_big_text: bool,
    sync_disabled: bool,
    /// Sync page: rebuilds caused by this page's messages, and the stress slider value
    sync_rebuilds: u32,
    sync_value: f32,
    /// Sync page: focus-retention field ("sync-field") and its autofocus switch
    sync_field: TextField,
    sync_autofocus: bool,
    /// Sync page virtual list: total rows, filter, keyboard cursor, open cell menu
    sync_virt_count: usize,
    sync_virt_filter: TextField,
    sync_virt_active: Option<usize>,
    sync_virt_menu: Option<usize>,
    sync_menu_open: bool,
    sync_dialog_open: bool,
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

const THUMB: u32 = 96;

/// Names like a camera roll: `beach_0007.jpg`, `forest_0012.png`, ...
fn thumb_name(i: usize) -> String {
    const KINDS: [&str; 8] = [
        "beach", "forest", "city", "desert", "lake", "snow", "street", "studio",
    ];
    let ext = ["jpg", "png", "webp"][i % 3];
    format!("{}_{:04}.{ext}", KINDS[i % KINDS.len()], i)
}

/// A distinct procedural picture per index (a stand-in for decoding a file): a diagonal ramp
/// in an index-derived hue with a bright spot, made only when a cell first scrolls into view.
fn make_thumb(i: usize) -> gui::core::Image {
    let hue = (i as f32 * 37.0) % 360.0;
    let hsv = |h: f32, s: f32, v: f32| {
        let (h6, c) = (h / 60.0, v * s);
        let x = c * (1.0 - (h6 % 2.0 - 1.0).abs());
        let (r, g, b) = match h6 as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = v - c;
        [(r + m, g + m, b + m)]
    };
    let (cx, cy) = (
        0.2 + 0.6 * ((i * 7 % 10) as f32 / 10.0),
        0.2 + 0.6 * ((i * 3 % 10) as f32 / 10.0),
    );
    let mut px = Vec::with_capacity((THUMB * THUMB * 4) as usize);
    for y in 0..THUMB {
        for x in 0..THUMB {
            let (fx, fy) = (x as f32 / THUMB as f32, y as f32 / THUMB as f32);
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let glow = (1.0 - d * 2.5).clamp(0.0, 1.0);
            let [(r, g, b)] = hsv(hue + fx * 40.0, 0.55, 0.35 + 0.5 * (1.0 - fy));
            let mix = |c: f32| ((c + glow * (1.0 - c)) * 255.0) as u8;
            px.extend_from_slice(&[mix(r), mix(g), mix(b), 255]);
        }
    }
    gui::core::Image::from_rgba(THUMB, THUMB, px).expect("valid size")
}

impl Gallery {
    fn new() -> Self {
        let shots = std::env::var_os("GUI_SHOTS").map(std::path::PathBuf::from);
        Self {
            page: if shots.is_some() {
                Page::Shots
            } else {
                Page::Layout
            },
            shots,
            shots_json: RefCell::default(),
            checks: [true, false, false],
            radio: 0,
            toggle: true,
            panel: true,
            focus_demo: false,
            pop: true,
            spring: false,
            spin_note: "stopped (waiting for Start)",
            motion_tab: 0,
            segment: 0,
            bare: false,
            fx: None,
            shuffle: (1..=5).collect(),
            names: Rc::new((0..3000).map(thumb_name).collect()),
            thumbs: Rc::default(),
            grid_filter: TextField::new(""),
            grid_pick: None,
            grid_active: None,
            grid_page: 0,
            close_hides: false,
            query: w::TextField::default(),
            day: w::Date::new(2026, 12, 11),
            well: Color::hex(0x1634d3),
            sheet_open: false,
            action_open: false,
            colors: [Color::hex(0x0b3d0b), Color::hex(0xe6e6e6), Color::hex(0xc26a00)],
            range_commits: 0,
            ranges: [
                RangeValue::single(40.0),
                RangeValue::pair(20.0, 70.0),
                RangeValue::new(vec![15.0, 45.0, 80.0]),
                RangeValue::pair(2.0, 8.0),
                RangeValue::pair(30.0, 60.0),
                RangeValue::single(0.5),
                RangeValue::pair(12.0, 58.0),
                RangeValue::pair(1540.0, 2790.0),
            ],
            size_text: TextField::new("Hello"),
            items: vec![1, 2, 3],
            next_item: 4,
            glide: false,
            fonts: load_fonts(),
            sample: TextField::new("The quick brown fox jumps over the lazy dog"),
            font_size: 18.0,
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
            sync_items: (1..=6).collect(),
            sync_next: 7,
            sync_exit: 0,
            sync_comp_kind: 0,
            sync_density: 0,
            sync_big_text: false,
            sync_disabled: false,
            sync_rebuilds: 0,
            sync_value: 0.35,
            sync_field: TextField::new("type here, then churn the list"),
            sync_autofocus: false,
            sync_virt_count: 500,
            sync_virt_filter: TextField::new(""),
            sync_virt_active: None,
            sync_virt_menu: None,
            sync_menu_open: false,
            sync_dialog_open: false,
        }
    }
}

impl App for Gallery {
    fn tray_event(&self, e: gui::core::TrayEvent) -> Option<Msg> {
        use gui::core::TrayEvent as E;
        Some(Msg::Tray(match e {
            E::Click | E::DoubleClick => TrayAct::ToggleWindow,
            E::Menu(1) => TrayAct::ShowWindow,
            E::Menu(2) => TrayAct::HideWindow,
            E::Menu(3) => TrayAct::Quit,
            _ => return None,
        }))
    }

    fn keys(&self) -> Keymap<Msg> {
        let mut k = Keymap::new();
        if self.page == Page::Gallery {
            // "/" jumps to the search box; arrows move the cursor in the grid (also from the
            // box, for the keys a text field doesn't need); Enter picks; Alt+arrows page
            k = k
                .bind("/", Action::focus("grid-search"))
                .bind("esc", Action::Blur).typing()
                .bind("enter", Action::press("grid")).typing()
                .bind("down", Action::nav("grid", Nav::Down)).typing().repeat()
                .bind("up", Action::nav("grid", Nav::Up)).typing().repeat()
                .bind("pagedown", Action::nav("grid", Nav::PageDown)).typing().repeat()
                .bind("pageup", Action::nav("grid", Nav::PageUp)).typing().repeat()
                .bind("alt+right", Action::msg(Msg::GridPage(1))).typing().repeat()
                .bind("alt+left", Action::msg(Msg::GridPage(-1))).typing().repeat();
            for (spec, nav) in [
                ("left", Nav::Left),
                ("right", Nav::Right),
                ("home", Nav::Home),
                ("end", Nav::End),
            ] {
                k = k.bind(spec, Action::nav("grid", nav)).repeat();
            }
        }
        k
    }

    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        // the Sync page counts the rebuilds it causes (each such message rebuilds the
        // view; the retained tree is then patched in place rather than rebuilt)
        if matches!(
            msg,
            Msg::SyncAdd
                | Msg::SyncRemove(_)
                | Msg::SyncClear
                | Msg::SyncRefill
                | Msg::SyncReverse
                | Msg::SyncShuffle
                | Msg::SyncExit
                | Msg::SyncComp
                | Msg::SyncDensity(_)
                | Msg::SyncBigText
                | Msg::SyncDisabled(_)
                | Msg::SyncVirtCount(_)
                | Msg::SyncVirtFilter(_)
                | Msg::SyncVirtActive(_)
                | Msg::SyncVirtActivate(_)
                | Msg::SyncVirtMenu(_)
                | Msg::SyncField(_)
                | Msg::SyncAutofocus(_)
                | Msg::SyncSlider(_)
                | Msg::SyncChurn
                | Msg::SyncMenu
                | Msg::SyncMenuPick(_)
                | Msg::SyncDialog(_)
        ) {
            self.sync_rebuilds += 1;
        }
        match msg {
            Msg::Go(p) => self.page = p,
            Msg::Toast(k) => match k {
                0 => gui::toast("Settings saved"),
                1 => gui::toast(
                    gui::Toast::new("Exported 128 items")
                        .success()
                        .detail("to Downloads"),
                ),
                2 => gui::toast(
                    gui::Toast::new("Low disk space")
                        .warning()
                        .detail("1.2 GB left"),
                ),
                3 => gui::toast(
                    gui::Toast::new("Upload failed")
                        .error()
                        .detail("connection reset"),
                ),
                4 => gui::toast(gui::Toast::new("Deleted 3 items").action("Undo", Msg::Undo)),
                5 => gui::toast(gui::Toast::new("Syncing…").key("sync").sticky()),
                _ => gui::dismiss_toast("sync"),
            },
            Msg::Undo => gui::toast(gui::Toast::new("Restored").success()),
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
            Msg::Sample(f) => self.sample = f,
            Msg::FontSize(v) => self.font_size = (10.0 + v * 38.0).round(),
            Msg::FocusDemo => self.focus_demo = !self.focus_demo,
            Msg::Pop => self.pop = !self.pop,
            Msg::GridFilter(f) => {
                self.grid_filter = f;
                self.grid_page = 0;
                self.grid_active = None;
            }
            Msg::Range(i, v, commit) => {
                self.ranges[i] = v;
                if commit {
                    self.range_commits += 1;
                }
            }
            Msg::Colors(c) => self.colors = c,
            Msg::Query(q) => self.query = q,
            Msg::Day(d) => self.day = d,
            Msg::Well(c) => self.well = c,
            Msg::Sheet(o) => self.sheet_open = o,
            Msg::ActionSheet(o) => self.action_open = o,
            Msg::GridActive(i) => self.grid_active = Some(i),
            Msg::GridGo(i) => {
                if let Some(id) = self.grid_hits().get(self.grid_page * GRID_PAGE + i) {
                    self.grid_pick = Some(*id);
                }
            }
            Msg::GridPage(d) => {
                let pages = self.grid_hits().len().div_ceil(GRID_PAGE).max(1);
                self.grid_page = (self.grid_page as i32 + d).clamp(0, pages as i32 - 1) as usize;
                self.grid_active = Some(0);
            }
            Msg::Tray(a) => {
                let win = gui::core::window();
                match a {
                    TrayAct::Show => gui::core::tray().show(tray_spec()),
                    TrayAct::Hide => gui::core::tray().hide(),
                    TrayAct::Notify => {
                        gui::core::tray().notify("gui gallery", "Hello from the tray")
                    }
                    TrayAct::CloseHides(on) => {
                        self.close_hides = on;
                        win.set_close_hides(on);
                    }
                    TrayAct::ToggleWindow => win.set_visible(!win.is_visible()),
                    TrayAct::ShowWindow => win.set_visible(true),
                    TrayAct::HideWindow => win.set_visible(false),
                    TrayAct::Quit => win.quit(),
                }
            }
            Msg::SyncAdd => {
                self.sync_items.insert(0, self.sync_next);
                self.sync_next += 1;
            }
            Msg::SyncRemove(id) => self.sync_items.retain(|i| *i != id),
            Msg::SyncClear => self.sync_items.clear(),
            Msg::SyncRefill => {
                self.sync_items = (0..8)
                    .map(|_| {
                        let id = self.sync_next;
                        self.sync_next += 1;
                        id
                    })
                    .collect();
            }
            Msg::SyncReverse => self.sync_items.reverse(),
            Msg::SyncShuffle => {
                self.sync_items.rotate_left(1);
                if self.sync_items.len() > 3 {
                    self.sync_items.swap(0, 3);
                }
            }
            Msg::SyncExit => self.sync_exit = (self.sync_exit + 1) % 3,
            Msg::SyncComp => self.sync_comp_kind = (self.sync_comp_kind + 1) % 3,
            Msg::SyncDensity(d) => {
                self.sync_density = (self.sync_density + d).clamp(-2, 2);
            }
            Msg::SyncBigText => self.sync_big_text = !self.sync_big_text,
            Msg::SyncDisabled(v) => self.sync_disabled = v,
            Msg::SyncVirtCount(n) => {
                self.sync_virt_count = n;
                self.sync_virt_active = None;
                self.sync_virt_menu = None;
            }
            Msg::SyncVirtFilter(f) => {
                self.sync_virt_filter = f;
                self.sync_virt_active = None;
                self.sync_virt_menu = None;
            }
            Msg::SyncVirtActive(i) => self.sync_virt_active = Some(i),
            Msg::SyncVirtActivate(i) => self.sync_virt_active = Some(i),
            Msg::SyncVirtMenu(m) => self.sync_virt_menu = m,
            Msg::SyncField(f) => self.sync_field = f,
            Msg::SyncAutofocus(v) => self.sync_autofocus = v,
            Msg::SyncSlider(v) => self.sync_value = v,
            Msg::SyncChurn => {
                self.sync_items.clear();
                for _ in 0..40 {
                    let id = self.sync_next;
                    self.sync_next += 1;
                    self.sync_items.push(id);
                }
            }
            Msg::SyncMenu => self.sync_menu_open = !self.sync_menu_open,
            Msg::SyncMenuPick(a) => {
                self.last_action = a.to_string();
                self.sync_menu_open = false;
            }
            Msg::SyncDialog(o) => self.sync_dialog_open = o,
            Msg::ItemAdd => {
                self.items.insert(0, self.next_item);
                self.next_item += 1;
            }
            Msg::ItemRemove(id) => self.items.retain(|i| *i != id),
            Msg::Spring => self.spring = !self.spring,
            Msg::Shuffle => {
                self.shuffle.rotate_left(2);
                self.shuffle.swap(0, 3);
            }
            Msg::SpinCtl(what) => {
                let a = gui::ui::animation("logo-spin");
                match what {
                    "start" => a.start(),
                    "restart" => a.restart(),
                    "stop" => a.stop(),
                    "pause" => a.pause(),
                    "slow" => a.speed(0.4),
                    "fast" => a.speed(2.5),
                    "normal" => a.speed(1.0),
                    "reverse" => a.reverse(),
                    "seek" => a.seek(450.0),
                    _ => a.resume(),
                }
                self.spin_note = match what {
                    "start" => "started",
                    "restart" => "restarted",
                    "stop" => "stopped",
                    "pause" => "paused",
                    "slow" => "slow",
                    "fast" => "fast",
                    "normal" => "normal speed",
                    "reverse" => "reversed",
                    "seek" => "jumped to 450 ms",
                    _ => "resumed",
                };
            }
            Msg::MotionTab(i) => self.motion_tab = i,
            Msg::Segment(i) => self.segment = i,
            Msg::Glide => self.glide = !self.glide,
            Msg::Focus(name) => gui::ui::set_focus(name),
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
                    WinAct::Shadow(on) => win.set_undecorated_shadow(on),
                    WinAct::Fx(name) => {
                        self.fx = name;
                        gui::fx::set_screen(name.map(gui::fx::Effect::new));
                    }
                    WinAct::Clear => {
                        self.bare = true;
                        win.set_backdrop(gui::core::Backdrop::Opaque);
                    }
                    WinAct::Backdrop(b) => {
                        self.bare = false;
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
                Page::Fonts => self.fonts_page(),
                Page::Sizes => self.sizes_page(),
                Page::Ranges => self.ranges_page(),
                Page::Motion => self.motion_page(),
                Page::Liquid => self.liquid_page(),
                Page::Gallery => self.big_grid_page(cx),
                Page::Themes => self.themes_page(),
                Page::Window => self.window_page(),
                Page::Web => self.web_page(),
                Page::Display => self.display_page(),
                Page::Navigation => self.navigation_page(),
                Page::Data => self.data_page(),
                Page::Overlays => self.overlays_page(),
                Page::Responsive => self.responsive_page(cx),
                Page::Shots => self.shots_page(),
                Page::Sync => self.sync_page(),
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
            .size(full())
            .flex_col()
            // a system backdrop (Window page) shows through a transparent root
            // the window is always cleared to transparent now, so the app paints its own
            // background unless a material (backdrop) is meant to show
            .bg(if self.bare || gui::core::window().backdrop() != gui::core::Backdrop::Opaque {
                Color::TRANSPARENT
            } else {
                t::bg()
            })
            .overlay_if(self.dialog_open, || {
                w::dialog(
                    "Delete project?",
                    w::muted("This cannot be undone. Esc or a click outside cancels."),
                    Msg::Dialog(false),
                )
                .action(
                    w::button("Cancel", Msg::Dialog(false))
                        .tone(Tone::Neutral)
                        .soft(),
                )
                .action(w::button("Delete", Msg::Dialog(false)).tone(Tone::Error))
                .into_overlay()
            })
            .child(
                w::titlebar("gui gallery", cx.maximized)
                    .extra(
                        w::button(
                            if t::current() == t::Theme::Dark {
                                "Light"
                            } else {
                                "Dark"
                            },
                            Msg::Theme,
                        )
                        .tone(Tone::Neutral)
                        .soft(),
                    )
                    .extra(w::muted(format!(
                        "{} x {} px",
                        cx.width as i32, cx.height as i32
                    )))
                    .extra(w::badge(format!("{:?}", cx.breakpoint())).tone(Tone::Accent)),
            )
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
fn section(title: &str, desc: &str, body: impl Into<Element<Msg>>) -> Element<Msg> {
    w::card(
        title.to_string(),
        div()
            .flex_col()
            .gap(3.0)
            .child(w::muted(desc.to_string()))
            .child(body.into()),
    )
    .into()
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
            let r = frame(div().w(full()).flex_row())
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
                .w(full())
                .flex_row()
                .gap(2.0)
                .child(tile("fixed w(20)", palette()[3]).w(20.0))
                .child(tile("grow 1", palette()[0]).grow(1.0).basis(0.0))
                .child(tile("grow 2", palette()[1]).grow(2.0).basis(0.0)),
        );

        let wrap = frame(
            div()
                .w(full())
                .flex_row()
                .flex_wrap()
                .gap(2.0)
                .children((0..14).map(|i| tile(&format!("tag {i}"), palette()[i % 5]).id(i))),
        );

        let overlay = frame(
            div()
                .w(full())
                .h(20.0)
                .child(tile("content", t::surface_hi()).w(full()).h(full()))
                .child(
                    div()
                        .absolute()
                        .top(2.0)
                        .right(2.0)
                        .child(w::badge("absolute top/right").tone(Tone::Error)),
                ),
        );

        let limits = frame(
            div()
                .w(full())
                .flex_col()
                .gap(2.0)
                .child(tile("max_w(60)", palette()[0]).max_w(60.0))
                .child(
                    tile("min_w(50) + margin ml(6)", palette()[1])
                        .min_w(50.0)
                        .ml(6.0),
                )
                .child(tile("w_frac(0.5)", palette()[2]).w(frac(0.5))),
        );

        let strip = frame(
            div()
                .w(full())
                .flex_row()
                .gap(2.0)
                .overflow_x_scroll()
                .children(
                    (0..16).map(|i| tile(&format!("card {i}"), palette()[i % 5]).w(26.0).id(i)),
                ),
        );
        let vscroll = frame(
            div()
                .w(full())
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
            .child(w::button("Primary", Msg::Clicked))
            .child(
                w::button("Secondary", Msg::Clicked)
                    .tone(Tone::Neutral)
                    .soft(),
            )
            .child(w::button("Ghost", Msg::Clicked).tone(Tone::Neutral).ghost())
            .child(w::button("Danger", Msg::Clicked).tone(Tone::Error))
            .child(w::button("Disabled", Msg::Clicked).disabled(true))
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
            .child(w::progress(self.level as f32 / 10.0).tone(Tone::Accent))
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .gap(3.0)
                    .child(w::button("-", Msg::Level(-1)).tone(Tone::Neutral).soft())
                    .child(w::button("+", Msg::Level(1)).tone(Tone::Neutral).soft())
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
                    .child(w::slider(self.volume, |v, _| Msg::Volume(v)))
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
        let chip = |label: &str| {
            div()
                .bg(t::surface())
                .border(1.0)
                .border_color(t::border())
                .child(text(label.to_string()).text_color(t::text()))
        };
        let shorthand = div()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(4.0)
            .child(chip("p(2.0)").p(2.0).rounded(2.0))
            .child(chip("p(equal(2.0))").p(equal(2.0)).rounded(equal(2.0)))
            .child(chip("p((6.0, 2.0)) x,y").p((6.0, 2.0)).rounded(2.0))
            .child(chip("p((l,t,r,b))").p((8.0, 2.0, 2.0, 2.0)).rounded(2.0))
            .child(
                chip("rounded((tl,tr,br,bl))")
                    .p(3.0)
                    .rounded((8.0, 0.0, 8.0, 0.0)),
            )
            .child(
                chip("rounded((0,8,0,8))")
                    .p(3.0)
                    .rounded((0.0, 8.0, 0.0, 8.0)),
            );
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
                div().w(60.0).child(w::slider(self.fade, |v, _| Msg::Fade(v))),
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
                    .w(px(110.0))
                    .h(px(80.0))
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
                    .w(px(110.0))
                    .h(px(80.0))
                    .rounded_full()
                    .image_fit(F::Cover)
                    .tint(t::accent_hi()),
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
            .child(section("Padding & radius", "p()/m() take n, equal(n), (x, y) or (l, t, r, b); rounded() takes n, equal(n) or (tl, tr, br, bl).", shorthand))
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
                let is_cur = n == current;
                let b = w::button(n.clone(), Msg::UseTheme(n));
                if is_cur {
                    b
                } else {
                    b.tone(Tone::Neutral).soft()
                }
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
        let tonal =
            |label: &str, n: Tone| w::button(label.to_string(), Msg::Go(Page::Themes)).tone(n);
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
                "Button::tone(Tone::Accent) picks the fill and its -content text color",
                div()
                    .flex_row()
                    .flex_wrap()
                    .gap(2.0)
                    .child(tonal("secondary", Tone::Secondary))
                    .child(tonal("accent", Tone::Accent))
                    .child(tonal("neutral", Tone::Neutral))
                    .child(tonal("info", Tone::Info))
                    .child(tonal("success", Tone::Success))
                    .child(tonal("warning", Tone::Warning))
                    .child(w::button("error", Msg::Go(Page::Themes)).tone(Tone::Error)),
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
                ".text_color(..) / .tint(..); .size(n) resizes (rasterized crisp at any size)",
                row()
                    .children(palette.iter().map(|&c| {
                        gui::ui::icon(home.1.clone()).size(8.0).tint(c)
                    }))
                    .child(gui::ui::icon(home.1.clone()).size(4.0).text_color(t::text()))
                    .child(gui::ui::icon(home.1.clone()).size(6.0).text_color(t::text()))
                    .child(gui::ui::icon(home.1.clone()).size(12.0).text_color(t::text()))
                    .child(gui::ui::icon(redo.1.clone()).size(8.0).icon_rotate(90.0).text_color(t::text())),
            ))
            .child(section(
                "Buttons",
                "icon_button / button(..).icon(..): the icon recolors with hover, press and disabled",
                row()
                    .child(w::icon_button(home.1.clone(), Msg::Go(Page::Icons)).tone(Tone::Primary).variant(Variant::Solid))
                    .child(w::icon_button(pipette.1.clone(), Msg::Go(Page::Icons)).tone(Tone::Neutral).soft())
                    .child(w::icon_button(alert.1.clone(), Msg::Go(Page::Icons)).tone(Tone::Neutral).ghost())
                    .child(w::icon_button(alert.1.clone(), Msg::Go(Page::Icons)).tone(Tone::Error))
                    .child(w::icon_button(home.1.clone(), Msg::Go(Page::Icons)).tone(Tone::Neutral).soft().disabled(true))
                    .child(w::button("New folder", Msg::Go(Page::Icons)).icon(folder.1.clone()))
                    .child(w::button("Add image", Msg::Go(Page::Icons)).icon(image.1.clone()).tone(Tone::Neutral).soft()),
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
                        div().flex_row().child(w::button(if self.panel { "Hide" } else { "Show" }, Msg::Panel).tone(Tone::Neutral).soft()),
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
            w::button(label.to_string(), Msg::Win(a))
                .tone(Tone::Neutral)
                .soft()
        };
        let now = win.backdrop();
        // the current choice is drawn solid
        let pick = |label: &str, a: WinAct, on: bool| {
            let b = w::button(label.to_string(), Msg::Win(a)).tone(if on {
                Tone::Primary
            } else {
                Tone::Neutral
            });
            if on { b } else { b.soft() }
        };
        let tray_btn = |label: &str, a: TrayAct| {
            w::button(label.to_string(), Msg::Tray(a))
                .tone(Tone::Neutral)
                .soft()
        };
        let row = || div().flex_row().flex_wrap().gap(2.0);
        let capable = transparent_enabled();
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
                    .child(w::toggle(
                        "Shadow (frameless)",
                        win.has_undecorated_shadow(),
                        |on| Msg::Win(WinAct::Shadow(on)),
                    ))
                    .child(act("Minimize", WinAct::Minimize))
                    .child(act("Maximize", WinAct::Maximize))
                    .child(act("Restore", WinAct::Restore))
                    .child(act("Set title", WinAct::Title))
                    .child(w::button("Close", Msg::Win(WinAct::Close)).tone(Tone::Error)),
            ))
            .child(section(
                "Tray icon",
                "gui::core::tray() shows an icon with a tooltip and a native menu; App::tray_event gets clicks and menu picks. Click toggles the window; with \"Close hides\" the X button leaves the app running in the tray (Quit in its menu ends it).",
                row()
                    .child(tray_btn("Show tray icon", TrayAct::Show))
                    .child(tray_btn("Hide tray icon", TrayAct::Hide))
                    .child(tray_btn("Notify", TrayAct::Notify))
                    .child(w::toggle("Close hides window", self.close_hides, |on| {
                        Msg::Tray(TrayAct::CloseHides(on))
                    }))
                    .child(tray_btn("Hide window", TrayAct::HideWindow)),
            ))
            .child(section(
                "Backdrop",
                if capable {
                    "What is behind the window (Windows 11 22H2+ for the system materials). Clear paints no window color at all: only the elements themselves show, the desktop is visible everywhere else. The page background is transparent while a material is active."
                } else {
                    "Needs a composited window: the gallery starts with one unless GUI_TRANSPARENT=0 is set (PowerShell: Remove-Item Env:GUI_TRANSPARENT)."
                },
                row()
                    .child(pick("Opaque", WinAct::Backdrop(B::Opaque), !self.bare && now == B::Opaque))
                    .child(pick("Clear", WinAct::Clear, self.bare))
                    .child(pick("Mica", WinAct::Backdrop(B::Mica), !self.bare && now == B::Mica))
                    .child(pick("Acrylic", WinAct::Backdrop(B::Acrylic), now == B::Acrylic))
                    .child(pick("Mica Alt", WinAct::Backdrop(B::Tabbed), now == B::Tabbed))
            ))
            .child(section(
                "Shader effects",
                "gui::fx runs a WGSL function over the frame, Shadertoy style: register(name, source) once, then fx::set_screen(..) for the whole window or .effect(name) on one element. Move the pointer: the ripple follows it. A shader that does not compile is reported on stderr and skipped.",
                row()
                    .child(pick("Off", WinAct::Fx(None), self.fx.is_none()))
                    .child(pick("Ripple", WinAct::Fx(Some("ripple")), self.fx == Some("ripple")))
                    .child(pick("Vignette", WinAct::Fx(Some("vignette")), self.fx == Some("vignette")))
                    .child(
                        button("Pulse (300 ms on click)", Msg::Win(WinAct::Fx(self.fx)))
                            .effect_on_click(gui::fx::Effect::new("pulse").color(Color::hex(0x4D99FF))),
                    )
                    .child(
                        // the wrapper's padding leaves room for the squash and the overshoot
                        div().p(3.0).child(button("Bounce", Msg::Win(WinAct::Fx(self.fx)))).effect_on_click(
                            gui::fx::Effect::new("bounce").duration_ms(800.0),
                        ),
                    ),
            ))
    }

    /// Ids of the thumbnails that pass the filter.
    fn grid_hits(&self) -> Vec<usize> {
        let q = self.grid_filter.text().trim().to_lowercase();
        (0..self.names.len())
            .filter(|i| q.is_empty() || self.names[*i].contains(&q))
            .collect()
    }

    fn big_grid_page(&self, cx: &ViewCx) -> Element<Msg> {
        let all = self.grid_hits();
        let total = all.len();
        let pages = total.div_ceil(GRID_PAGE).max(1);
        let page = self.grid_page.min(pages - 1);
        let hits: Rc<Vec<usize>> = Rc::new(
            all.into_iter()
                .skip(page * GRID_PAGE)
                .take(GRID_PAGE)
                .collect(),
        );
        let (names, thumbs, pick) = (self.names.clone(), self.thumbs.clone(), self.grid_pick);
        let active = self.grid_active;
        let count = hits.len();
        let grid = {
            let hits = hits.clone();
            gui::prelude::virtual_grid(count, 112.0, 132.0, move |i| {
                let id = hits[i];
                let img = thumbs
                    .borrow_mut()
                    .entry(id)
                    .or_insert_with(|| make_thumb(id))
                    .clone();
                let picked = pick == Some(id);
                let cursor = active == Some(i);
                div()
                    .flex_col()
                    .items_center()
                    .gap(1.0)
                    .p(1.0)
                    .rounded(t::radius_field())
                    .border(if cursor { 2.0 } else { 0.0 })
                    .border_color(t::accent())
                    .bg(if picked {
                        t::accent().with_alpha(0.28)
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover(|s| s.bg(t::surface_hi()))
                    .transition(100.0)
                    .child(
                        gui::ui::image(img)
                            .w(px(96.0))
                            .h(px(96.0))
                            .rounded(t::radius_field()),
                    )
                    .child(
                        text(names[id].clone())
                            .nowrap()
                            .text_size(12.0)
                            .text_color(t::text()),
                    )
                    .on_click_with(move || Msg::GridGo(i))
            })
            .name("grid")
            .focusable()
            .active_cell(active)
            .on_cell_active(Msg::GridActive)
            .on_cell_activate(Msg::GridGo)
            .cell_gap(8.0, 8.0)
            .cell_stretch(true)
            .p(2.0)
            .w(full())
            .h(px((cx.height - 330.0).max(220.0)))
            .rounded(t::radius_box())
            .bg(t::surface_deep())
        };
        div()
            .flex_col()
            .gap(3.0)
            .child(w::heading("Big grid"))
            .child(w::muted(
                "3000 thumbnails in pages of 600, only the ones in view exist. Keys: / focuses \
                 the search box, arrows / PageUp / PageDown / Home / End move the cursor, Enter \
                 picks, Alt+Left / Alt+Right change the page, Esc leaves the box.",
            ))
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .gap(3.0)
                    .child(
                        w::text_input(&self.grid_filter, Msg::GridFilter)
                            .placeholder("Filter by name  ( / )")
                            .name("grid-search")
                            .width(280.0),
                    )
                    .child(w::muted(format!(
                        "{total} of {} shown, page {}/{pages}{}",
                        self.names.len(),
                        page + 1,
                        self.grid_pick
                            .map(|i| format!(", picked {}", self.names[i]))
                            .unwrap_or_default()
                    ))),
            )
            .child(grid)
    }

    /// The reference set: the same groups as the design reference (Buttons, Selection
    /// & Input, Navigation, Menus & Overlays, Feedback), built from the library's own widgets.
    fn liquid_page(&self) -> Element<Msg> {
        macro_rules! ico {
            ($n:literal) => {
                gui::icon_svg(include_str!(concat!("../assets/icons/", $n, ".svg")))
            };
        }
        let row = || div().flex_row().flex_wrap().items_center().gap(3.0);
        let col = || div().flex_col().gap(3.0);
        let group = |title: &str, sub: &str, body: Element<Msg>| {
            w::card(
                title.to_string(),
                div()
                    .flex_col()
                    .gap(3.0)
                    .child(w::muted(sub.to_string()))
                    .child(body),
            )
            .min_w(70.0)
            .flex_1()
        };
        let labeled = |cap: &str, el: Element<Msg>| {
            col()
                .items_center()
                .gap(1.0)
                .child(el)
                .child(w::muted(cap.to_string()))
        };
        let click = || Msg::Clicked;

        let buttons = group(
            "Buttons",
            "Controls that respond with fluid motion and depth.",
            col()
                .child(
                    row()
                        .child(labeled(
                            "Filled (Primary)",
                            w::button("Button", click()).into(),
                        ))
                        .child(labeled(
                            "Tinted",
                            w::button("Button", click()).soft().into(),
                        ))
                        .child(labeled(
                            "Plain",
                            w::button("Button", click())
                                .tone(Tone::Neutral)
                                .ghost()
                                .into(),
                        ))
                        .child(labeled(
                            "Icon Only",
                            w::icon_button(ico!("folder-plus"), click()).into(),
                        )),
                )
                .child(
                    row()
                        .child(labeled(
                            "Destructive",
                            w::button("Delete", click()).tone(Tone::Error).soft().into(),
                        ))
                        .child(labeled(
                            "Disabled",
                            w::button("Button", click())
                                .tone(Tone::Neutral)
                                .soft()
                                .disabled(true)
                                .into(),
                        ))
                        .child(labeled(
                            "Large",
                            w::button("Button", click())
                                .tone(Tone::Neutral)
                                .soft()
                                .sized(Size::Lg)
                                .into(),
                        )),
                )
                .into(),
        );

        let selection = group(
            "Selection & Input",
            "Common input controls.",
            col()
                .child(
                    row()
                        .child(labeled("On", w::toggle("", true, |_| Msg::Clicked).into()))
                        .child(labeled(
                            "Off",
                            w::toggle("", self.toggle, Msg::Toggle).into(),
                        ))
                        .child(labeled(
                            "Stepper",
                            w::stepper(self.level, Msg::Level).range(0, 10).into(),
                        )),
                )
                .child(labeled(
                    "Slider",
                    w::slider(self.volume, |v, _| Msg::Volume(v)).into(),
                ))
                .child(labeled(
                    "Segmented Control",
                    w::tabs(
                        ["All", "Photos", "Videos"],
                        self.segment.min(2),
                        Msg::Segment,
                    )
                    .into(),
                ))
                .child(
                    row()
                        .child(labeled(
                            "Text Field",
                            w::text_input(&self.name, Msg::Name).width(150.0).into(),
                        ))
                        .child(labeled(
                            "Search Field",
                            w::text_input(&self.size_text, Msg::Sample)
                                .width(150.0)
                                .into(),
                        )),
                )
                .child(
                    row()
                        .child(w::checkbox("Checkbox", true, |_| Msg::Clicked))
                        .child(w::checkbox("Checkbox", self.checks[1], |v| {
                            Msg::Check(1, v)
                        }))
                        .child(w::radio("Radio", self.radio == 0, Msg::Radio(0)))
                        .child(w::radio("Radio", self.radio == 1, Msg::Radio(1))),
                )
                .into(),
        );

        let navigation = group(
            "Navigation",
            "System navigation, floating above content.",
            col()
                .child(labeled(
                    "Tab Bar",
                    w::tab_bar(
                        [
                            (ico!("house"), "Home"),
                            (ico!("image-plus"), "Photos"),
                            (ico!("link-2"), "Links"),
                            (ico!("pipette"), "Library"),
                        ],
                        self.tab.min(3),
                        Msg::Tab,
                    )
                    .into(),
                ))
                .child(labeled(
                    "Toolbar (Actions)",
                    w::toolbar()
                        .child(
                            w::icon_button(ico!("link-2"), click())
                                .tone(Tone::Neutral)
                                .ghost(),
                        )
                        .child(
                            w::icon_button(ico!("folder-plus"), click())
                                .tone(Tone::Neutral)
                                .ghost(),
                        )
                        .child(
                            w::icon_button(ico!("ellipsis"), click())
                                .tone(Tone::Neutral)
                                .ghost(),
                        )
                        .into(),
                ))
                .child(labeled(
                    "Sidebar",
                    w::list_view(
                        ["All Files", "Recents", "Photos", "Deleted"],
                        Some(2),
                        4.0 * 12.0,
                        |_| Msg::Clicked,
                    )
                    .into(),
                ))
                .into(),
        );

        let menus = group(
            "Menus & Overlays",
            "Menus, popovers, sheets, and alerts.",
            row()
                .items_start()
                .child(labeled(
                    "Contextual Menu",
                    w::menu([
                        w::menu_item("Copy", click()),
                        w::menu_item("Share...", click()),
                        w::menu_item("Move to...", click()),
                        w::menu_item("Delete", click()),
                    ])
                    .width(36.0)
                    .into(),
                ))
                .child(labeled(
                    "Alert Dialog",
                    w::dialog(
                        "Delete Photo?",
                        w::muted("This photo will be permanently deleted from your library."),
                        click(),
                    )
                    .width(64.0)
                    .action(w::button("Cancel", click()).soft())
                    .action(w::button("Delete", click()).tone(Tone::Error).soft())
                    .into(),
                ))
                .into(),
        );

        let feedback = group(
            "Feedback & Utility",
            "Status, progress, and auxiliary UI.",
            col()
                .child(labeled(
                    "Progress Bar",
                    w::progress(self.level as f32 / 10.0).into(),
                ))
                .child(
                    row()
                        .child(labeled("Spinner", w::spinner().size(8.0).into()))
                        .child(labeled(
                            "Badges",
                            row()
                                .gap(2.0)
                                .child(w::badge("New").tone(Tone::Info))
                                .child(w::badge("12").tone(Tone::Neutral))
                                .child(w::badge("!").tone(Tone::Error))
                                .into(),
                        )),
                )
                .child(labeled(
                    "Notification Banner",
                    w::banner(
                        ico!("triangle-alert"),
                        "Update Available",
                        "A new version is ready to install.",
                    )
                    .on_close(click())
                    .into(),
                ))
                .child(
                    row()
                        .child(labeled("Tooltip", w::tooltip("This is a tooltip").into()))
                        .child(labeled(
                            "Disclosure Row",
                            w::disclosure_row("Details", click()).into(),
                        )),
                )
                .into(),
        );

        let more = group(
            "More components",
            "Search field, progress ring, color well, navigation bar, sheets and a calendar.",
            col()
                .child(w::search_field(&self.query, Msg::Query))
                .child(
                    row()
                        .child(labeled(
                            "Progress Ring",
                            w::progress_ring(self.level as f32 / 10.0).size(9.0).into(),
                        ))
                        .child(labeled(
                            "Color Well",
                            w::color_well(self.well, Msg::Well).into(),
                        )),
                )
                .child(w::nav_bar("Settings").back("Home", click()).action(
                    w::button("Done", click()).soft(),
                ))
                .child(
                    row()
                        .child(w::button("Action Sheet", Msg::ActionSheet(true)))
                        .child(w::button("Sheet", Msg::Sheet(true))),
                )
                .child(w::date_picker(self.day, Msg::Day))
                .into(),
        );

        div()
            .flex_col()
            .gap(4.0)
            .p(4.0)
            .overlay_if(self.action_open, || {
                w::action_sheet("Delete this photo?", Msg::ActionSheet(false))
                    .item("Delete", Msg::ActionSheet(false))
                    .destructive()
                    .item("Archive", Msg::ActionSheet(false))
                    .into_overlay()
            })
            .overlay_if(self.sheet_open, || {
                w::sheet(
                    w::muted("A half sheet: tap outside or the grabber to close."),
                    Msg::Sheet(false),
                )
                .into_overlay()
            })
            .child(w::heading("Reference set"))
            .child(w::muted("F12 saves a screenshot (gui-screenshot-N.png)."))
            .child(row().items_start().child(buttons).child(selection))
            .child(row().items_start().child(navigation).child(menus))
            .child(row().items_start().child(feedback).child(more))
            .into()
    }

    fn motion_page(&self) -> Element<Msg> {
        let btn =
            |label: &str, msg: Msg| w::button(label.to_string(), msg).tone(Tone::Neutral).soft();
        let pop = div()
            .flex_row()
            .items_center()
            .gap(4.0)
            .child(btn(if self.pop { "Hide" } else { "Show" }, Msg::Pop))
            .child(
                div()
                    .w(60.0)
                    .h(22.0)
                    .items_center()
                    .child(div().flex_row().children(self.pop.then(|| {
                        div()
                            .id("card")
                            .p(4.0)
                            .rounded(t::radius_box())
                            .bg(t::surface_hi())
                            .shadow_md()
                            .enter(Animation::pop_in(0.85, 180.0))
                            .exit(Animation::pop_out(0.85, 140.0))
                            .child(text("pop in / pop out").text_color(t::text()))
                    }))),
            );
        let list = div()
            .flex_col()
            .gap(2.0)
            .child(btn("Add item", Msg::ItemAdd))
            .child(
                div()
                    .flex_col()
                    .gap(2.0)
                    .w(70.0)
                    .children(self.items.iter().map(|id| {
                        let id = *id;
                        div()
                            .id(id)
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .h(9.0)
                            .px(3.0)
                            .rounded(t::radius_field())
                            .bg(t::surface_hi())
                            .hover(|s| s.bg(t::surface_hover()))
                            .transition(110.0)
                            .layout_transition(200.0)
                            .enter(Animation::slide_in(-12.0, 0.0, 200.0))
                            .exit(Animation::slide_out(24.0, 0.0, 180.0))
                            .exit_space(ExitSpace::Collapse)
                            .child(text(format!("Item {id}")).text_color(t::text()))
                            .child(
                                w::icon_button(gui::core::icon_svg(X_SVG), Msg::ItemRemove(id))
                                    .ghost()
                                    .h(7.0),
                            )
                    })),
            );
        let glide = div()
            .flex_col()
            .gap(2.0)
            .child(btn("Move", Msg::Glide))
            .child({
                let track = div()
                    .w(70.0)
                    .h(12.0)
                    .p(1.0)
                    .flex_row()
                    .items_center()
                    .rounded(t::radius_box())
                    .bg(t::surface_deep());
                let track = if self.glide {
                    track.justify_end()
                } else {
                    track
                };
                track.child(
                    div()
                        .id("box")
                        .size(10.0)
                        .rounded(t::radius_field())
                        .bg(t::accent())
                        .layout_transition(320.0),
                )
            });
        let dot = |on_color: Color, bounce: f32| {
            div().w(90.0).h(12.0).child(
                div()
                    .w(10.0)
                    .h(10.0)
                    .mt(1.0)
                    .ml(if self.spring { 78.0 } else { 0.0 })
                    .rounded(t::radius_box())
                    .bg(on_color)
                    .layout_transition(600.0)
                    .ease(Easing::spring(bounce)),
            )
        };
        let spring = div()
            .flex_row()
            .items_center()
            .gap(4.0)
            .child(btn("Toggle", Msg::Spring))
            .child(dot(t::accent(), 0.5))
            .child(dot(t::danger(), 0.0));
        // dynamic list: no per-row layout_transition, the container does it for all rows
        let shuffled = div()
            .flex_row()
            .items_center()
            .gap(4.0)
            .child(btn("Shuffle", Msg::Shuffle))
            .child(
                div()
                    .flex_row()
                    .gap(2.0)
                    .children_transition(450.0)
                    .ease(Easing::spring(0.3))
                    .children(self.shuffle.iter().map(|n| {
                        div()
                            .id(*n)
                            .w(10.0)
                            .h(10.0)
                            .items_center()
                            .justify_center()
                            .rounded(t::radius_box())
                            .bg(t::surface_hi())
                            .child(text(format!("{n}")).text_color(t::text()))
                    })),
            );
        let control = div()
            .flex_row()
            .items_center()
            .gap(3.0)
            .child(
                icon(gui::icon_svg(SPIN_SVG))
                    .size(8.0)
                    .text_color(t::accent())
                    .animate_manual("logo-spin", Animation::spin(900.0)),
            )
            .child(btn("Start", Msg::SpinCtl("start")))
            .child(btn("Pause", Msg::SpinCtl("pause")))
            .child(btn("Resume", Msg::SpinCtl("resume")))
            .child(btn("Restart", Msg::SpinCtl("restart")))
            .child(btn("Stop", Msg::SpinCtl("stop")))
            .child(btn("Slow", Msg::SpinCtl("slow")))
            .child(btn("Fast", Msg::SpinCtl("fast")))
            .child(btn("1x", Msg::SpinCtl("normal")))
            .child(btn("Reverse", Msg::SpinCtl("reverse")))
            .child(btn("Seek 450", Msg::SpinCtl("seek")))
            .child(w::muted(self.spin_note));
        // a marker placed from other elements' measured rects (rect_of)
        let names = ["Overview", "Activity", "Settings"];
        let at = |n: &str| gui::ui::rect_of(n);
        let mark = match (at("tabs-row"), at(&format!("tab-{}", self.motion_tab))) {
            (Some(row), Some(t)) => Some((t.x - row.x, t.w)),
            _ => None,
        };
        let mut tabs = div().flex_row().gap(2.0).name("tabs-row");
        if let Some((x, wd)) = mark {
            tabs = tabs.child(
                div()
                    .absolute()
                    .bottom(0.0)
                    .left(x / 4.0)
                    .w(px(wd))
                    .h(px(3.0))
                    .rounded(2.0)
                    .bg(t::accent())
                    .layout_transition(350.0)
                    .ease(Easing::spring(0.4)),
            );
        }
        for (i, n) in names.iter().enumerate() {
            tabs = tabs.child(
                div()
                    .px(3.0)
                    .py(2.0)
                    .name(format!("tab-{i}"))
                    .on_click(Msg::MotionTab(i))
                    .child(text(*n).text_color(if i == self.motion_tab {
                        t::text()
                    } else {
                        t::muted()
                    })),
            );
        }
        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Motion"))
            .child(w::muted(
                "Every widget moves a little by default (hover / press / focus washes, check and \
                 radio marks popping in, toggles gliding, chevrons turning, menus and dialogs \
                 scaling in). These are the building blocks.",
            ))
            .child(section(
                "Scale",
                "Animation::pop_in(from, ms) / pop_out(to, ms); Keyframe::scale(k) scales about the center.",
                pop,
            ))
            .child(section(
                "Exit space",
                "exit(..) + exit_space(ExitSpace::Collapse): the removed row fades away and its neighbours slide together (Hold keeps the gap until the exit ends). layout_transition(ms) on the rows makes the others glide.",
                list,
            ))
            .child(section(
                "Spring",
                ".ease(Easing::spring(bounce)) on a transition / layout_transition: bounce 0.5 (accent) overshoots and settles, 0 (red) lands softly without overshoot.",
                spring,
            ))
            .child(section(
                "Automatic sibling layout",
                ".children_transition(ms) on the container: every child glides when the others move or change. No layout_transition on the rows.",
                shuffled,
            ))
            .child(section(
                "Start / stop from code",
                "animate_manual(\"name\", animation) waits; gui::ui::animation(\"name\").start() / pause() / resume() / restart() / stop() drive it from update.",
                control,
            ))
            .child(section(
                "Measure elements",
                "gui::ui::rect_of(\"name\") -> Option<Rect>, like getBoundingClientRect: the underline is placed from the tab's and the row's measured rects (it lags the first frame by one) and glides with a spring.",
                tabs,
            ))
            .child(section(
                "Layout transition",
                ".layout_transition(ms): a box whose place changes after layout glides there instead of jumping.",
                glide,
            ))
    }

    fn sizes_page(&self) -> Element<Msg> {
        use gui::widgets::theme::Size;
        let row = |size: Size, name: &str| -> Element<Msg> {
            let sel = if matches!(size, Size::Md) { 1 } else { 0 };
            {
                div()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(3.0)
                    .child(w::muted(name.to_string()).w(10.0))
                    .child(w::button("Button", Msg::Clicked))
                    .child(
                        w::button("Secondary", Msg::Clicked)
                            .tone(Tone::Neutral)
                            .soft(),
                    )
                    .child(w::text_input(&self.size_text, Msg::Sample).width(120.0))
                    .child(
                        w::select(["One", "Two"])
                            .selected(sel)
                            .width(28.0)
                            .on_toggle(Msg::Clicked)
                            .on_pick(|_| Msg::Clicked),
                    )
                    .child(w::checkbox("Check", self.checks[0], |v| Msg::Check(0, v)))
                    .child(w::radio("Radio", self.radio == 0, Msg::Radio(0)))
                    .child(w::toggle("Toggle", self.toggle, Msg::Toggle))
                    .child(w::badge("badge"))
                    .child(div().w(40.0).child(w::slider(self.volume, |v, _| Msg::Volume(v))))
                    .sized(size)
            }
            .into()
        };
        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Sizes"))
            .child(w::muted(
                "Size::Xs .. Xl scale heights, paddings, boxes and text around the theme's own \
                 size (Metrics::size_scale, default 0.2 per step). Widgets read the ambient \
                 size: put .sized(Size::Lg) (or .density(1)) on any container, or set it once on \
                 the root.",
            ))
            .child(section(
                "Xs - Xl",
                "The same row of widgets at each size.",
                div()
                    .flex_col()
                    .gap(3.0)
                    .child(row(Size::Xs, "xs"))
                    .child(row(Size::Sm, "sm"))
                    .child(row(Size::Md, "md"))
                    .child(row(Size::Lg, "lg"))
                    .child(row(Size::Xl, "xl")),
            ))
            .child(section(
                "Tabs",
                "tabs(..).sized(Size::Sm) and .sized(Size::Lg); any container can do the same for everything inside it.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(w::tabs(["One", "Two", "Three"], 0, Msg::Tab).sized(Size::Sm))
                    .child(w::tabs(["One", "Two", "Three"], 1, Msg::Tab).sized(Size::Lg)),
            ))
    }

    fn ranges_page(&self) -> Element<Msg> {
        use gui::widgets::theme::Size;
        use gui::widgets::{Float, Pips, RangeFill, range_slider};
        let r = &self.ranges;
        let show = |v: &RangeValue| {
            w::muted(format!(
                "{:?}",
                v.values()
                    .iter()
                    .map(|x| (x * 100.0).round() / 100.0)
                    .collect::<Vec<_>>()
            ))
        };
        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Range sliders"))
            .child(w::muted(format!(
                "Commits so far: {} (on_change's second argument is true when a drag is released or a key steps). \
                 One RangeValue per slider in your state; handles, pips and value bubbles like \
                 svelte-range-slider-pips. Drag a handle, click the rail, or Tab to a handle and \
                 use arrows / PageUp / PageDown / Home / End.",
                self.range_commits
            )))
            .child(section(
                "Single handle",
                "range(0, 100).step(5), bubble while dragging.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        range_slider(&r[0], |v, c| Msg::Range(0, v, c))
                            .range(0.0, 100.0)
                            .step(5.0),
                    )
                    .child(show(&r[0])),
            ))
            .child(section(
                "Range with pips",
                "Two handles, a filled bar between them, arrows with their values every 25, bubbles always on.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        range_slider(&r[1], |v, c| Msg::Range(1, v, c))
                            .range(0.0, 100.0)
                            .step(5.0)
                            .pips(Pips::Labeled)
                            .pip_step(25.0)
                            .float(Float::Always)
                            .format(|v| format!("{v:.0}%")),
                    )
                    .child(show(&r[1])),
            ))
            .child(section(
                "Three handles, pushy",
                "A handle that meets its neighbour shoves it. No fill; an arrow every 10 (click one: the nearest handle goes there).",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        range_slider(&r[2], |v, c| Msg::Range(2, v, c))
                            .range(0.0, 100.0)
                            .step(1.0)
                            .pushy(true)
                            .pips(Pips::Steps)
                            .pip_step(10.0)
                            .color(rgb(0xf43f5e))
                            .segment_colors(vec![
                                rgb(0x22c55e),
                                rgb(0x84cc16),
                                rgb(0xf59e0b),
                                rgb(0xef4444),
                            ]),
                    )
                    .child(show(&r[2])),
            ))
            .child(section(
                "Decimals and sizes",
                "Fractions with step 0.5, in Sm and Lg.",
                div()
                    .flex_col()
                    .gap(3.0)
                    .child(
                        range_slider(&r[3], |v, c| Msg::Range(3, v, c))
                            .range(0.0, 10.0)
                            .step(0.5)
                            .sized(Size::Sm)
                            .pips(Pips::Ends)
                            .format(|v| format!("{v:.1}")),
                    )
                    .child(
                        range_slider(&r[4], |v, c| Msg::Range(4, v, c))
                            .range(0.0, 100.0)
                            .sized(Size::Lg)
                            .fill(RangeFill::Max),
                    ),
            ))
            .child(section(
                "A big range with a few stops",
                "0 to 4096 in steps of 5, with arrows only at the stops [0, 1872, 2497, 4096]: a click on an arrow moves the nearest handle there, Shift+drag pulls onto a stop, hover shows the value. No mark per step, so it stays cheap.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        range_slider(&r[7], |v, c| Msg::Range(7, v, c))
                            .range(0.0, 4096.0)
                            .step(5.0)
                            .stops(vec![0.0, 1872.0, 2497.0, 4096.0])
                            .pips(Pips::Stops),
                    )
                    .child(show(&r[7])),
            ))
            .child(section(
                "Stops and track colors",
                ".stops([0, 12, 30, 58, 100]): drag freely, hold Shift to be pulled onto stops (arrow keys step between them). left_color / center_color / right_color paint the three parts of the bar.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        range_slider(&r[6], |v, c| Msg::Range(6, v, c))
                            .stops(vec![0.0, 12.0, 30.0, 58.0, 100.0])
                            .pips(Pips::Labeled)
                            .float(Float::Always)
                            .left_color(rgb(0x22c55e))
                            .center_color(rgb(0xf59e0b))
                            .right_color(rgb(0xef4444))
                            .handle_color(rgb(0xf59e0b)),
                    )
                    .child(show(&r[6])),
            ))
            .child(section(
                "Disabled",
                ".disabled(true)",
                range_slider(&r[5], |v, c| Msg::Range(5, v, c))
                    .range(0.0, 1.0)
                    .step(0.1)
                    .disabled(true),
            ))
    }

    fn fonts_page(&self) -> Element<Msg> {
        let sample = self.sample.text().to_string();
        let size = self.font_size;
        let line = |label: &str, el: Element<Msg>| {
            div()
                .flex_row()
                .items_center()
                .gap(4.0)
                .child(div().w(34.0).child(w::muted(label.to_string())))
                .child(el)
        };
        let t = |s: &str| text(s.to_string()).text_size(size).text_color(t::text());
        let system = div()
            .flex_col()
            .gap(2.0)
            .child(line("Segoe UI", t(&sample)))
            .child(line("light", t(&sample).font_light()))
            .child(line("semibold", t(&sample).font_semibold()))
            .child(line("bold", t(&sample).font_bold()))
            .child(line("italic", t(&sample).italic()))
            .child(line("Consolas", t(&sample).font_family("Consolas")))
            .child(line("Georgia", t(&sample).font_family("Georgia")))
            .child(line(
                "Cascadia",
                t(&sample).font_family("Cascadia Mono").font_bold(),
            ));
        // a font family on a container is inherited by everything inside, until overridden
        let inherited = div()
            .flex_col()
            .gap(1.0)
            .font_family("Georgia")
            .child(text("Set once on the container ...").text_color(t::text()))
            .child(
                text("... bold and italic overlay it ...")
                    .font_bold()
                    .italic()
                    .text_color(t::text()),
            )
            .child(
                text("... and a child can switch family.")
                    .font_family("Consolas")
                    .text_color(t::text()),
            );
        let loaded = if self.fonts.is_empty() {
            div().child(w::muted(
                "No files yet: put .ttf / .otf files into examples/gallery/assets/fonts/ and \
                 restart; they are loaded with gui::font::load and listed here.",
            ))
        } else {
            div()
                .flex_col()
                .gap(2.0)
                .children(self.fonts.iter().map(|f| {
                    let mut sample = t(&sample).font_family(&f.family).font_weight(f.weight);
                    if f.italic {
                        sample = sample.italic();
                    }
                    line(&f.weight.to_string(), sample).child(w::muted(f.family.clone()))
                }))
        };
        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Fonts"))
            .child(w::muted(
                "font_family / font_weight / italic are style properties, inherited like \
                 text_color. gui::font::load(bytes) registers a TTF / OTF for this process \
                 (nothing is installed); then use the family it returns.",
            ))
            .child(section(
                "Sample",
                "Edits every line below.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(w::text_input(&self.sample, Msg::Sample).width(420.0))
                    .child(
                        div()
                            .flex_row()
                            .items_center()
                            .gap(3.0)
                            .child(div().w(60.0).child(w::slider(
                                (self.font_size - 10.0) / 38.0,
                                |v, _| Msg::FontSize(v),
                            )))
                            .child(w::muted(format!("{} px", self.font_size))),
                    ),
            ))
            .child(section(
                "Installed fonts",
                ".font_family(\"Consolas\"), .font_light(), .font_semibold(), .font_bold(), .italic(). \
                 Weights need a family that has them, else Windows picks the nearest or synthesizes.",
                system,
            ))
            .child(section(
                "Inheritance",
                "Each property overlays the parent's face; unset ones pass through.",
                inherited,
            ))
            .child(section(
                "Loaded from assets/fonts",
                "gui::font::load_file(path) / load(include_bytes!(..)) -> LoadedFont { family, weight, italic }.",
                loaded,
            ))
            .child(section(
                "Text input",
                "Inputs carry their own font (they measure it for the caret).",
                w::text_input(&self.sample, Msg::Sample)
                    .font_family("Consolas")
                    .width(420.0),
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
                        let b = w::button(name.to_string(), Msg::Site(i)).id(i);
                        if i == self.site { b } else { b.tone(Tone::Neutral).soft() }
                    })),
            )
            .child(w::webview(SITES[self.site].1).w(full()).h(120.0))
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
                "Color picker",
                "w::color_picker(&colors, Msg::Colors): click a slot, then drag the square and strip or click a swatch. Predefined colors come from .palette([..]); picked ones are remembered.",
                w::color_picker(&self.colors, Msg::Colors).palette([
                    Color::hex(0x5b2a2a),
                    Color::hex(0x0b3d0b),
                    Color::hex(0xe6e6e6),
                    Color::hex(0xc26a00),
                    Color::hex(0x1634d3),
                ]),
            ))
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
                            .name("name")
                            .on_submit(Msg::Submit)
                            .width(320.0),
                    )
                    .child(w::muted(format!("submitted: {}", self.submitted)))
                    .child(
                        w::text_input(&self.search, Msg::Search)
                            .placeholder("Fills the row")
                            .name("search"),
                    )
                    .child(
                        w::text_input(&TextField::new("read only for now"), |_| Msg::Clicked)
                            .disabled(true)
                            .width(320.0),
                    ),
            ))
            .child(section(
                "Focus",
                "autofocus(true) takes focus when the input newly appears or is toggled visible \
                 (not on every rebuild). set_focus(name) focuses a field named with focus_name.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        div()
                            .flex_row()
                            .flex_wrap()
                            .gap(2.0)
                            .child(
                                w::button(
                                    if self.focus_demo {
                                        "Hide field"
                                    } else {
                                        "Show field"
                                    },
                                    Msg::FocusDemo,
                                )
                                .tone(Tone::Neutral)
                                .soft(),
                            )
                            .child(
                                w::button("Focus name field", Msg::Focus("name"))
                                    .tone(Tone::Neutral)
                                    .soft(),
                            )
                            .child(
                                w::button("Focus search field", Msg::Focus("search"))
                                    .tone(Tone::Neutral)
                                    .soft(),
                            ),
                    )
                    .children(self.focus_demo.then(|| {
                        w::text_input(&self.search, Msg::Search)
                            .placeholder("I take focus when shown")
                            .autofocus(true)
                            .width(320.0)
                    })),
            ))
            .child(section(
                "Text area",
                "Wraps at the box width, scrolls with the caret, Up/Down keep the column.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(w::text_area(&self.bio, Msg::Bio).width(area_w).rows(5))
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
            .child(w::badge("info").tone(Tone::Info))
            .child(w::badge("success").tone(Tone::Success))
            .child(w::badge("warning").tone(Tone::Warning))
            .child(w::badge("error").tone(Tone::Error));

        let avatars = div()
            .flex_row()
            .items_center()
            .gap(3.0)
            .child(w::avatar("S").diameter(6.0).tone(Tone::Accent))
            .child(w::avatar("MK").diameter(8.0).tone(Tone::Info))
            .child(w::avatar("JD").diameter(11.0).tone(Tone::Success))
            .child(w::avatar("XL").diameter(14.0).tone(Tone::Warning));

        let bars = div()
            .flex_col()
            .gap(3.0)
            .child(w::progress(0.2).tone(Tone::Accent))
            .child(w::progress(0.55).tone(Tone::Success))
            .child(w::progress(0.9).tone(Tone::Warning));

        let seps = div().flex_col().gap(3.0).child(w::separator()).child(
            div()
                .h(8.0)
                .flex_row()
                .items_center()
                .gap(3.0)
                .child(w::label("Left"))
                .child(w::separator().vertical())
                .child(w::label("Middle"))
                .child(w::separator().vertical())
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
                ["Overview", "Details", "Settings"],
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
        let list = w::list_view(items, self.picked, 40.0, Msg::Pick);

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
                w::table(["Name", "Status", "Score", "Date"])
                    .rows(rows)
                    .weights([2.0, 1.0, 1.0, 1.0]),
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
        let select = w::select(options)
            .selected(self.select)
            .open(self.select_open)
            .width(44.0)
            .on_toggle(Msg::SelectToggle)
            .on_pick(Msg::SelectPick);

        let menu_btn = w::button("Actions", Msg::Clicked)
            .tone(Tone::Neutral)
            .soft()
            .on_click(Msg::MenuToggle)
            .overlay_if(self.menu_open, || {
                gui::ui::Overlay::new(
                    w::menu([
                        w::menu_item("Rename", Msg::MenuPick("rename")),
                        w::menu_item("Duplicate", Msg::MenuPick("duplicate")),
                        w::menu_item("Archive", Msg::MenuPick("archive")),
                    ])
                    .width(36.0),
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
                w::button("Open dialog", Msg::Clicked).on_click(Msg::Dialog(true)),
            ))
            .child(section(
                "Toasts",
                "gui::toast(..) from update: bottom-right stack, auto-dismiss, pauses on hover, click to dismiss. A keyed toast is replaced in place.",
                div()
                    .flex_row()
                    .flex_wrap()
                    .gap(2.0)
                    .child(w::button("Info", Msg::Clicked).tone(Tone::Neutral).soft().on_click(Msg::Toast(0)))
                    .child(w::button("Success", Msg::Clicked).tone(Tone::Neutral).soft().on_click(Msg::Toast(1)))
                    .child(w::button("Warning", Msg::Clicked).tone(Tone::Neutral).soft().on_click(Msg::Toast(2)))
                    .child(w::button("Error", Msg::Clicked).tone(Tone::Neutral).soft().on_click(Msg::Toast(3)))
                    .child(w::button("With action", Msg::Clicked).tone(Tone::Neutral).soft().on_click(Msg::Toast(4)))
                    .child(w::button("Start sync", Msg::Clicked).tone(Tone::Neutral).ghost().on_click(Msg::Toast(5)))
                    .child(w::button("Stop sync", Msg::Clicked).tone(Tone::Neutral).ghost().on_click(Msg::Toast(6))),
            ))
    }

    /// Rows of the Sync page's virtual list: indices below `sync_virt_count` whose
    /// name matches the filter text.
    fn sync_virt_hits(&self) -> Vec<usize> {
        let q = self.sync_virt_filter.text().to_lowercase();
        (0..self.sync_virt_count)
            .filter(|i| q.is_empty() || thumb_name(*i).contains(&q))
            .collect()
    }

    /// The rebuild path itself, exercised through the public API: every control here
    /// sends a message, `view()` runs again, and the retained tree from the last build
    /// is patched in place (`Retained::sync` in gui-ui) — unchanged subtrees keep their
    /// taffy layout and text lines, removed ones are detached (not freed, which taffy's
    /// cached hoisted-children lists would not survive) and reclaimed wholesale once
    /// 4096 of them pile up. Watch state that must survive rebuilds: scroll position,
    /// focus and caret, hover, list order and overlay anchors.
    fn sync_page(&self) -> Element<Msg> {
        let btn = |label: &str, msg: Msg| {
            w::button(label.to_string(), msg).tone(Tone::Neutral).soft()
        };
        let exit_space = match self.sync_exit {
            0 => ExitSpace::Collapse,
            1 => ExitSpace::Hold,
            _ => ExitSpace::Release,
        };
        let exit_name = ["Collapse", "Hold", "Release"][self.sync_exit];
        let exit_label = format!("Exit space: {exit_name}");
        let comp_label = format!("Swap kind (now {})", self.sync_comp_kind);

        // -- dynamic list, explicit ids -------------------------------------------
        let list_rows: Vec<Element<Msg>> = self
            .sync_items
            .iter()
            .map(|id| {
                let id = *id;
                div()
                    .id(id)
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(9.0)
                    .px(3.0)
                    .rounded(t::radius_field())
                    .bg(t::surface_hi())
                    .hover(|s| s.bg(t::surface_hover()))
                    .transition(110.0)
                    .layout_transition(200.0)
                    .enter(Animation::slide_in(-12.0, 0.0, 200.0))
                    .exit(Animation::slide_out(24.0, 0.0, 180.0))
                    .exit_space(exit_space)
                    .child(text(format!("Item {id}")).text_color(t::text()))
                    .child(
                        w::icon_button(gui::core::icon_svg(X_SVG), Msg::SyncRemove(id))
                            .ghost()
                            .h(7.0),
                    )
            })
            .collect();
        let list = div()
            .flex_col()
            .gap(2.0)
            .w(80.0)
            .h(px(170.0))
            .p(1.0)
            .rounded(t::radius_box())
            .bg(t::surface_deep())
            .overflow_y_scroll()
            .children(list_rows)
            .children(self.sync_items.is_empty().then(|| {
                w::muted("(empty: the container is childless in the layout tree)")
            }));

        // -- stress slider: one rebuild per pointer move ---------------------------
        let stress_rows: Vec<Element<Msg>> = self
            .sync_items
            .iter()
            .take(12)
            .map(|id| {
                let id = *id;
                let v = self.sync_value * (id % 7 + 1) as f32;
                div()
                    .id(("stress", id))
                    .flex_row()
                    .items_center()
                    .gap(2.0)
                    .child(text(format!("Item {id}")).text_color(t::text()).nowrap())
                    .child(
                        div()
                            .w(px((140.0 * v).clamp(2.0, 220.0)))
                            .h(1.5)
                            .rounded_full()
                            .bg(t::accent().with_alpha(0.85)),
                    )
                    .child(w::muted(format!("{v:.2}")))
            })
            .collect();

        // -- kind swap through component() + cascade through ancestors -------------
        let comp_kind = self.sync_comp_kind;
        let comp = component(move |cx: &WidgetCx| {
            let size = cx.text_size().unwrap_or(13.0);
            let fg = if cx.disabled() { t::muted() } else { t::text() };
            match comp_kind {
                0 => text("kind 0: a bare text leaf")
                    .text_size(size)
                    .text_color(fg)
                    .nowrap(),
                1 => div()
                    .px(2.0)
                    .py(1.0)
                    .rounded(t::radius_field())
                    .bg(t::surface_hi())
                    .child(
                        text("kind 1: a div subtree")
                            .text_size(size)
                            .text_color(fg)
                            .nowrap(),
                    ),
                _ => SyncChip {
                    label: "kind 2: a custom Widget".into(),
                    kind: 2,
                }
                .build()
                .into(),
            }
        })
        .id("sync-comp");
        let cascade_box = div()
            .flex_col()
            .gap(2.0)
            .p(2.0)
            .rounded(t::radius_box())
            .bg(t::surface_deep())
            .text_size(if self.sync_big_text { 20.0 } else { 13.0 })
            .density(self.sync_density)
            .disabled(self.sync_disabled)
            .provide(self.sync_rebuilds)
            .child(comp)
            .child(
                SyncChip {
                    label: "chip".into(),
                    kind: 1,
                }
                .build(),
            )
            .child(w::muted(
                "the chip reads density + the provided rebuild counter from WidgetCx",
            ));

        // -- virtual list -----------------------------------------------------------
        let hits: Rc<Vec<usize>> = Rc::new(self.sync_virt_hits());
        let hits_count = hits.len();
        let active = self.sync_virt_active;
        let menu_row = self.sync_virt_menu;
        let hits_for_grid = hits.clone();
        let virt_list = {
            let hits = hits.clone();
            virtual_list(hits.len(), 36.0, move |i| {
                let id = hits[i];
                let cursor = active == Some(i);
                div()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(2.0)
                    .border(if cursor { 2.0 } else { 0.0 })
                    .border_color(t::accent())
                    .bg(if cursor {
                        t::accent().with_alpha(0.18)
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover(|s| s.bg(t::surface_hi()))
                    .transition(100.0)
                    .child(
                        text(format!("{i} · {}", thumb_name(id)))
                            .nowrap()
                            .text_color(t::text()),
                    )
                    .child(
                        w::button("Menu", Msg::Clicked)
                            .tone(Tone::Neutral)
                            .ghost()
                            .h(7.0)
                            .on_click(Msg::SyncVirtMenu(Some(i)))
                            .overlay_if(menu_row == Some(i), || {
                                gui::ui::Overlay::new(
                                    w::menu([
                                        w::menu_item(
                                            "Rename",
                                            Msg::SyncMenuPick("cell rename"),
                                        ),
                                        w::menu_item(
                                            "Duplicate",
                                            Msg::SyncMenuPick("cell duplicate"),
                                        ),
                                        w::menu_item("Delete", Msg::SyncVirtMenu(None)),
                                    ])
                                    .width(36.0),
                                    gui::ui::Placement::BelowEnd,
                                )
                                .on_dismiss(Msg::SyncVirtMenu(None))
                            }),
                    )
                    .on_click_with(move || Msg::SyncVirtActivate(i))
            })
            .row_heights(|i| 34.0 + (i % 3) as f32 * 8.0)
            .overscan(3)
            .name("sync-virt")
            .focusable()
            .active_cell(active)
            .on_cell_active(Msg::SyncVirtActive)
            .on_cell_activate(Msg::SyncVirtActivate)
            .h(px(300.0))
            .rounded(t::radius_box())
            .bg(t::surface_deep())
            .border(1.0)
            .border_color(t::border())
        };

        // -- virtual grid ------------------------------------------------------------
        let virt_grid = {
            let hits = hits_for_grid.clone();
            virtual_grid(hits.len().min(48), 96.0, 64.0, move |i| {
                let id = hits[i];
                div()
                    .rounded(t::radius_field())
                    .border(1.0)
                    .border_color(t::border())
                    .bg(palette()[i % 5].with_alpha(0.35))
                    .items_center()
                    .justify_center()
                    .child(text(format!("#{id}")).text_color(t::text()))
            })
            .cell_gap(6.0, 6.0)
            .cell_stretch(true)
            .h(px(170.0))
        };

        // -- overlays over the churning tree ------------------------------------------
        let menu_btn = w::button("Actions", Msg::Clicked)
            .tone(Tone::Neutral)
            .soft()
            .on_click(Msg::SyncMenu)
            .overlay_if(self.sync_menu_open, || {
                gui::ui::Overlay::new(
                    w::menu([
                        w::menu_item("Rename", Msg::SyncMenuPick("rename")),
                        w::menu_item("Duplicate", Msg::SyncMenuPick("duplicate")),
                        w::menu_item("Archive", Msg::SyncMenuPick("archive")),
                    ])
                    .width(36.0),
                    gui::ui::Placement::BelowEnd,
                )
                .on_dismiss(Msg::SyncMenu)
            });

        div()
            .flex_col()
            .gap(4.0)
            .child(w::heading("Sync / rebuild"))
            .child(w::muted(
                "Everything on this page forces a view() rebuild; the retained tree is \
                 patched in place instead of rebuilt from scratch. Unchanged subtrees \
                 keep their layout and text lines; removed ones are detached and \
                 reclaimed in bulk past 4096. Scroll, focus, hover and overlay anchors \
                 are keyed by node identity and survive every rebuild below.",
            ))
            .child(
                div()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(2.0)
                    .child(w::badge(format!("{} items", self.sync_items.len())).tone(Tone::Accent))
                    .child(w::badge(format!("{} sync rebuilds", self.sync_rebuilds)))
                    .child(w::badge(format!("virt: {hits_count} rows"))),
            )
            .child(section(
                "Dynamic list (explicit ids)",
                "Add / remove / clear / refill / reverse / shuffle. Rows carry .id(..), \
                 layout_transition and enter/exit animations; removed rows hold or \
                 collapse their space per ExitSpace. Scroll down, then churn: the \
                 scroll position stays put.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        div()
                            .flex_row()
                            .flex_wrap()
                            .gap(2.0)
                            .child(btn("Add", Msg::SyncAdd))
                            .child(btn("Clear", Msg::SyncClear))
                            .child(btn("Refill", Msg::SyncRefill))
                            .child(btn("Reverse", Msg::SyncReverse))
                            .child(btn("Shuffle", Msg::SyncShuffle))
                            .child(btn("Churn 40", Msg::SyncChurn))
                            .child(btn(&exit_label, Msg::SyncExit)),
                    )
                    .child(list),
            ))
            .child(section(
                "Stress slider (rebuild per move)",
                "Drag: each move rebuilds the view and patches the rows below — text \
                 and widths are recomputed only where the value actually changed them.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        div().w(90.0).child(
                            w::slider(self.sync_value, |v, _| Msg::SyncSlider(v))
                                .range(0.0, 1.0),
                        ),
                    )
                    .child(div().flex_col().gap(1.0).children(stress_rows)),
            ))
            .child(section(
                "Kind swap + cascade (component / Widget / provide)",
                "component() returns a text leaf, a div subtree, then a custom Widget \
                 under one stable key — the retained node is replaced when the kind \
                 changes. The box below cascades text_size, density and disabled from \
                 the ancestor, and provides the rebuild counter the chip reads.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        div()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(2.0)
                            .child(btn(&comp_label, Msg::SyncComp))
                            .child(btn("Density −", Msg::SyncDensity(-1)))
                            .child(btn("Density +", Msg::SyncDensity(1)))
                            .child(btn(
                                if self.sync_big_text {
                                    "Text size: 20"
                                } else {
                                    "Text size: 13"
                                },
                                Msg::SyncBigText,
                            ))
                            .child(w::checkbox(
                                "Disable subtree",
                                self.sync_disabled,
                                Msg::SyncDisabled,
                            )),
                    )
                    .child(cascade_box),
            ))
            .child(section(
                "Focus retention",
                "Type in the field, then press Add / Shuffle / Churn above: text, caret \
                 and keyboard focus stay (identity is keyed, not position-based). \
                 autofocus is free to move focus only when the field (re)appears.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        w::text_input(&self.sync_field, Msg::SyncField)
                            .placeholder("survives every rebuild")
                            .name("sync-field")
                            .autofocus(self.sync_autofocus)
                            .width(320.0),
                    )
                    .child(
                        div()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(2.0)
                            .child(
                                w::button("Focus field", Msg::Focus("sync-field"))
                                    .tone(Tone::Neutral)
                                    .soft(),
                            )
                            .child(w::checkbox(
                                "autofocus",
                                self.sync_autofocus,
                                Msg::SyncAutofocus,
                            )),
                    ),
            ))
            .child(section(
                "Virtual list (cells realized on demand)",
                "Only visible rows exist as elements. Variable row heights, overscan, \
                 a keyboard cursor (click the list, arrows + Enter), a per-cell menu \
                 overlay, and counts down to 0 — the empty-list case that used to \
                 leave a stale layout cache behind.",
                div()
                    .flex_col()
                    .gap(2.0)
                    .child(
                        div()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(2.0)
                            .child(
                                w::text_input(&self.sync_virt_filter, Msg::SyncVirtFilter)
                                    .placeholder("Filter rows (e.g. beach_01)")
                                    .width(280.0),
                            )
                            .child(btn("0 rows", Msg::SyncVirtCount(0)))
                            .child(btn("37", Msg::SyncVirtCount(37)))
                            .child(btn("500", Msg::SyncVirtCount(500)))
                            .child(btn("5000", Msg::SyncVirtCount(5000)))
                            .child(w::muted(format!(
                                "{} of {} shown{}",
                                hits_count,
                                self.sync_virt_count,
                                active
                                    .map(|i| format!(", cursor at {i}"))
                                    .unwrap_or_default()
                            ))),
                    )
                    .child(virt_list),
            ))
            .child(section(
                "Virtual grid",
                "Same realization, two axes: cell_gap + cell_stretch, first 48 hits.",
                virt_grid,
            ))
            .child(section(
                "Overlays while the tree churns",
                "Open the menu or dialog, then Add / Shuffle the list: overlay layers \
                 are matched to their anchors across rebuilds and stay put. The \
                 dialog traps Tab and returns focus when closed.",
                div()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(3.0)
                    .child(menu_btn)
                    .child(
                        w::button("Open dialog", Msg::Clicked)
                            .tone(Tone::Neutral)
                            .soft()
                            .on_click(Msg::SyncDialog(true)),
                    )
                    .child(w::muted(format!("last action: {}", self.last_action))),
            ))
            .overlay_if(self.sync_dialog_open, || {
                w::dialog(
                    "Sync dialog",
                    w::muted("Modal layer matched by anchor across rebuilds. Esc or a click outside closes."),
                    Msg::SyncDialog(false),
                )
                .action(
                    w::button("Cancel", Msg::SyncDialog(false))
                        .tone(Tone::Neutral)
                        .soft(),
                )
                .action(w::button("Close", Msg::SyncDialog(false)).tone(Tone::Error))
                .into_overlay()
            })
    }

    fn responsive_page(&self, cx: &ViewCx) -> Element<Msg> {
        let cols = match cx.breakpoint() {
            Breakpoint::Xs => 1,
            Breakpoint::Sm => 2,
            Breakpoint::Md => 3,
            _ => 4,
        };
        let cards: Vec<Element<Msg>> = (0..12)
            .map(|i| w::card(format!("Card {}", i + 1), w::muted("Breakpoint columns")).into())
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
                    .grow(1.0)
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
                                w::badge(format!("{:?}+", b))
                                    .tone(if on { Tone::Success } else { Tone::Neutral })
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
                            .then(|| w::badge("Visible at Lg and up").tone(Tone::Accent)),
                    ),
            ))
    }
}

/// A custom widget for the Sync page: the same value renders as a bare text leaf, a
/// pill, or a dot-and-text row depending on `kind` (a kind swap under one key when the
/// page cycles it), reading the cascade (`text_size`, `disabled`, `density`) and a
/// provided `u32` (the page's rebuild counter) from `WidgetCx`.
struct SyncChip {
    label: String,
    kind: u8,
}

impl Widget<Msg> for SyncChip {
    fn view(self, cx: &WidgetCx) -> Element<Msg> {
        let size = cx.text_size().unwrap_or(13.0);
        let fg = if cx.disabled() { t::muted() } else { t::text() };
        let label = match cx.get::<u32>() {
            Some(n) => format!("{} · #{}", self.label, *n),
            None => self.label.clone(),
        };
        let text = text(label).text_size(size).text_color(fg).nowrap();
        match self.kind {
            0 => text,
            1 => div()
                .px(2.0 + cx.density().max(0) as f32)
                .py(0.5)
                .rounded_full()
                .bg(t::accent().with_alpha(0.25))
                .child(text),
            _ => div()
                .flex_row()
                .items_center()
                .gap(1.5)
                .child(div().size(2.0).rounded_full().bg(t::accent()))
                .child(text),
        }
    }
}

/// Load every .ttf / .otf in assets/fonts (next to this example's sources) before the window
/// opens, so the Fonts page can use them.
fn load_fonts() -> Vec<gui::font::LoadedFont> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            matches!(
                p.extension().and_then(|x| x.to_str()),
                Some("ttf" | "otf" | "TTF" | "OTF")
            )
        })
        .collect();
    files.sort();
    files.iter().filter_map(gui::font::load_file).collect()
}

const X_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M18 6 6 18M6 6l12 12"/></svg>"#;

fn tray_spec() -> TraySpec {
    TraySpec::new(TrayIcon::svg(TRAY_SVG, rgb(0x818cf8)), "gui gallery").menu(vec![
        TrayItem::new(1, "Show window"),
        TrayItem::new(2, "Hide window"),
        TrayItem::separator(),
        TrayItem::new(3, "Quit"),
    ])
}

/// The gallery's window is composited unless `GUI_TRANSPARENT=0` (or `false`).
fn transparent_enabled() -> bool {
    std::env::var("GUI_TRANSPARENT").map_or(true, |v| !matches!(v.trim(), "0" | "false" | "no"))
}

fn main() {
    gui::fx::register("ripple", gui::fx::examples::RIPPLE);
    gui::fx::register("vignette", gui::fx::examples::VIGNETTE);
    gui::fx::register("pulse", gui::fx::examples::PULSE);
    gui::fx::register("bounce", gui::fx::examples::BOUNCE);
    // shown from the start (the Window page can hide / show it again)
    gui::core::tray().show(tray_spec());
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
    // GUI_THEME=light (any theme name) starts on that theme; the screenshot script uses it
    if let Ok(name) = std::env::var("GUI_THEME") {
        t::apply(&name);
    }
    // frameless: the titlebar above is ours (drag, min/max/close, snap layouts come from the OS)
    run_with(
        "gui gallery",
        (1100, 760),
        WindowOptions {
            frameless: true,
            dark_mode: true,
            // a composited window so the Window page can switch backdrops (GUI_TRANSPARENT=0 turns it off)
            transparent: transparent_enabled(),
            ..WindowOptions::default()
        },
        Gallery::new(),
    )
    .expect("window");
}
