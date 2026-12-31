//! Controlling a web view and talking to it: zoom, scripts, messages both ways.
//! Run with `cargo run -p webipc` (needs the WebView2 runtime).

use gui::prelude::*;
use gui::widgets::webview;

const PAGE: &str = r#"<body style="font:16px sans-serif;background:#0f172a;color:#e2e8f0">
<h2 id="t">hello from the page</h2>
<button onclick="window.ipc.postMessage({kind:'click',at:Date.now()})">postMessage</button>
<button onclick="add()">invoke add(2, 40)</button>
<button onclick="window.ipc.emit('clicked', {at: Date.now()})">emit</button>
<button onclick="ipc.invoke('boom').catch(e => out('rejected: ' + e))">invoke unknown</button>
<p id="log"></p>
<script>
  const out = (t) => { document.getElementById('log').textContent = t; };
  async function add() { out('add -> ' + await ipc.invoke('add', { a: 2, b: 40 })); }
  ipc.onmessage = (text) => out('Rust said: ' + text);
  ipc.listen('tick', (n) => out('tick ' + n + ' (app ' + window.APP_NAME + ')'));
</script></body>"#;

/// Runs in every page before its own scripts (after `window.ipc` exists).
const INIT: &str = "window.APP_NAME = 'webipc demo'; document.title = 'ipc demo';";

/// `data:` URL for an HTML string (everything but letters and digits percent-encoded).
fn data_url(html: &str) -> String {
    let mut out = String::from("data:text/html;charset=utf-8,");
    for b in html.bytes() {
        if b.is_ascii_alphanumeric() {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

struct Demo {
    log: Vec<String>,
    ticks: u32,
}

#[derive(Clone)]
enum Msg {
    ZoomIn,
    ZoomOut,
    Ping,
    Ask,
    Tick,
    Web(WebEvent),
}

impl App for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        let page = web("page");
        match msg {
            Msg::ZoomIn => page.set_zoom_factor(page.zoom_factor() + 0.1),
            Msg::ZoomOut => page.set_zoom_factor(page.zoom_factor() - 0.1),
            Msg::Ping => page.post_message("ping from Rust"),
            Msg::Ask => {
                let id = page.execute_script("document.title");
                self.log.push(format!("script #{id} sent"));
            }
            Msg::Tick => {
                self.ticks += 1;
                page.emit("tick", &self.ticks.to_string());
            }
            Msg::Web(WebEvent::Invoke { id, command, args }) => {
                self.log.push(format!("invoke #{id} {command}({args})"));
                match command.as_str() {
                    // args is JSON text: parse it with whatever you like (serde_json, ...)
                    "add" => page.resolve(id, "42"),
                    other => page.reject(id, &format!("unknown command: {other}")),
                }
            }
            Msg::Web(WebEvent::Event { name, payload }) => {
                self.log.push(format!("event {name}: {payload}"))
            }
            Msg::Web(WebEvent::Blocked { what, uri }) => {
                self.log.push(format!("blocked {what}: {uri}"))
            }
            Msg::Web(WebEvent::NewWindow(uri)) => self.log.push(format!("new window: {uri}")),
            Msg::Web(WebEvent::Crashed(kind)) => self.log.push(format!("crashed: {kind}")),
            Msg::Web(WebEvent::Key { spec, .. }) => self.log.push(format!("shortcut {spec}")),
            Msg::Web(WebEvent::Ready) => self.log.push("page ready".into()),
            Msg::Web(WebEvent::Message(text)) => self.log.push(format!("page said: {text}")),
            Msg::Web(WebEvent::ScriptResult { id, result }) => {
                self.log.push(format!("script #{id} -> {result:?}"))
            }
        }
        let keep = self.log.len().saturating_sub(6);
        self.log.drain(..keep);
    }

    fn web_event(&self, name: &str, event: WebEvent) -> Option<Msg> {
        (name == "page").then_some(Msg::Web(event))
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        div()
            .size(full())
            .flex_col()
            .p(4.0)
            .gap(3.0)
            .child(
                div()
                    .flex_row()
                    .gap(2.0)
                    .child(button("Zoom +", Msg::ZoomIn))
                    .child(button("Zoom -", Msg::ZoomOut))
                    .child(button("Send message", Msg::Ping))
                    .child(button("Run script", Msg::Ask))
                    .child(button("Emit tick", Msg::Tick)),
            )
            .child(
                div().flex_col().children(
                    self.log
                        .iter()
                        .map(|l| text(l.clone()).text_color(rgb(0xcbd5e1))),
                ),
            )
            .child(
                webview(data_url(PAGE))
                    .web_name("page")
                    .web_init_script(INIT)
                    // only this origin (a data: page is "null") gets window.ipc; no iframes
                    .web_allow_origin("null")
                    .web_no_context_menu()
                    // pages may only navigate within this origin; dev tools stay available
                    .web_allow_navigation("null")
                    .web_dev_tools(true)
                    .w(full())
                    .flex_1(),
            )
    }
}

fn button(label: &str, msg: Msg) -> Element<Msg> {
    div()
        .px(3.0)
        .h(9.0)
        .items_center()
        .justify_center()
        .rounded(2.0)
        .bg(rgb(0x2563eb))
        .hover(|s| s.bg(rgb(0x3b82f6)))
        .child(text(label).nowrap())
        .on_click(msg)
}

fn main() {
    run(
        "webipc",
        (900, 640),
        Demo {
            log: Vec::new(),
            ticks: 0,
        },
    )
    .expect("window");
}
