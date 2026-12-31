//! Shader studio: try WGSL effects (`gui::fx`) on real widgets, with your own editor.
//!
//! * Point it at a folder: every `*.wgsl` in it is listed. Edit the file in any editor (Helix, ...).
//! * **Live Preview** checked: the file is watched and re-applied when it changes; if it fails to compile it is stopped until the file changes again. Unchecked: press Apply.
//! * Pick what the effect runs on (a button, a text input, a card, the whole preview, the whole window) and
//!   whether it runs always or plays once per click.
//! * Sliders drive `u.params`; a shader names its own with `// @param 0 Label min max default` (see `meta.rs`).
//! * The bottom panel lists everything the shader and the Rust side can use (see `api.rs`).

mod api;
mod meta;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use gui::fx::{self, Effect, Status};
use gui::prelude::*;
use gui::widgets::{self as w, TextField, theme as t};
use meta::Param;

const NAME: &str = "studio";
const LEFT: f32 = 470.0;

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Button,
    TextInput,
    Card,
    Canvas,
    Window,
}

const TARGETS: [(&str, Target); 5] = [
    ("Button", Target::Button),
    ("TextInput", Target::TextInput),
    ("Card", Target::Card),
    ("Canvas", Target::Canvas),
    ("Window", Target::Window),
];

#[derive(Clone, Copy, PartialEq)]
enum Trigger {
    Always,
    Click,
}

#[derive(Clone)]
enum Msg {
    Path(TextField),
    Load,
    FileOpen(bool),
    FilePick(usize),
    Target(usize),
    Trigger(usize),
    Duration(f32),
    Param(usize, f32),
    Hue(f32),
    Live,
    Apply,
    Play,
    /// from the watcher thread
    FileChanged,
    Rescan,
    /// re-read the compile status (the renderer compiles on the first draw)
    Refresh,
    Input(usize, TextField),
    Demo(usize, f32),
    Search(TextField),
    RefTab(usize),
    Theme,
    Noop,
}

// ------------------------------------------------------------------------------------- file watching

/// What the watcher thread looks at: the folder and the selected file.
static WATCH: Mutex<Option<(PathBuf, Option<PathBuf>)>> = Mutex::new(None);

fn watch(dir: &Path, file: Option<PathBuf>) {
    *WATCH.lock().unwrap_or_else(|e| e.into_inner()) = Some((dir.to_path_buf(), file));
}

fn wgsl_files(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("wgsl"))
        })
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Polls four times a second and tells the app about changes; it never touches app state.
fn spawn_watcher() {
    let proxy = gui::core::proxy::<Msg>();
    std::thread::spawn(move || {
        let mut last_list: Vec<String> = Vec::new();
        let mut last_file: Option<(PathBuf, Option<SystemTime>)> = None;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let Some((dir, file)) = WATCH.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
                continue;
            };
            let list = wgsl_files(&dir);
            if list != last_list {
                last_list = list;
                proxy.send(Msg::Rescan);
            }
            last_file = match file {
                Some(f) => {
                    let m = mtime(&f);
                    if matches!(&last_file, Some((lf, lm)) if *lf == f && *lm != m) {
                        proxy.send(Msg::FileChanged);
                    }
                    Some((f, m))
                }
                None => None,
            };
        }
    });
}

// ------------------------------------------------------------------------------------------- state

struct Studio {
    path: TextField,
    folder: PathBuf,
    files: Vec<String>,
    sel: Option<usize>,
    select_open: bool,
    src: String,
    /// why the file could not be read
    error: Option<String>,
    /// the file changed on disk and has not been applied (Live Preview off)
    dirty: bool,
    /// the shader failed to compile: it is taken off every target (nothing retries) until the file changes again or Apply is pressed
    stopped: bool,
    meta: [Param; 4],
    params: [f32; 4],
    /// slider values per file name, kept while the studio runs
    saved: std::collections::HashMap<String, [f32; 4]>,
    hue: f32,
    target: Target,
    trigger: Trigger,
    duration_ms: f32,
    live: bool,
    inputs: [TextField; 5],
    demo: [f32; 2],
    search: TextField,
    ref_tab: usize,
}

fn hsv(h: f32, s: f32, v: f32) -> Color {
    let k = |n: f32| {
        let p = (n + h * 6.0) % 6.0;
        v - v * s * p.min(4.0 - p).clamp(0.0, 1.0)
    };
    Color {
        r: k(5.0),
        g: k(3.0),
        b: k(1.0),
        a: 1.0,
    }
}

impl Studio {
    fn new() -> Studio {
        // a folder from the command line, else the shaders shipped with the example
        let folder = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .or_else(|| {
                ["examples/shaderlab/shaders", "shaders"]
                    .iter()
                    .map(PathBuf::from)
                    .find(|p| p.is_dir())
            })
            .unwrap_or_else(|| PathBuf::from("."));
        let mut s = Studio {
            path: TextField::new(folder.display().to_string()),
            folder,
            files: Vec::new(),
            sel: None,
            select_open: false,
            src: String::new(),
            error: None,
            dirty: false,
            stopped: false,
            meta: parse_meta(""),
            params: [0.5; 4],
            saved: Default::default(),
            hue: 0.58,
            target: Target::Button,
            trigger: Trigger::Click,
            duration_ms: 600.0,
            live: true,
            inputs: std::array::from_fn(|_| TextField::new("")),
            demo: [0.6, 0.4],
            search: TextField::new(""),
            ref_tab: 0,
        };
        s.rescan(None);
        s
    }

    fn file_path(&self) -> Option<PathBuf> {
        self.sel
            .and_then(|i| self.files.get(i))
            .map(|n| self.folder.join(n))
    }

    /// Re-list the folder; keeps the selection by name (or `want`), else the first file.
    fn rescan(&mut self, want: Option<String>) {
        let current = want.or_else(|| self.sel.and_then(|i| self.files.get(i).cloned()));
        self.files = wgsl_files(&self.folder);
        let at = current.and_then(|n| self.files.iter().position(|f| *f == n));
        let changed = at.is_none() || at != self.sel;
        self.sel = at.or(if self.files.is_empty() { None } else { Some(0) });
        watch(&self.folder, self.file_path());
        if changed || self.src.is_empty() {
            self.load(false);
        }
    }

    /// Read the selected file and apply it. `keep`: keep the slider values (a reload of the same file).
    fn load(&mut self, keep: bool) {
        self.dirty = false;
        self.stopped = false;
        let Some(path) = self.file_path() else {
            self.src.clear();
            self.error = Some(if self.folder.is_dir() {
                "no .wgsl files in this folder".into()
            } else {
                "not a folder".into()
            });
            fx::set_screen(None);
            fx::unregister(NAME);
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(src) => {
                self.error = None;
                self.meta = parse_meta(&src);
                // a file you moved the sliders of comes back with them
                let name = self
                    .sel
                    .and_then(|i| self.files.get(i))
                    .cloned()
                    .unwrap_or_default();
                let old = if keep {
                    Some(self.params)
                } else {
                    self.saved.get(&name).copied()
                };
                for i in 0..4 {
                    self.params[i] = match old {
                        Some(o) => o[i].clamp(self.meta[i].min, self.meta[i].max),
                        None => self.meta[i].default,
                    };
                }
                self.src = src;
                fx::register(NAME, &self.src);
                self.sync();
                // the renderer compiles on the first draw; look at the result a moment later
                let p = gui::core::proxy::<Msg>();
                p.send_after(300, Msg::Refresh);
                p.send_after(1200, Msg::Refresh);
            }
            Err(e) => self.error = Some(format!("{}: {e}", path.display())),
        }
    }

    fn effect(&self) -> Effect {
        let e = Effect::new(NAME)
            .params(self.params)
            .color(hsv(self.hue, 0.7, 1.0));
        match self.trigger {
            Trigger::Always => e,
            Trigger::Click => e.duration_ms(self.duration_ms),
        }
    }

    /// There is a shader and it compiled (or has not been tried yet): it may be drawn.
    fn running(&self) -> bool {
        !self.src.is_empty() && !self.stopped
    }

    /// The window target keeps its effect standing; every other target is attached in `view`.
    fn sync(&self) {
        let standing =
            self.target == Target::Window && self.trigger == Trigger::Always && self.running();
        fx::set_screen(standing.then(|| self.effect()));
    }
}

fn parse_meta(src: &str) -> [Param; 4] {
    meta::parse(src)
}

impl App for Studio {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Path(f) => self.path = f,
            Msg::Load => {
                self.folder = PathBuf::from(self.path.text().trim());
                self.files.clear();
                self.sel = None;
                self.rescan(None);
            }
            Msg::FileOpen(o) => self.select_open = o,
            Msg::FilePick(i) => {
                self.select_open = false;
                self.sel = Some(i.min(self.files.len().saturating_sub(1)));
                watch(&self.folder, self.file_path());
                self.load(false);
            }
            Msg::Target(i) => {
                self.target = TARGETS[i.min(4)].1;
                self.sync();
            }
            Msg::Trigger(i) => {
                self.trigger = if i == 0 {
                    Trigger::Always
                } else {
                    Trigger::Click
                };
                self.sync();
            }
            Msg::Duration(ms) => {
                self.duration_ms = ms;
                self.sync();
            }
            Msg::Param(i, v) => {
                self.params[i.min(3)] = v;
                if let Some(n) = self.sel.and_then(|i| self.files.get(i)) {
                    self.saved.insert(n.clone(), self.params);
                }
                self.sync();
            }
            Msg::Hue(h) => {
                self.hue = h;
                self.sync();
            }
            Msg::Live => {
                self.live = !self.live;
                if self.live && self.dirty {
                    self.load(true);
                }
            }
            Msg::Apply => self.load(true),
            Msg::Play => {
                if self.running() {
                    fx::play(self.effect().duration_ms(self.duration_ms));
                }
            }
            Msg::FileChanged => {
                if self.live {
                    self.load(true);
                } else {
                    self.dirty = true;
                }
            }
            Msg::Rescan => self.rescan(None),
            Msg::Refresh => {
                // a shader that does not compile is taken off every target, so the renderer
                // is not asked to build it again and again; the next file change retries
                if !self.src.is_empty()
                    && matches!(fx::status(NAME), Status::Failed(_))
                    && !self.stopped
                {
                    self.stopped = true;
                    self.sync();
                }
            }
            Msg::Noop => {}
            Msg::Input(i, f) => self.inputs[i.min(4)] = f,
            Msg::Demo(i, v) => self.demo[i.min(1)] = v,
            Msg::Search(f) => self.search = f,
            Msg::RefTab(i) => self.ref_tab = i.min(2),
            Msg::Theme => t::toggle(),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let dark = t::current() == t::Theme::Dark;
        let bottom_h = (cx.height * 0.30).clamp(190.0, 320.0);
        // titlebar 40, outer padding and the gaps between the panels
        let top_h = (cx.height - 40.0 - bottom_h - 16.0 - 12.0 - 8.0).max(260.0);
        let (c0, c1) = if dark {
            (rgb(0x0a0f1f), rgb(0x1d1438))
        } else {
            (rgb(0xdfe6f7), rgb(0xf0e4f7))
        };
        let theme_btn = w::button(if dark { "Light" } else { "Dark" }, Msg::Theme)
            .tone(w::Tone::Neutral)
            .variant(w::Variant::Soft);
        div()
            .size(full())
            .flex_col()
            .gradient(c0, c1, 135.0)
            .child(
                w::titlebar("WGSL Studio", cx.maximized)
                    .extra(self.chip())
                    .extra(theme_btn),
            )
            .child(
                div()
                    .flex_col()
                    .gap(3.0)
                    .px(4.0)
                    .pb(4.0)
                    .grow(1.0)
                    .child(
                        div()
                            .flex_row()
                            .gap(3.0)
                            .h(px(top_h))
                            .child(self.left())
                            .child(self.preview()),
                    )
                    .child(self.reference(bottom_h)),
            )
    }
}

// -------------------------------------------------------------------------------------------- view

const CUBE_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3 4 7.5v9L12 21l8-4.5v-9z"/><path d="M4 7.5 12 12l8-4.5M12 12v9"/></svg>"#;
const DOC_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M7 3h7l4 4v14H7z"/><path d="M14 3v4h4M10 12h5M10 16h5"/></svg>"#;

fn small_icon(svg: &'static str, color: Color) -> Element<Msg> {
    icon(gui::core::icon_svg(svg))
        .tint(color)
        .w(px(16.0))
        .h(px(16.0))
}

/// The first `line:column` position in a compiler message (`wgsl:12:5`, `┌─ shader:12:5`).
fn error_line(msg: &str) -> Option<u32> {
    let b = msg.as_bytes();
    (0..b.len()).find_map(|i| {
        if b[i] != b':'
            || i == 0
            || !b[i - 1].is_ascii_digit()
                && !b[..i].ends_with(b"wgsl")
                && !b[..i].ends_with(b"shader")
        {
            return None;
        }
        let digits: String = msg[i + 1..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        let rest = &msg[i + 1 + digits.len()..];
        (!digits.is_empty() && rest.starts_with(':'))
            .then(|| digits.parse().ok())
            .flatten()
    })
}

/// A small heading over a control.
fn field_label(s: &str) -> Element<Msg> {
    text(s.to_string())
        .text_size(12.0)
        .text_color(t::muted())
        .into()
}

impl Studio {
    /// The state of the file and of the compile, as a pill in the titlebar.
    fn chip(&self) -> Element<Msg> {
        let (txt, color) = match (&self.error, fx::status(NAME)) {
            (Some(_), _) => ("error".to_string(), Color::hex(0xf87171)),
            (None, _) if self.src.is_empty() => ("no file".to_string(), t::muted()),
            (None, Status::Failed(_)) => ("compile error".to_string(), Color::hex(0xf87171)),
            (None, Status::Ready) if self.dirty => {
                ("file changed".to_string(), Color::hex(0xfbbf24))
            }
            (None, Status::Ready) => ("compiled".to_string(), Color::hex(0x4ade80)),
            (None, Status::Unknown) => ("applied".to_string(), t::muted()),
        };
        div()
            .flex_row()
            .items_center()
            .gap(1.5)
            .px(3.0)
            .py(1.0)
            .rounded_full()
            .bg(color.with_alpha(0.15))
            .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(color))
            .child(text(txt).text_size(12.0).text_color(color))
            .into()
    }

    fn left(&self) -> Element<Msg> {
        let files: Element<Msg> = if self.files.is_empty() {
            w::muted("(no .wgsl files in this folder)").into()
        } else {
            w::select(self.files.clone())
                .selected(self.sel.unwrap_or(0))
                .open(self.select_open)
                .width(94.0)
                .on_toggle(Msg::FileOpen(!self.select_open))
                .on_pick(Msg::FilePick)
                .into()
        };

        // variables: label, slider, value box
        let vrow = |label: String, slider: Element<Msg>, value: String| -> Element<Msg> {
            div()
                .flex_row()
                .items_center()
                .gap(2.0)
                .child(text(label).text_size(13.0).w(px(110.0)).nowrap())
                .child(div().grow(1.0).basis(0.0).child(slider))
                .child(
                    div()
                        .w(px(64.0))
                        .py(1.0)
                        .items_center()
                        .rounded(2.0)
                        .bg(t::color::base_300().with_alpha(0.45))
                        .child(text(value).font_family("Consolas").text_size(12.0).nowrap()),
                )
                .into()
        };
        let mut vars = div()
            .flex_col()
            .gap(3.0)
            .p(3.0)
            .rounded(3.0)
            .bg(Color::hex(0x000000).with_alpha(0.12));
        if self.trigger == Trigger::Click {
            vars = vars.child(vrow(
                "Duration".into(),
                w::slider((self.duration_ms - 50.0) / 2950.0, |k, _| {
                    Msg::Duration((50.0 + k * 2950.0).round())
                })
                .into(),
                format!("{} ms", self.duration_ms),
            ));
        }
        for i in 0..4 {
            let p = self.meta[i].clone();
            let v = self.params[i];
            let label = if p.declared {
                p.label.clone()
            } else {
                format!("{} (unused)", p.label)
            };
            vars = vars.child(vrow(
                label,
                w::slider(p.norm(v), move |k, _| Msg::Param(i, p.at(k))).into(),
                format!("{v:.3}"),
            ));
        }
        vars = vars.child(vrow(
            "u.color (hue)".into(),
            w::slider(self.hue, |h, _| Msg::Hue(h)).into(),
            format!("{:.0}\u{b0}", self.hue * 360.0),
        ));

        // checked: a saved file is applied at once; unchecked: it waits for Apply
        let live = div()
            .flex_col()
            .gap(1.0)
            .child(w::checkbox("Live Preview", self.live, |_| Msg::Live))
            .child(
                text(if self.live {
                    "applies every time the file is saved"
                } else {
                    "off: press Apply to use the saved file"
                })
                .text_size(12.0)
                .text_color(t::muted()),
            );
        let apply = w::button(
            if self.dirty {
                "Apply (file changed)"
            } else {
                "Apply"
            },
            Msg::Apply,
        )
        .variant(w::Variant::Soft)
        .disabled(self.live);
        let play = w::button("Play over the window", Msg::Play)
            .variant(w::Variant::Soft)
            .disabled(!(self.target == Target::Window && self.trigger == Trigger::Click));

        let mut col = div()
            .flex_col()
            .gap(2.0)
            .child(field_label("Script Folder"))
            .child(
                div()
                    .flex_row()
                    .gap(2.0)
                    .items_center()
                    .child(
                        div().grow(1.0).basis(0.0).child(
                            w::text_input(&self.path, Msg::Path)
                                .placeholder("folder with .wgsl files")
                                .on_submit(Msg::Load),
                        ),
                    )
                    .child(
                        w::button("Load", Msg::Load)
                            .variant(w::Variant::Soft)
                            .tone(w::Tone::Neutral),
                    ),
            )
            .child(field_label("Shader File"))
            .child(files)
            .child(field_label("Target"))
            .child(w::tabs(
                TARGETS.iter().map(|t| t.0),
                TARGETS.iter().position(|t| t.1 == self.target).unwrap_or(0),
                Msg::Target,
            ))
            .child(field_label("Runs"))
            .child(w::tabs(
                ["Always", "On click"],
                (self.trigger == Trigger::Click) as usize,
                Msg::Trigger,
            ))
            .child(div().h(px(4.0)))
            .child(vars)
            .child(div().h(px(4.0)))
            .child(live)
            .child(div().flex_row().gap(2.0).child(apply).child(play));
        if let Some(e) = self.problem() {
            col = col.child(
                text(e)
                    .font_family("Consolas")
                    .text_size(11.0)
                    .text_color(Color::hex(0xf87171)),
            );
        }
        w::panel().w(px(LEFT)).overflow_y_scroll().child(col).into()
    }

    /// An error to show in full: a read error, or the compiler's message.
    fn problem(&self) -> Option<String> {
        if let Some(e) = &self.error {
            return Some(e.clone());
        }
        match fx::status(NAME) {
            Status::Failed(m) if !self.src.is_empty() => {
                let at = error_line(&m)
                    .map(|l| format!("line {l}: "))
                    .unwrap_or_default();
                Some(format!(
                    "{at}{}",
                    m.lines().take(8).collect::<Vec<_>>().join("\n")
                ))
            }
            _ => None,
        }
    }

    /// Put the effect on `el` when `kind` is the chosen target; every widget gets room to move.
    fn wrap(&self, kind: Target, el: impl Into<Element<Msg>>) -> Element<Msg> {
        let slot = div().p(2.0).min_w(0.0).child(el);
        if self.target != kind || !self.running() {
            return slot;
        }
        match self.trigger {
            Trigger::Always => slot.effect(self.effect()),
            Trigger::Click => slot.effect_on_click(self.effect()),
        }
    }

    fn btn(&self, label: &str, tone: w::Tone) -> Element<Msg> {
        self.wrap(
            Target::Button,
            w::button(label.to_string(), Msg::Noop).tone(tone),
        )
    }

    fn input(&self, i: usize, hint: &str) -> Element<Msg> {
        self.wrap(
            Target::TextInput,
            w::text_input(&self.inputs[i], move |f| Msg::Input(i, f))
                .placeholder(hint.to_string())
                .w(full()),
        )
        .grow(1.0)
        .basis(0.0)
    }

    /// What clicking does, in words.
    fn hint(&self) -> String {
        let what = TARGETS
            .iter()
            .find(|t| t.1 == self.target)
            .map_or("", |t| t.0);
        match (self.target, self.trigger) {
            (Target::Window, Trigger::Always) => "runs over the whole window".into(),
            (Target::Window, Trigger::Click) => {
                format!("press Play: {} ms over the window", self.duration_ms)
            }
            (_, Trigger::Always) => format!("runs on every {what}"),
            (_, Trigger::Click) => format!("click a {what}: plays {} ms", self.duration_ms),
        }
    }

    fn preview(&self) -> Element<Msg> {
        use w::Tone::*;
        let sub = |body: Element<Msg>, grey: bool| {
            div()
                .flex_col()
                .gap(2.0)
                .p(4.0)
                .grow(1.0)
                .basis(0.0)
                .min_w(0.0)
                .rounded(3.0)
                .border(1.0)
                .border_color(Color::WHITE.with_alpha(0.18))
                .bg(Color::WHITE.with_alpha(if grey { 0.12 } else { 0.0 }))
                .child(body)
        };
        let form = div()
            .flex_col()
            .min_w(0.0)
            .gap(1.0)
            .child(self.input(2, "name"))
            .child(self.input(3, "email"))
            .child(self.input(4, "message"))
            .child(
                div()
                    .flex_row()
                    .justify_end()
                    .child(self.btn("Button", Neutral)),
            );
        let lorem = div()
            .flex_col()
            .min_w(0.0)
            .gap(2.0)
            .child(
                div().w(full()).min_w(0.0).child(
                    text("lorem ipsum dolor sit amet consectetur adipiscing elit repellendus proident voluptas et facilis commodo officia dolore qui et occaecat in quas ut ut voluptate similique cillum quos voluptate pariatur lorem")
                        .text_size(13.0),
                ),
            )
            .child(div().flex_row().justify_end().child(self.btn("Button", Error)).child(self.btn("Button", Error)));

        let canvas = div()
            .flex_col()
            .justify_center()
            .gap(2.0)
            .p(6.0)
            .grow(1.0)
            .basis(0.0)
            .rounded(4.0)
            .overflow_hidden()
            .gradient(rgb(0x121734), rgb(0x2a1d4a), 135.0)
            .child(
                div()
                    .flex_row()
                    .justify_between()
                    .child(self.btn("Button", Neutral))
                    .child(self.btn("Button", Info))
                    .child(self.btn("Button", Warning))
                    .child(self.btn("Button", Success))
                    .child(self.btn("Button", Error)),
            )
            .child(
                div()
                    .flex_row()
                    .child(self.input(0, "text input"))
                    .child(self.input(1, "text input")),
            )
            .child(
                div()
                    .flex_row()
                    .child(
                        self.wrap(Target::Card, sub(form.into(), true))
                            .grow(1.0)
                            .basis(0.0),
                    )
                    .child(
                        self.wrap(Target::Card, sub(lorem.into(), false))
                            .grow(1.0)
                            .basis(0.0),
                    ),
            )
            .child(
                div()
                    .flex_row()
                    .child(
                        self.wrap(
                            Target::Button,
                            div()
                                .w(full())
                                .child(w::slider(self.demo[0], |v, _| Msg::Demo(0, v))),
                        )
                        .grow(1.0)
                        .basis(0.0),
                    )
                    .child(
                        self.wrap(
                            Target::Button,
                            div()
                                .w(full())
                                .child(w::slider(self.demo[1], |v, _| Msg::Demo(1, v))),
                        )
                        .grow(1.0)
                        .basis(0.0),
                    ),
            );
        let canvas = if self.target == Target::Canvas && self.running() {
            match self.trigger {
                Trigger::Always => canvas.effect(self.effect()),
                Trigger::Click => canvas.effect_on_click(self.effect()),
            }
        } else {
            canvas
        };

        w::panel()
            .grow(1.0)
            .basis(0.0)
            .min_w(0.0)
            .gap(2.0)
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .gap(2.0)
                    .child(small_icon(CUBE_SVG, t::muted()))
                    .child(w::subheading("Preview"))
                    .child(div().grow(1.0))
                    .child(w::muted(self.hint())),
            )
            .child(canvas)
            .into()
    }

    /// The bottom panel: tabs, search, three columns of reference.
    fn reference(&self, height: f32) -> Element<Msg> {
        let accent = t::accent();
        let q = self.search.text().trim().to_lowercase();
        let hit = |r: &api::Row| {
            q.is_empty()
                || r.name.to_lowercase().contains(&q)
                || r.doc.to_lowercase().contains(&q)
                || r.ty.to_lowercase().contains(&q)
        };
        let cols = [api::COLUMNS, api::WGSL, api::EXAMPLES][self.ref_tab.min(2)];
        let mut body = div()
            .flex_row()
            .gap(4.0)
            .grow(1.0)
            .basis(0.0)
            .overflow_y_scroll();
        for (n, sections) in cols.iter().enumerate() {
            if n > 0 {
                body = body.child(div().w(px(1.0)).bg(Color::WHITE.with_alpha(0.12)));
            }
            let mut col = div().flex_col().gap(3.0).grow(1.0).basis(0.0).min_w(0.0);
            for s in sections.iter() {
                let rows: Vec<&api::Row> = s.rows.iter().filter(|r| hit(r)).collect();
                if rows.is_empty() {
                    continue;
                }
                col = col.child(
                    div()
                        .flex_col()
                        .gap(1.5)
                        .child(text(s.title).text_size(12.0).font_bold())
                        .children(rows.into_iter().map(|r| {
                            div()
                                .flex_row()
                                .gap(2.0)
                                .child(small_icon(DOC_SVG, t::muted()).mt(0.5))
                                .child(
                                    div()
                                        .flex_col()
                                        .grow(1.0)
                                        .basis(0.0)
                                        .min_w(0.0)
                                        .child(
                                            div()
                                                .flex_row()
                                                .gap(2.0)
                                                .child(
                                                    text(r.name)
                                                        .font_family("Consolas")
                                                        .text_size(12.0)
                                                        .text_color(accent),
                                                )
                                                .child(
                                                    text(r.ty)
                                                        .font_family("Consolas")
                                                        .text_size(11.0)
                                                        .text_color(t::muted()),
                                                ),
                                        )
                                        .child(text(r.doc).text_size(11.0).text_color(t::muted())),
                                )
                        })),
                );
            }
            body = body.child(col);
        }
        w::panel()
            .h(px(height))
            .gap(2.0)
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .child(w::tabs(
                        ["API Documentation", "WGSL Reference", "Examples"],
                        self.ref_tab,
                        Msg::RefTab,
                    ))
                    .child(div().grow(1.0))
                    .child(div().w(px(260.0)).child(
                        w::search_field(&self.search, Msg::Search).placeholder("Search..."),
                    )),
            )
            .child(body)
            .into()
    }
}

fn main() {
    spawn_watcher();
    t::apply("dark");
    run_with(
        "Shader studio",
        (1360, 900),
        WindowOptions {
            frameless: true,
            dark_mode: true,
            ..WindowOptions::default()
        },
        Studio::new(),
    )
    .expect("window");
}
