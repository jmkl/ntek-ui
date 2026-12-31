//! Web view control and messaging from application code.
//!
//! Give a web view a name in the view, then talk to it from anywhere on the UI thread:
//!
//! ```ignore
//! // view:  widgets::webview("https://example.com").web_name("docs")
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
use std::path::PathBuf;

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
        /// id to answer with `resolve` / `reject`
        id: u32,
        /// command name the page passed
        command: String,
        /// arguments as JSON text
        args: String,
    },
    /// The page called `window.ipc.emit(name, payload)`. `payload` is JSON text.
    Event {
        /// event name given by the page
        name: String,
        /// JSON text of the payload
        payload: String,
    },
    /// A security rule stopped something: `what` is `"navigation"`, `"message"`, `"permission"`
    /// or `"download"`, `uri` the page or target involved.
    Blocked {
        /// which rule fired (`"navigation"`, `"message"`, `"permission"`, `"download"`)
        what: String,
        /// the page or target involved
        uri: String,
    },
    /// A shortcut was pressed while the page had the keyboard: ctrl or alt with a key, or an F
    /// key. `spec` is in `Hotkey::parse` form (`"ctrl+t"`, `"ctrl+shift+tab"`). The page keeps
    /// its own behaviour; the app's `Keymap` runs as if the key had been pressed in the app's
    /// window, so shortcuts work whichever of the two has the keyboard. An app does not have
    /// to handle this event.
    Key {
        /// the key combination, e.g. `"ctrl+shift+tab"`
        spec: String,
        /// true for auto-repeat while the key is held
        repeat: bool,
    },
    /// The page asked for a new window (`window.open`, `target=_blank`); none was opened. Open
    /// the link yourself if you want it.
    NewWindow(String),
    /// The browser process behind the page failed (`kind` is a debug name). A renderer crash
    /// can be recovered with `reload()`.
    Crashed(String),
    /// Result of `execute_script`: the JSON text of the value, or the error text.
    ScriptResult {
        /// id returned by `execute_script`
        id: u32,
        /// the JSON text of the value, or the error text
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
/// - shortcuts (ctrl / alt combinations, F keys) are reported automatically, see `WebEvent::Key`
/// - `ipc.postMessage(textOrObject)` / `ipc.onmessage = (text) => ..`: raw text channel
///
/// Frames (fields joined by `SEP`): page to Rust `i,id,command,json` `e,name,json` `m,text` `k,hotkey,repeat(1|0)`;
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
  // Shortcuts (ctrl / alt combinations, F keys) are also reported to the app, so its keymap
  // works while the page has the keyboard. The page still sees the key as usual.
  const NAMES = { ' ': 'space', ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down',
    Escape: 'esc', Enter: 'enter', Tab: 'tab', Backspace: 'backspace', Delete: 'delete', Home: 'home',
    End: 'end', PageUp: 'pageup', PageDown: 'pagedown' };
  addEventListener('keydown', (e) => {
    if (e.isComposing || e.metaKey || e.getModifierState('AltGraph')) return;
    const f = /^F([1-9]|1[0-2])$/.test(e.key);
    if (!f && !(e.ctrlKey || e.altKey)) return;
    const k = NAMES[e.key] || (f ? e.key.toLowerCase() : e.key.length === 1 ? e.key.toLowerCase() : '');
    if (!k || k === 'control' || k === 'alt') return;
    send('k', (e.ctrlKey ? 'ctrl+' : '') + (e.altKey ? 'alt+' : '') + (e.shiftKey ? 'shift+' : '') + k, e.repeat ? '1' : '0');
  }, true);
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

/// What a web view is created with (settings are fixed for the life of the view).
///
/// The defaults are the locked-down ones: dev tools only in debug builds, no host objects,
/// pages cannot ask for permissions (camera, location, ...), start downloads or open windows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebOptions {
    /// Run in every page after `window.ipc` exists and before the page's own scripts (named
    /// views).
    pub scripts: Vec<String>,
    /// Origins (`"https://app.example"`; a `data:` page is `"null"`) whose pages get
    /// `window.ipc` and may message the app, frames included. Empty: only the page the view
    /// shows (same origin as the top-level document), never other frames. Named views.
    pub allowed_origins: Vec<String>,
    /// Navigations to other origins are cancelled (`WebEvent::Blocked`). Empty: any. The
    /// origin of the view's URL, and of what `WebController::navigate` / a changed URL asks
    /// for, is always allowed.
    pub allowed_navigation: Vec<String>,
    /// `None`: dev tools (F12, "Inspect") in debug builds only.
    pub dev_tools: Option<bool>,
    /// Hide the browser's right-click menu.
    pub no_context_menu: bool,
    /// Let the page's permission requests (camera, microphone, location, clipboard, ...)
    /// through to the browser's own prompt. Otherwise they are denied (`WebEvent::Blocked`).
    pub allow_permissions: bool,
    /// Let pages download files. Otherwise downloads are cancelled (`WebEvent::Blocked`).
    pub allow_downloads: bool,
    /// Let pages open browser windows. Otherwise `WebEvent::NewWindow(uri)` and nothing opens.
    pub allow_new_windows: bool,
    /// `User-Agent` string to send; `None` keeps the browser's.
    pub user_agent: Option<String>,
    /// Folder where WebView2 keeps this view's persistent data (cache, cookies, login
    /// sessions, ...). `None` (default) uses WebView2's default folder for the app.
    /// Views given the same folder share cookies and storage; give a view its own folder
    /// to isolate it (or to keep its data in a place you choose). Fixed when the view is
    /// created: changing it afterwards has no effect.
    pub user_data_dir: Option<PathBuf>,
}

// ---- origins and the rules that use them

/// The origin of a URL as `location.origin` reports it: `scheme://host[:port]` lower-cased with
/// default ports dropped; `"null"` for URLs that have none (`data:`, `about:`, `blob:`, `file:`).
pub fn origin_of(url: &str) -> String {
    let url = url.trim();
    let Some((scheme, rest)) = url.split_once("://") else {
        return "null".into();
    };
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https" | "ws" | "wss" | "ftp") {
        return "null".into();
    }
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = auth
        .rsplit_once('@')
        .map_or(auth, |(_, h)| h)
        .to_ascii_lowercase();
    let (host, port) = match host.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || h.contains(']') => {
            (h.to_string(), Some(p.to_string()))
        }
        _ => (host, None),
    };
    let default = match scheme.as_str() {
        "http" | "ws" => "80",
        "https" | "wss" => "443",
        _ => "21",
    };
    match port {
        Some(p) if p != default && !p.is_empty() => format!("{scheme}://{host}:{p}"),
        _ => format!("{scheme}://{host}"),
    }
}

/// The security decisions of one web view, shared by the backend's event handlers.
#[derive(Clone, Debug, Default)]
pub struct WebGuard {
    allowed_origins: Vec<String>,
    allowed_navigation: Vec<String>,
    /// origins the application itself navigated to
    trusted: Vec<String>,
    /// the top-level document's URL
    top: String,
}

impl WebGuard {
    /// Guard for a view with options `o`, trusting the origin of `initial_url`.
    pub fn new(o: &WebOptions, initial_url: &str) -> WebGuard {
        let norm = |l: &[String]| {
            l.iter()
                .map(|x| x.trim_end_matches('/').to_ascii_lowercase())
                .collect()
        };
        let mut g = WebGuard {
            allowed_origins: norm(&o.allowed_origins),
            allowed_navigation: norm(&o.allowed_navigation),
            ..Default::default()
        };
        g.trust(initial_url);
        g
    }

    /// The application navigates to `url` itself: its origin is allowed from now on.
    pub fn trust(&mut self, url: &str) {
        let o = origin_of(url);
        if !self.trusted.contains(&o) {
            self.trusted.push(o);
        }
    }

    /// Whether navigating to `uri` is allowed: always without a navigation allowlist, otherwise only to trusted or listed origins.
    pub fn navigation_allowed(&self, uri: &str) -> bool {
        if self.allowed_navigation.is_empty() {
            return true;
        }
        let o = origin_of(uri);
        self.trusted.contains(&o) || self.allowed_navigation.contains(&o)
    }

    /// A top-level navigation to `uri` went ahead.
    pub fn navigated(&mut self, uri: &str) {
        self.top = uri.to_string();
    }

    /// May a message from the document at `source` reach the application?
    pub fn message_allowed(&self, source: &str) -> bool {
        let o = origin_of(source);
        if !self.allowed_origins.is_empty() {
            return self.allowed_origins.contains(&o);
        }
        self.top.is_empty() || o == origin_of(&self.top)
    }
}

/// The scripts registered for a named view. Each registration is the bridge (restricted to
/// the allowed origins; defining it twice is a no-op) followed by one application script, so
/// a registration works whatever order the browser runs them in, and one that doesn't parse
/// only loses itself. The application script runs inside a function of its own (`return` and
/// top-level `const`s are fine) and inside `try`; it is plain source, not `eval`ed, so a
/// page's Content-Security-Policy (no `unsafe-eval`) can't block it. With no application
/// scripts there is one registration: the bridge alone.
pub fn init_scripts(o: &WebOptions) -> Vec<String> {
    let origins = format!(
        "[{}]",
        o.allowed_origins
            .iter()
            .map(|x| json_string(x))
            .collect::<Vec<_>>()
            .join(",")
    );
    let bridge = BRIDGE_JS.replacen("/*ORIGINS*/[]", &origins, 1);
    if o.scripts.is_empty() {
        return vec![bridge];
    }
    o.scripts
        .iter()
        .map(|js| {
            format!(
                "{bridge}\n(function () {{\ntry {{\n{js}\n}} catch (e) {{ console.error('initialization script failed:', e); }}\n}})();"
            )
        })
        .collect()
}

/// All of [`init_scripts`] as one source text (what a single registration would hold).
pub fn init_script_source(o: &WebOptions) -> String {
    init_scripts(o).join("\n")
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
        Some("k") => {
            if let (Some(spec), Some(repeat)) = (parts.next(), parts.next()) {
                return WebEvent::Key {
                    spec: spec.to_string(),
                    repeat: repeat == "1",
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
    /// Load the URL.
    Navigate(String),
    /// Reload the current page.
    Reload,
    /// Go back in history.
    Back,
    /// Go forward in history.
    Forward,
    /// Set the zoom factor (1.0 = 100 %).
    Zoom(f64),
    /// Run JavaScript; the result comes back as `WebEvent::ScriptResult`.
    Script {
        /// id echoed in the result
        id: u32,
        /// the script source
        js: String,
    },
    /// Run the script now and at the start of every later page load of this view.
    AddScript(String),
    /// Send a framed message to the page.
    Post(String),
    /// DevTools window (when `WebOptions::dev_tools` allows it)
    OpenDevTools,
    /// Delete every cookie of the view's profile.
    ClearCookies,
    /// Stop the current navigation.
    Stop,
}

/// What the backend currently knows about a web view.
#[derive(Clone, Debug, PartialEq)]
pub struct WebState {
    /// true once the browser is up and commands apply right away
    pub ready: bool,
    /// current zoom factor (1.0 = 100 %)
    pub zoom_factor: f64,
}

/// What the backend provides. All methods have no-op defaults.
pub trait WebControl {
    /// Carry out a command on the view called `_name`.
    fn send(&self, _name: &str, _cmd: WebCmd) {}
    /// What is known about the view called `_name`, or `None` if there is no such view.
    fn state(&self, _name: &str) -> Option<WebState> {
        None
    }
}

thread_local! {
    static CONTROL: RefCell<Option<Box<dyn WebControl>>> = const { RefCell::new(None) };
    static NEXT_SCRIPT: Cell<u32> = const { Cell::new(1) };
}

/// Install the backend's web view control.
pub fn set_web_control(c: Box<dyn WebControl>) {
    CONTROL.with(|w| *w.borrow_mut() = Some(c));
}

/// Handle to the web view called `name` (see the module docs).
#[derive(Clone, Debug)]
pub struct WebController {
    name: String,
}

/// Handle to the web view called `name`.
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

    /// Navigate the view to `url`.
    pub fn navigate(&self, url: impl Into<String>) {
        self.send(WebCmd::Navigate(url.into()))
    }
    /// Reload the current page.
    pub fn reload(&self) {
        self.send(WebCmd::Reload)
    }
    /// Go back in history.
    pub fn go_back(&self) {
        self.send(WebCmd::Back)
    }
    /// Go forward in history.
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
    /// Run `js` in the current page now and at the start of every page the view loads
    /// later (before the page's own scripts, like `web_init_script` but at runtime). The
    /// script stays registered for the life of the view.
    pub fn add_script(&self, js: impl Into<String>) {
        self.send(WebCmd::AddScript(js.into()))
    }
    /// Send text to the page: `window.ipc.onmessage` gets it. For structured data send JSON
    /// text and `JSON.parse` it there.
    /// Open the browser's developer tools window (needs `dev_tools`: on by default in debug
    /// builds only).
    pub fn open_dev_tools(&self) {
        self.send(WebCmd::OpenDevTools)
    }
    /// Delete every cookie of the view's profile.
    pub fn clear_cookies(&self) {
        self.send(WebCmd::ClearCookies)
    }
    /// Stop the current navigation.
    pub fn stop(&self) {
        self.send(WebCmd::Stop)
    }
    /// Send `text` to the page: `window.ipc.onmessage` gets it. Send JSON text for structured data.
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
    /// Whether the browser behind the view is up.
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
    fn a_shortcut_frame_decodes() {
        let sep = SEP;
        assert_eq!(
            decode_incoming(&format!("k{sep}ctrl+shift+tab{sep}1")),
            WebEvent::Key {
                spec: "ctrl+shift+tab".into(),
                repeat: true
            }
        );
        // a malformed frame is plain text, never a shortcut
        assert_eq!(
            decode_incoming(&format!("k{sep}ctrl+t")),
            WebEvent::Message(format!("k{sep}ctrl+t"))
        );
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
    fn origins_are_normalized_like_location_origin() {
        assert_eq!(
            origin_of("https://App.Example/a/b?q#h"),
            "https://app.example"
        );
        assert_eq!(origin_of("https://app.example:443/"), "https://app.example");
        assert_eq!(
            origin_of("http://localhost:8080/x"),
            "http://localhost:8080"
        );
        assert_eq!(
            origin_of("http://user:pw@host.test:80/"),
            "http://host.test"
        );
        assert_eq!(origin_of("data:text/html,hi"), "null");
        assert_eq!(origin_of("about:blank"), "null");
        assert_eq!(origin_of("file:///c:/x.html"), "null");
        assert_eq!(origin_of("garbage"), "null");
        assert_eq!(origin_of("http://[::1]:3000/"), "http://[::1]:3000");
    }

    #[test]
    fn the_guard_limits_navigation_and_message_sources() {
        let opts = WebOptions {
            allowed_navigation: vec!["https://docs.example/".into()],
            ..Default::default()
        };
        let mut g = WebGuard::new(&opts, "https://app.example/index.html");
        assert!(
            g.navigation_allowed("https://app.example/other"),
            "the view's own origin"
        );
        assert!(g.navigation_allowed("https://docs.example/x"));
        assert!(!g.navigation_allowed("https://evil.example/"));
        assert!(!g.navigation_allowed("data:text/html,x"));
        g.trust("https://later.example/page"); // the app navigated there on purpose
        assert!(g.navigation_allowed("https://later.example/else"));

        // no list: everything goes
        let open = WebGuard::new(&WebOptions::default(), "https://a.test/");
        assert!(open.navigation_allowed("https://anything.test/"));

        // messages: by default only from the top-level document's origin
        g.navigated("https://app.example/index.html");
        assert!(g.message_allowed("https://app.example/other.html"));
        assert!(!g.message_allowed("https://evil.example/frame.html"));
        // an allow-list replaces that rule
        let pinned = WebGuard::new(
            &WebOptions {
                allowed_origins: vec!["https://api.example".into()],
                ..Default::default()
            },
            "https://app.example/",
        );
        assert!(pinned.message_allowed("https://api.example/x"));
        assert!(!pinned.message_allowed("https://app.example/"));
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
        assert!(
            !src.contains("eval"),
            "a page CSP without unsafe-eval must not matter"
        );
        let all = init_scripts(&WebOptions {
            scripts: vec!["window.x = 1".into(), "bad(".into()],
            ..Default::default()
        });
        assert_eq!(all.len(), 2, "one registration per script");
        assert!(all[0].starts_with("(() => {") && all[0].contains("window.x = 1"));
        assert!(all[1].starts_with("(() => {") && all[1].contains("bad("));
        assert_eq!(init_scripts(&WebOptions::default()).len(), 1);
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
            scripts: vec![
                "window.APP = 'x'; throw new Error('boom')".into(),
                "window.SECOND = 2".into(),
            ],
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
