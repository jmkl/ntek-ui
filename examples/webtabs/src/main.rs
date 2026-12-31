//! A small tabbed browser: one embedded WebView2 page per tab, an address bar, back / forward /
//! reload, links that open in new tabs. Everything is in this one file.
//! Run with `cargo run -p webtabs` (needs the WebView2 runtime).
//!
//! How it works:
//!
//! * Every tab owns a named view `tab<id>`. A view that leaves the tree is closed (its page,
//!   history and scroll position are gone), so inactive tabs stay in the tree with zero height
//!   and `overflow_hidden`: the host then gives them an empty rectangle and keeps the page alive.
//! * Each view is given a stable `.id(..)`, so closing or adding tabs never makes another tab's
//!   view look like a new element.
//! * Shortcuts (Ctrl+T, Ctrl+Tab, Ctrl+E) work while a page has the keyboard: the framework
//!   reports them to `keys()` (see the book, Web view > Keyboard).
//! * The web API has no "title changed" event, so an init script (it runs in every page of
//!   every tab) posts `url ␟ title` back whenever either changes.
//! * The view's own URL never changes after creation; later navigation goes through
//!   `web(name).navigate(..)`, so the element and the page cannot fight over the address.

use gui::core::CursorIcon;
use gui::prelude::*;
use gui::widgets::{TextField, webview};

const HOME: &str = "https://duckduckgo.com/";

/// Posts `url U+001F title` to the app now, on title changes and on every kind of navigation
/// (including single-page apps that change the address without loading a new document).
const REPORT: &str = r#"
  const send = () => window.ipc.postMessage(location.href + '\u001f' + document.title);
  if (window === window.top) {
    let last = '';
    const tick = () => { const k = location.href + '\u001f' + document.title; if (k !== last) { last = k; send(); } };
    tick();
    new MutationObserver(tick).observe(document.querySelector('title') || document.documentElement,
      { subtree: true, childList: true, characterData: true });
    for (const m of ['pushState', 'replaceState']) {
      const f = history[m];
      history[m] = function () { const r = f.apply(this, arguments); tick(); return r; };
    }
    addEventListener('popstate', tick);
    addEventListener('hashchange', tick);
    addEventListener('load', tick);
  }
"#;

struct Tab {
    id: u32,
    /// what the view was created with; never changes (see the module docs)
    start: String,
    /// last address the page reported
    url: String,
    title: String,
}

struct Browser {
    tabs: Vec<Tab>,
    active: u32,
    next_id: u32,
    address: TextField,
}

#[derive(Clone)]
enum Msg {
    NewTab,
    NextTab(bool),
    FocusAddress,
    Close(u32),
    Select(u32),
    Address(TextField),
    Go,
    Back,
    Forward,
    Reload,
    Web(u32, WebEvent),
}

fn view_name(id: u32) -> String {
    format!("tab{id}")
}

/// `example.com/x` becomes a URL, anything else a search.
fn to_url(input: &str) -> String {
    let s = input.trim();
    if s.contains("://") {
        s.to_string()
    } else if !s.contains(' ') && (s.contains('.') || s.starts_with("localhost")) {
        format!("https://{s}")
    } else {
        let mut q = String::new();
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() {
                q.push(b as char);
            } else {
                q.push_str(&format!("%{b:02X}"));
            }
        }
        format!("https://duckduckgo.com/?q={q}")
    }
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max - 1).collect();
        t.push('…');
        t
    }
}

impl Browser {
    fn new() -> Self {
        let mut b = Browser {
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            address: TextField::new(""),
        };
        b.open(HOME.to_string());
        b
    }

    fn open(&mut self, url: String) {
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab {
            id,
            start: url.clone(),
            url,
            title: String::new(),
        });
        self.select(id);
    }

    fn select(&mut self, id: u32) {
        self.active = id;
        let url = self.tab(id).map(|t| t.url.clone()).unwrap_or_default();
        self.address = TextField::new(url);
    }

    fn tab(&self, id: u32) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }
}

impl App for Browser {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        let current = web(view_name(self.active));
        match msg {
            Msg::NewTab => self.open(HOME.to_string()),
            Msg::NextTab(forward) => {
                let n = self.tabs.len();
                let at = self
                    .tabs
                    .iter()
                    .position(|t| t.id == self.active)
                    .unwrap_or(0);
                let to = if forward {
                    (at + 1) % n
                } else {
                    (at + n - 1) % n
                };
                self.select(self.tabs[to].id);
            }
            Msg::FocusAddress => {
                self.address.select_all();
                // also takes the keyboard back from the page
                gui::ui::set_focus("address");
            }
            Msg::Select(id) => self.select(id),
            Msg::Close(id) => {
                let Some(at) = self.tabs.iter().position(|t| t.id == id) else {
                    return;
                };
                self.tabs.remove(at);
                if self.tabs.is_empty() {
                    self.open(HOME.to_string());
                } else if self.active == id {
                    // the neighbour that slid into its place, else the new last tab
                    let next = self.tabs[at.min(self.tabs.len() - 1)].id;
                    self.select(next);
                }
            }
            Msg::Address(f) => self.address = f,
            Msg::Go => {
                let url = to_url(self.address.text());
                current.navigate(url);
            }
            Msg::Back => current.go_back(),
            Msg::Forward => current.go_forward(),
            Msg::Reload => current.reload(),
            Msg::Web(id, WebEvent::Message(text)) => {
                // messages from pages are untrusted: take the two fields, nothing else
                if let Some((url, title)) = text.split_once('\u{1f}')
                    && let Some(t) = self.tabs.iter_mut().find(|t| t.id == id)
                {
                    t.url = url.to_string();
                    t.title = title.to_string();
                    if id == self.active {
                        self.address = TextField::new(url);
                    }
                }
            }
            Msg::Web(_, WebEvent::NewWindow(uri)) => self.open(uri),
            Msg::Web(id, WebEvent::Crashed(_)) => web(view_name(id)).reload(),
            Msg::Web(..) => {}
        }
    }

    fn keys(&self) -> Keymap<Msg> {
        // the framework also runs these while a page has the keyboard (see the book, Web view)
        Keymap::new()
            .bind("ctrl+t", Action::msg(Msg::NewTab))
            .typing()
            .bind("ctrl+tab", Action::msg(Msg::NextTab(true)))
            .typing()
            .bind("ctrl+shift+tab", Action::msg(Msg::NextTab(false)))
            .typing()
            .bind("ctrl+e", Action::msg(Msg::FocusAddress))
            .typing()
    }

    fn web_event(&self, name: &str, event: WebEvent) -> Option<Msg> {
        let id = name.strip_prefix("tab")?.parse().ok()?;
        Some(Msg::Web(id, event))
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        let bar_bg = rgb(0x0f172a);
        let tool_bg = rgb(0x1e293b);

        let tab_strip = div()
            .flex_row()
            .items_center()
            .gap(1.0)
            .px(2.0)
            .pt(2.0)
            .bg(bar_bg)
            .children(self.tabs.iter().map(|t| {
                let on = t.id == self.active;
                let label = if !t.title.is_empty() {
                    t.title.clone()
                } else if !t.url.is_empty() {
                    t.url.clone()
                } else {
                    "New tab".into()
                };
                div()
                    .id(("tab", t.id))
                    .flex_row()
                    .items_center()
                    .gap(2.0)
                    .pl(3.0)
                    .pr(1.0)
                    .h(9.0)
                    .w(px(190.0))
                    .rounded(2.0)
                    .bg(if on { tool_bg } else { bar_bg })
                    .hover(|s| s.bg(if on { tool_bg } else { rgb(0x172033) }))
                    .cursor(CursorIcon::Pointer)
                    .child(
                        text(shorten(&label, 20))
                            .nowrap()
                            .text_size(12.0)
                            .text_color(if on { rgb(0xf1f5f9) } else { rgb(0x94a3b8) })
                            .flex_1(),
                    )
                    .child(
                        div()
                            .w(6.0)
                            .h(6.0)
                            .items_center()
                            .justify_center()
                            .rounded(1.0)
                            .hover(|s| s.bg(rgb(0x475569)))
                            .child(text("×").text_color(rgb(0xcbd5e1)))
                            .on_click(Msg::Close(t.id)),
                    )
                    .on_click(Msg::Select(t.id))
            }))
            .child(tool_button("+", Msg::NewTab));

        let toolbar = div()
            .flex_row()
            .items_center()
            .gap(1.0)
            .p(2.0)
            .bg(tool_bg)
            .child(tool_button("←", Msg::Back))
            .child(tool_button("→", Msg::Forward))
            .child(tool_button("⟳", Msg::Reload))
            .child(
                div().flex_1().child(
                    text_input(&self.address, Msg::Address)
                        .name("address")
                        .placeholder("Search or enter address")
                        .on_submit(Msg::Go),
                ),
            );

        // every tab stays in the tree; only the active one gets any height
        let pages = div()
            .flex_col()
            .flex_1()
            .w(full())
            .children(self.tabs.iter().map(|t| {
                let page = div().id(("page", t.id)).w(full()).overflow_hidden().child(
                    webview(t.start.clone())
                        .web_name(view_name(t.id))
                        .web_init_script(REPORT)
                        .w(full())
                        .h(full()),
                );
                if t.id == self.active {
                    page.flex_1()
                } else {
                    page.h(px(0.0))
                }
            }));

        div()
            .size(full())
            .flex_col()
            .child(tab_strip)
            .child(toolbar)
            .child(pages)
    }
}

fn tool_button(label: &str, msg: Msg) -> Element<Msg> {
    div()
        .w(8.0)
        .h(8.0)
        .items_center()
        .justify_center()
        .rounded(2.0)
        .hover(|s| s.bg(rgb(0x334155)))
        .cursor(CursorIcon::Pointer)
        .child(text(label).text_color(rgb(0xe2e8f0)))
        .on_click(msg)
}

fn main() {
    run("webtabs", (1100, 720), Browser::new()).expect("window");
}
