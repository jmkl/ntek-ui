//! Web view control and messaging from application code.
//!
//! Give a web view a name in the view, then talk to it from anywhere on the UI thread:
//!
//! ```ignore
//! // view:  widgets::webview_named("docs", "https://example.com")
//! // update:
//! Msg::ZoomIn => gui::web("docs").set_zoom_factor(gui::web("docs").zoom_factor() + 0.1),
//! Msg::Ping => { gui::web("docs").post_message(r#"{"hello":"page"}"#); }
//! Msg::Title => { let id = gui::web("docs").execute_script("document.title"); /* ... */ }
//!
//! // events come back through `App::web_event`:
//! fn web_event(&self, name: &str, e: WebEvent) -> Option<Msg> {
//!     match e {
//!         WebEvent::Message(text) => Some(Msg::FromPage(text)),
//!         WebEvent::ScriptResult { id, result } => Some(Msg::Script(id, result)),
//!         _ => None,
//!     }
//! }
//! ```
//!
//! In the page, `window.ipc.postMessage(textOrObject)` reaches `WebEvent::Message` (objects
//! are sent as JSON text), and `window.ipc.onmessage = (text) => { .. }` receives what
//! `post_message` sends.
//!
//! Like `window()`, setters take effect right after the current `update` returns, and they
//! are dropped when no view with that name exists yet (a view is created after the first frame
//! that shows it; wait for `WebEvent::Ready`). Getters answer from what the backend last knew.
//! With no backend installed (headless tests) every call is a harmless no-op.

use std::cell::{Cell, RefCell};

/// Something the page or the browser reports back.
#[derive(Clone, Debug, PartialEq)]
pub enum WebEvent {
    /// The browser is up; commands sent from now on apply right away.
    Ready,
    /// The page called `window.ipc.postMessage(..)`.
    Message(String),
    /// The page called `window.ipc.invoke(command, args)` and waits for the answer: reply with
    /// `web(name).resolve(id, json)` or `.reject(id, message)`. `args` is JSON text.
    Invoke {
        id: u32,
        command: String,
        args: String,
    },
    /// The page called `window.ipc.emit(name, payload)`. `payload` is JSON text.
    Event { name: String, payload: String },
    /// Result of `execute_script`: the JSON text of the value, or the error text.
    ScriptResult {
        id: u32,
        result: Result<String, String>,
    },
}

// ------------------------------------------------------------------ wire protocol

/// Field separator of the frames exchanged with the page (U+001F; JSON text never contains it
/// raw, so JSON payloads travel unescaped).
pub const SEP: char = '\u{1f}';

/// The script injected into every page of a named view (before the page's own scripts). It
/// defines `window.ipc`:
///
/// - `ipc.invoke(command, args) -> Promise`: call into Rust, resolved by `resolve` / `reject`
/// - `ipc.emit(name, payload)`: fire-and-forget event to Rust
/// - `ipc.listen(name, callback) -> unlisten()`: receive events from `WebController::emit`
/// - `ipc.postMessage(textOrObject)` / `ipc.onmessage = (text) => ..`: raw text channel
///
/// Frames (fields joined by `SEP`): page to Rust `i,id,command,json` `e,name,json` `m,text`;
/// Rust to page `r,id,ok(1|0),json-or-error` `e,name,json` `m,text`.
pub const BRIDGE_JS: &str = r#"(() => {
  const wv = window.chrome && window.chrome.webview;
  const ORIGINS = /*ORIGINS*/[];
  // Only frames that may talk to the application get `window.ipc`: the listed origins, or
  // (no list) the top-level page, never a third-party iframe.
  const allowed = ORIGINS.length ? ORIGINS.indexOf(location.origin) >= 0 : window === window.top;
  if (!wv || window.ipc || !allowed) return;
  const S = '\u001f';
  const split = (d, n) => {
    const out = []; let i = 0;
    while (out.length < n - 1) { const j = d.indexOf(S, i); if (j < 0) break; out.push(d.slice(i, j)); i = j + 1; }
    out.push(d.slice(i)); return out;
  };
  const json = (v) => JSON.stringify(v === undefined ? null : v);
  const parse = (t) => { try { return JSON.parse(t); } catch (_) { return t; } };
  const send = (...parts) => wv.postMessage(parts.join(S));
  const pending = new Map();
  const listeners = new Map();
  let next = 1;
  window.ipc = {
    postMessage(m) { send('m', typeof m === 'string' ? m : JSON.stringify(m)); },
    onmessage: null,
    invoke(command, args) {
      return new Promise((resolve, reject) => {
        const id = next++;
        pending.set(id, { resolve, reject });
        send('i', id, command, json(args));
      });
    },
    emit(name, payload) { send('e', name, json(payload)); },
    listen(name, callback) {
      let set = listeners.get(name);
      if (!set) { set = new Set(); listeners.set(name, set); }
      set.add(callback);
      return () => set.delete(callback);
    },
  };
  wv.addEventListener('message', (e) => {
    const d = e.data;
    if (typeof d !== 'string') return;
    const kind = d.charAt(0);
    if (kind === 'r') {
      const [, id, ok, payload] = split(d, 4);
      const p = pending.get(Number(id));
      if (!p) return;
      pending.delete(Number(id));
      if (ok === '1') p.resolve(parse(payload)); else p.reject(payload);
    } else if (kind === 'e') {
      const [, name, payload] = split(d, 3);
      const set = listeners.get(name);
      if (set) { const v = parse(payload); for (const cb of [...set]) { try { cb(v); } catch (err) { console.error(err); } } }
    } else if (kind === 'm') {
      const [, text] = split(d, 2);
      if (typeof window.ipc.onmessage === 'function') window.ipc.onmessage(text);
    }
  });
})();"#;

/// What a named web view is created with. Fixed for the life of the view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebOptions {
    /// Run in every page after `window.ipc` exists and before the page's own scripts.
    pub scripts: Vec<String>,
    /// Origins (`"https://app.example"`; a `data:` page is `"null"`) whose pages get
    /// `window.ipc`, frames included. Empty: every top-level page, no iframes.
    pub allowed_origins: Vec<String>,
    /// Hide the browser's right-click menu (it has "Inspect", "Back", ...).
    pub no_context_menu: bool,
}

/// The script registered for a named view: the bridge (restricted to the allowed origins),
/// then each application script on its own, so one that throws (or fails to parse) doesn't
/// stop the rest.
pub fn init_script_source(o: &WebOptions) -> String {
    let origins = format!(
        "[{}]",
        o.allowed_origins
            .iter()
            .map(|x| json_string(x))
            .collect::<Vec<_>>()
            .join(",")
    );
    let mut s = BRIDGE_JS.replacen("/*ORIGINS*/[]", &origins, 1);
    if o.no_context_menu {
        s.push_str("\naddEventListener('contextmenu', (e) => e.preventDefault(), true);");
    }
    for js in &o.scripts {
        s.push_str("\ntry { (0, eval)(");
        s.push_str(&json_string(js));
        s.push_str("); } catch (e) { console.error('initialization script failed:', e); }");
    }
    s
}

/// `text` as a JSON string literal (with the quotes): for building JSON by hand, e.g. the
/// answer to an `invoke`.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // also U+2028/2029: valid JSON, but line terminators inside a JS string literal
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A message from the page as the event it means. Anything that isn't a well-formed frame
/// (a page can post whatever it likes) is handed over as plain text.
pub fn decode_incoming(text: &str) -> WebEvent {
    let mut parts = text.splitn(4, SEP);
    match parts.next() {
        Some("i") => {
            if let (Some(id), Some(command), Some(args)) =
                (parts.next(), parts.next(), parts.next())
            {
                if let Ok(id) = id.parse::<u32>() {
                    return WebEvent::Invoke {
                        id,
                        command: command.to_string(),
                        args: args.to_string(),
                    };
                }
            }
        }
        Some("e") => {
            // `e,name,json`: the json may not contain SEP, but be strict with the field count
            let rest: Vec<&str> = text.splitn(3, SEP).collect();
            if let [_, name, payload] = rest[..] {
                return WebEvent::Event {
                    name: name.to_string(),
                    payload: payload.to_string(),
                };
            }
        }
        Some("m") => {
            if let Some((_, t)) = text.split_once(SEP) {
                return WebEvent::Message(t.to_string());
            }
        }
        _ => {}
    }
    WebEvent::Message(text.to_string())
}

fn frame(parts: &[&str]) -> String {
    let mut out = String::new();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            out.push(SEP);
        }
        out.push_str(p);
    }
    out
}

/// What a backend is asked to do to one named web view.
#[derive(Clone, Debug, PartialEq)]
pub enum WebCmd {
    Navigate(String),
    Reload,
    Back,
    Forward,
    Zoom(f64),
    Script { id: u32, js: String },
    Post(String),
}

/// What the backend currently knows about a web view.
#[derive(Clone, Debug, PartialEq)]
pub struct WebState {
    pub ready: bool,
    pub zoom_factor: f64,
}

/// What the backend provides. All methods have no-op defaults.
pub trait WebControl {
    fn send(&self, _name: &str, _cmd: WebCmd) {}
    fn state(&self, _name: &str) -> Option<WebState> {
        None
    }
}

thread_local! {
    static CONTROL: RefCell<Option<Box<dyn WebControl>>> = const { RefCell::new(None) };
    static NEXT_SCRIPT: Cell<u32> = const { Cell::new(1) };
}

pub fn set_web_control(c: Box<dyn WebControl>) {
    CONTROL.with(|w| *w.borrow_mut() = Some(c));
}

/// Handle to the web view called `name` (see the module docs).
#[derive(Clone, Debug)]
pub struct WebController {
    name: String,
}

pub fn web(name: impl Into<String>) -> WebController {
    WebController { name: name.into() }
}

fn with<R>(default: R, f: impl FnOnce(&dyn WebControl) -> R) -> R {
    CONTROL.with(|w| match &*w.borrow() {
        Some(c) => f(c.as_ref()),
        None => default,
    })
}

impl WebController {
    fn send(&self, cmd: WebCmd) {
        with((), |c| c.send(&self.name, cmd))
    }

    pub fn navigate(&self, url: impl Into<String>) {
        self.send(WebCmd::Navigate(url.into()))
    }
    pub fn reload(&self) {
        self.send(WebCmd::Reload)
    }
    pub fn go_back(&self) {
        self.send(WebCmd::Back)
    }
    pub fn go_forward(&self) {
        self.send(WebCmd::Forward)
    }
    /// 1.0 = 100 %.
    pub fn set_zoom_factor(&self, factor: f64) {
        self.send(WebCmd::Zoom(factor.clamp(0.25, 5.0)))
    }
    /// The zoom last set (1.0 until the view exists).
    pub fn zoom_factor(&self) -> f64 {
        with(1.0, |c| c.state(&self.name).map_or(1.0, |s| s.zoom_factor))
    }
    /// Run JavaScript in the page. The result arrives later as `WebEvent::ScriptResult` with
    /// the id returned here.
    pub fn execute_script(&self, js: impl Into<String>) -> u32 {
        let id = NEXT_SCRIPT.with(|n| {
            let id = n.get();
            n.set(id.wrapping_add(1).max(1));
            id
        });
        self.send(WebCmd::Script { id, js: js.into() });
        id
    }
    /// Send text to the page: `window.ipc.onmessage` gets it. For structured data send JSON
    /// text and `JSON.parse` it there.
    pub fn post_message(&self, text: impl AsRef<str>) {
        self.send(WebCmd::Post(frame(&["m", text.as_ref()])))
    }
    /// Fire an event at the page: callbacks registered with `window.ipc.listen(name, cb)` get
    /// the parsed `payload`, which must be JSON text (`"null"`, `"42"`, `r#"{"a":1}"#`,
    /// `json_string("text")`).
    pub fn emit(&self, name: &str, payload_json: &str) {
        self.send(WebCmd::Post(frame(&["e", name, payload_json])))
    }
    /// Answer `WebEvent::Invoke { id, .. }`: the page's promise resolves with the parsed JSON.
    pub fn resolve(&self, id: u32, json: &str) {
        self.send(WebCmd::Post(frame(&["r", &id.to_string(), "1", json])))
    }
    /// Answer `WebEvent::Invoke { id, .. }` with an error: the page's promise rejects with
    /// `message` (a string).
    pub fn reject(&self, id: u32, message: &str) {
        self.send(WebCmd::Post(frame(&["r", &id.to_string(), "0", message])))
    }
    /// `resolve` or `reject` by `Result`.
    pub fn respond(&self, id: u32, result: Result<String, String>) {
        match result {
            Ok(json) => self.resolve(id, &json),
            Err(e) => self.reject(id, &e),
        }
    }
    pub fn is_ready(&self) -> bool {
        with(false, |c| c.state(&self.name).is_some_and(|s| s.ready))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    struct Fake(Rc<RefCell<Vec<(String, WebCmd)>>>);
    impl WebControl for Fake {
        fn send(&self, name: &str, cmd: WebCmd) {
            self.0.borrow_mut().push((name.into(), cmd));
        }
        fn state(&self, _name: &str) -> Option<WebState> {
            Some(WebState {
                ready: true,
                zoom_factor: 1.5,
            })
        }
    }

    #[test]
    fn frames_round_trip_between_page_and_rust() {
        let sep = SEP;
        assert_eq!(
            decode_incoming(&format!("i{sep}7{sep}greet{sep}{{\"n\":1}}")),
            WebEvent::Invoke {
                id: 7,
                command: "greet".into(),
                args: "{\"n\":1}".into()
            }
        );
        assert_eq!(
            decode_incoming(&format!("e{sep}tick{sep}42")),
            WebEvent::Event {
                name: "tick".into(),
                payload: "42".into()
            }
        );
        // raw text may itself contain the separator
        assert_eq!(
            decode_incoming(&format!("m{sep}a{sep}b")),
            WebEvent::Message(format!("a{sep}b"))
        );
        // malformed or foreign messages fall back to plain text
        for bad in [
            "hello",
            "i",
            &format!("i{sep}x{sep}c{sep}a"),
            &format!("e{sep}only"),
        ] {
            assert_eq!(
                decode_incoming(bad),
                WebEvent::Message(bad.to_string()),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn replies_and_events_are_framed_for_the_page() {
        let log = std::rc::Rc::new(RefCell::new(Vec::new()));
        set_web_control(Box::new(Fake(log.clone())));
        let p = web("w");
        p.resolve(3, "[1,2]");
        p.reject(4, "nope");
        p.emit("tick", "5");
        p.post_message("hi");
        let sep = SEP;
        let posts: Vec<String> = log
            .borrow()
            .iter()
            .map(|(_, c)| match c {
                WebCmd::Post(f) => f.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            posts,
            [
                format!("r{sep}3{sep}1{sep}[1,2]"),
                format!("r{sep}4{sep}0{sep}nope"),
                format!("e{sep}tick{sep}5"),
                format!("m{sep}hi"),
            ]
        );
    }

    #[test]
    fn json_strings_are_escaped_and_scripts_wrapped() {
        assert_eq!(json_string("a\"b\\c\n"), r#""a\"b\\c\n""#);
        assert_eq!(json_string("\u{1}\u{2028}"), "\"\\u0001\\u2028\"");
        let src = init_script_source(&WebOptions {
            scripts: vec!["window.x = 1".into(), "bad(".into()],
            ..Default::default()
        });
        assert!(src.starts_with("(() => {"));
        assert_eq!(
            src.matches("(0, eval)(").count(),
            2,
            "each script is isolated"
        );
        assert!(src.contains("\"window.x = 1\""));
    }

    #[test]
    fn no_backend_is_a_noop_and_an_installed_one_is_used() {
        assert_eq!(web("a").zoom_factor(), 1.0);
        assert!(!web("a").is_ready());
        web("a").reload();
        web("a").resolve(1, "null"); // all no-ops without a backend
        let log = Rc::new(RefCell::new(Vec::new()));
        set_web_control(Box::new(Fake(log.clone())));
        web("a").set_zoom_factor(99.0);
        let id = web("b").execute_script("1+1");
        assert_eq!(web("a").zoom_factor(), 1.5);
        assert_eq!(
            *log.borrow(),
            vec![
                ("a".to_string(), WebCmd::Zoom(5.0)),
                (
                    "b".to_string(),
                    WebCmd::Script {
                        id,
                        js: "1+1".into()
                    }
                ),
            ]
        );
    }

    /// Writes the init scripts for `tools/bridge_test.mjs` (node) into $BRIDGE_OUT: run by hand.
    #[test]
    #[ignore]
    fn dump_bridge() {
        let Ok(out) = std::env::var("BRIDGE_OUT") else {
            return;
        };
        let open = WebOptions {
            scripts: vec!["window.APP = 'x'; throw new Error('boom')".into(), "window.SECOND = 2".into()],
            no_context_menu: true,
            ..Default::default()
        };
        let pinned = WebOptions {
            allowed_origins: vec!["https://app.example".into()],
            ..Default::default()
        };
        std::fs::write(format!("{out}/open.js"), init_script_source(&open)).unwrap();
        std::fs::write(format!("{out}/pinned.js"), init_script_source(&pinned)).unwrap();
    }
}
