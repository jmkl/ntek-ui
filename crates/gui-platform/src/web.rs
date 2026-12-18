//! Embedded web pages: one WebView2 controller per native view, kept in step with the
//! placeholder elements after every frame. Only built with the `webview` feature.
//!
//! WebView2 creates its controller asynchronously (the callback arrives through the message
//! loop), so a view goes `Creating` -> `Ready`. Bounds and URL changes that arrive while it is
//! still being created are remembered and applied when it is ready.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::rc::Rc;

use gui_core::{NativeContent, NativeView, WebCmd, WebEvent, WebState};
use windows_webview::{EnvironmentOptions, WebViewHost};

use crate::sys;

type Bounds = (i32, i32, i32, i32);

enum State {
    Creating,
    Ready(WebViewHost),
    /// creation failed (no WebView2 runtime, ...): the placeholder stays an empty box
    Failed,
}

struct Entry {
    /// the name application code controls it by (`gui_core::web(name)`)
    name: Option<String>,
    /// commands that arrived before the page could take them (still being created, or its
    /// IPC bridge not registered yet)
    pending: Vec<WebCmd>,
    /// The bridge script is registered (always true for unnamed views, which have none).
    /// WebView2 applies a document-created script only to navigations that start after its
    /// registration has completed, so a named view waits for this before its first navigate.
    ipc_ready: bool,
    /// application scripts registered after the bridge (fixed at creation)
    options: gui_core::WebOptions,
    /// the security rules, shared with the event handlers
    guard: Rc<RefCell<gui_core::WebGuard>>,
    url: String,
    /// what the page was last navigated to / given
    shown_url: Option<String>,
    bounds: Bounds,
    applied_bounds: Option<Bounds>,
    /// `no_input` was applied to the page's windows (they are enabled again if the view goes)
    input_off: bool,
    /// what the page's own input blocker was last told (`None`: never installed)
    page_input_off: Option<bool>,
    input_warned: bool,
    state: State,
}

#[derive(Default)]
struct Inner {
    views: HashMap<u64, Entry>,
    /// the window is going away: late creation callbacks must close what they made
    closing: bool,
}

/// Shared with the creation callbacks, which outlive any one call. Everything but `inner` is
/// a separate cell that is never held across a call into WebView2, so commands and events can
/// be queued even while `inner` is borrowed (WebView2 may call back while it is).
#[derive(Clone, Default)]
pub(crate) struct WebManager {
    inner: Rc<RefCell<Inner>>,
    /// commands from application code, run by `flush` outside the window procedure
    outbox: Rc<RefCell<VecDeque<(String, WebCmd)>>>,
    /// what pages reported, delivered by `take_events` from `WM_WEB`
    events: Rc<RefCell<VecDeque<(String, WebEvent)>>>,
    /// what `gui_core::web(name)` getters answer from
    shadow: Rc<RefCell<HashMap<String, WebState>>>,
    hwnd: Rc<Cell<usize>>,
}

/// Reports from one page back to the application, from any WebView2 callback.
#[derive(Clone)]
struct Emitter {
    name: String,
    hwnd: usize,
    events: Rc<RefCell<VecDeque<(String, WebEvent)>>>,
    shadow: Rc<RefCell<HashMap<String, WebState>>>,
}

impl Emitter {
    fn emit(&self, e: WebEvent) {
        if e == WebEvent::Ready {
            if let Some(s) = self.shadow.borrow_mut().get_mut(&self.name) {
                s.ready = true;
            }
        }
        self.events.borrow_mut().push_back((self.name.clone(), e));
        // the event is delivered inside the window procedure, where the runtime is at hand
        sys::post_web(self.hwnd as *mut c_void);
    }
}

/// `gui_core::WebControl` over a `WebManager`.
pub(crate) struct WebCtl {
    mgr: WebManager,
    hwnd: *mut c_void,
}

impl WebCtl {
    pub(crate) fn new(mgr: WebManager, hwnd: *mut c_void) -> Self {
        mgr.hwnd.set(hwnd as usize);
        Self { mgr, hwnd }
    }
}

impl gui_core::WebControl for WebCtl {
    fn send(&self, name: &str, cmd: WebCmd) {
        if let WebCmd::Zoom(z) = &cmd {
            // the getter shows the new value at once
            if let Some(s) = self.mgr.shadow.borrow_mut().get_mut(name) {
                s.zoom_factor = *z;
            }
        }
        self.mgr
            .outbox
            .borrow_mut()
            .push_back((name.to_string(), cmd));
        // applied after the current message: WebView2 calls may send messages to the window
        sys::post_drain(self.hwnd);
    }
    fn state(&self, name: &str) -> Option<WebState> {
        self.mgr.shadow.borrow().get(name).cloned()
    }
}

impl Entry {
    /// Push pending url / bounds changes into a ready page.
    fn apply(&mut self) {
        let State::Ready(host) = &self.state else {
            return;
        };
        if self.applied_bounds != Some(self.bounds) {
            // `set_bounds` is a RECT (left, top, right, bottom), not (x, y, width, height); the
            // sample only ever passes a zero origin, where the two read the same
            let (x, y, w, h) = self.bounds;
            if host.controller().set_bounds(x, y, x + w, y + h).is_ok() {
                self.applied_bounds = Some(self.bounds);
            }
        }
        if self.ipc_ready && self.shown_url.as_deref() != Some(self.url.as_str()) {
            self.guard.borrow_mut().trust(&self.url);
            if host.webview().navigate(self.url.as_str()).is_ok() {
                self.shown_url = Some(self.url.clone());
            }
        }
    }
}

impl WebManager {
    /// Bring the pages in line with `views` (rectangles in device px, client coordinates).
    pub(crate) fn sync(&self, hwnd: *mut c_void, views: &[NativeView]) {
        let mut to_create: Vec<u64> = Vec::new();
        let mut gone: Vec<WebViewHost> = Vec::new();
        {
            let mut g = self.inner.borrow_mut();
            if g.closing {
                return;
            }
            let live: Vec<u64> = views.iter().map(|v| v.key).collect();
            let dead: Vec<u64> = g
                .views
                .keys()
                .copied()
                .filter(|k| !live.contains(k))
                .collect();
            for k in dead {
                if let Some(e) = g.views.remove(&k) {
                    if let Some(n) = &e.name {
                        self.shadow.borrow_mut().remove(n);
                    }
                    if let State::Ready(h) = e.state {
                        gone.push(h);
                    }
                }
            }
            for v in views {
                let NativeContent::Web { url, name, options } = &v.content;
                let bounds = (
                    v.rect.x as i32,
                    v.rect.y as i32,
                    v.rect.w as i32,
                    v.rect.h as i32,
                );
                match g.views.get_mut(&v.key) {
                    Some(e) => {
                        e.bounds = bounds;
                        if e.url != *url {
                            e.url = url.clone();
                        }
                        e.apply();
                        // input can be switched while the view lives (the other settings are fixed)
                        e.options.no_input = options.no_input;
                        let (x, y, w, h) = e.bounds;
                        if !options.no_input && e.input_off {
                            _ = sys::set_children_enabled(
                                hwnd,
                                sys::Rect {
                                    left: x,
                                    top: y,
                                    right: x + w,
                                    bottom: y + h,
                                },
                                true,
                            );
                            e.input_off = false;
                        }
                        if let State::Ready(host) = &e.state {
                            // the page itself ignores input too: the native windows alone were not
                            // enough (and a navigation starts a fresh page)
                            let want = options.no_input;
                            if e.page_input_off != Some(want)
                                && (want || e.page_input_off.is_some())
                            {
                                ffi::set_page_no_input(host, want, e.page_input_off.is_none());
                                e.page_input_off = Some(want);
                            }
                        }
                        if e.options.no_input && matches!(e.state, State::Ready(_)) {
                            // the page's windows appear after creation: keep disabling them
                            if w > 0 && h > 0 {
                                let n = sys::set_children_enabled(
                                    hwnd,
                                    sys::Rect {
                                        left: x,
                                        top: y,
                                        right: x + w,
                                        bottom: y + h,
                                    },
                                    false,
                                );
                                if n == 0 && !e.input_warned {
                                    e.input_warned = true;
                                    eprintln!(
                                        "gui: web_interactive(false): no native window found inside the view yet (the page's own input blocker is on regardless)"
                                    );
                                }
                                e.input_off = true;
                            }
                        }
                    }
                    None => {
                        if let Some(n) = name {
                            self.shadow.borrow_mut().insert(
                                n.clone(),
                                WebState {
                                    ready: false,
                                    zoom_factor: 1.0,
                                },
                            );
                        }
                        g.views.insert(
                            v.key,
                            Entry {
                                name: name.clone(),
                                pending: Vec::new(),
                                ipc_ready: name.is_none(),
                                options: options.clone(),
                                guard: Rc::new(RefCell::new(gui_core::WebGuard::new(options, url))),
                                url: url.clone(),
                                shown_url: None,
                                bounds,
                                applied_bounds: None,
                                input_off: false,
                                page_input_off: None,
                                input_warned: false,
                                state: State::Creating,
                            },
                        );
                        to_create.push(v.key);
                    }
                }
            }
        }
        // the borrow is released before touching WebView2: its callbacks re-enter `inner`
        for h in gone {
            _ = h.close();
        }
        self.hwnd.set(hwnd as usize);
        for key in to_create {
            let inner = self.inner.clone();
            let (events, shadow) = (self.events.clone(), self.shadow.clone());
            let user_data_dir = self
                .inner
                .borrow()
                .views
                .get(&key)
                .and_then(|e| e.options.user_data_dir.clone())
                .filter(|p| !p.as_os_str().is_empty());
            let env = match user_data_dir {
                Some(dir) => {
                    EnvironmentOptions::new().user_data_folder(dir.to_string_lossy().into_owned())
                }
                None => EnvironmentOptions::new(),
            };
            let started = WebViewHost::builder()
                .environment_options(env)
                .create_for_hwnd(hwnd, move |result| {
                    let mut g = inner.borrow_mut();
                    let closing = g.closing;
                    let present = g.views.contains_key(&key);
                    match result {
                        Ok(host) if !closing && present => {
                            if let Some(e) = g.views.get_mut(&key) {
                                // named pages get the IPC bridge before their first navigation
                                let em = e.name.clone().map(|name| Emitter {
                                    name,
                                    hwnd: hwnd as usize,
                                    events: events.clone(),
                                    shadow: shadow.clone(),
                                });

                                ffi::harden(&host, em.as_ref(), &e.guard, &e.options);
                                if let Some(em) = &em {
                                    // `Ready` and the first navigation follow once the bridge is
                                    // registered (`ffi::bootstrapped`); if it can't be, carry on
                                    // without it
                                    if !ffi::wire(&host, em, &inner, key, &e.options, &e.guard) {
                                        e.ipc_ready = true;
                                    }
                                }
                                e.state = State::Ready(host);
                                e.apply();
                                if let (Some(em), State::Ready(host), true) =
                                    (&em, &e.state, e.ipc_ready)
                                {
                                    for cmd in std::mem::take(&mut e.pending) {
                                        ffi::exec(host, cmd, em, &e.guard);
                                    }
                                    em.emit(WebEvent::Ready);
                                }
                            }
                        }
                        // the window or the element went away while it was being created
                        Ok(host) => {
                            drop(g);
                            _ = host.close();
                        }
                        Err(err) => {
                            eprintln!("gui: web view could not be created: {err:?}");
                            if let Some(e) = g.views.get_mut(&key) {
                                e.state = State::Failed;
                            }
                        }
                    }
                });
            if let Err(err) = started {
                eprintln!("gui: web view could not be started: {err:?}");
                if let Some(e) = self.inner.borrow_mut().views.get_mut(&key) {
                    e.state = State::Failed;
                }
            }
        }
    }

    /// Run the commands application code queued. Called outside the window procedure.
    pub(crate) fn flush(&self) {
        loop {
            let next = self.outbox.borrow_mut().pop_front();
            let Some((name, cmd)) = next else { break };
            // `sync` is running (WebView2 called back into the window): try again afterwards
            let Ok(mut g) = self.inner.try_borrow_mut() else {
                self.outbox.borrow_mut().push_front((name, cmd));
                sys::post_drain(self.hwnd.get() as *mut c_void);
                break;
            };
            let Some(e) = g
                .views
                .values_mut()
                .find(|e| e.name.as_deref() == Some(name.as_str()))
            else {
                continue; // no such view (yet): dropped
            };
            let em = Emitter {
                name,
                hwnd: self.hwnd.get(),
                events: self.events.clone(),
                shadow: self.shadow.clone(),
            };
            match &e.state {
                State::Ready(host) if e.ipc_ready => ffi::exec(host, cmd, &em, &e.guard),
                State::Ready(_) | State::Creating => e.pending.push(cmd),
                State::Failed => {}
            }
        }
    }

    /// What pages reported since the last call.
    pub(crate) fn take_events(&self) -> Vec<(String, WebEvent)> {
        self.events.borrow_mut().drain(..).collect()
    }

    /// The window moved: the pages need to know (popups and context menus follow it).
    pub(crate) fn window_moved(&self) {
        let g = self.inner.borrow();
        for e in g.views.values() {
            if let State::Ready(h) = &e.state {
                _ = h.controller().notify_parent_window_position_changed();
            }
        }
    }

    /// The window is closing: shut every page down, and any still being created when they
    /// arrive.
    pub(crate) fn close_all(&self) {
        let hosts: Vec<WebViewHost> = {
            self.outbox.borrow_mut().clear();
            self.shadow.borrow_mut().clear();
            let mut g = self.inner.borrow_mut();
            g.closing = true;
            g.views
                .drain()
                .filter_map(|(_, e)| match e.state {
                    State::Ready(h) => Some(h),
                    _ => None,
                })
                .collect()
        };
        for h in hosts {
            _ = h.close();
        }
    }
}

/// The only code that talks to windows-webview beyond what the layout sync needs.
mod ffi {
    use super::*;

    /// Tell the application (when the view is named) or the log that a rule stopped something.
    fn report(em: Option<&Emitter>, what: &str, uri: &str) {
        match em {
            Some(em) => em.emit(WebEvent::Blocked {
                what: what.to_string(),
                uri: uri.to_string(),
            }),
            None => eprintln!("gui: web view blocked {what}: {uri}"),
        }
    }

    fn keep(
        host: &WebViewHost,
        what: &str,
        r: windows_core::Result<windows_webview::EventRegistration>,
    ) {
        match r {
            // the registration unsubscribes when dropped: keep it for the life of the page
            Ok(reg) => host.retain(reg),
            Err(e) => eprintln!("gui: web view {what} handler failed: {e:?}"),
        }
    }

    /// The locked-down defaults and the rules of `options`, for every view (named or not):
    /// settings, navigation limits, permissions, downloads, new windows, crash reports.
    pub(super) fn harden(
        host: &WebViewHost,
        em: Option<&Emitter>,
        guard: &Rc<RefCell<gui_core::WebGuard>>,
        o: &gui_core::WebOptions,
    ) {
        let wv = host.webview();
        match wv.settings() {
            Ok(s) => {
                let dev = o.dev_tools.unwrap_or(cfg!(debug_assertions));
                let log = |what: &str, r: windows_core::Result<()>| {
                    if let Err(e) = r {
                        eprintln!("gui: web view setting {what} failed: {e:?}");
                    }
                };
                log("dev tools", s.set_dev_tools_enabled(dev));
                log("host objects", s.set_host_objects_allowed(false));
                log(
                    "context menu",
                    s.set_default_context_menus_enabled(!o.no_context_menu),
                );
                if let Some(ua) = &o.user_agent {
                    log("user agent", s.set_user_agent(ua));
                }
            }
            Err(e) => eprintln!("gui: web view settings unavailable: {e:?}"),
        }

        let (e1, g1) = (em.cloned(), guard.clone());
        keep(
            host,
            "navigation",
            wv.on_navigation_starting(move |args| {
                let uri = args.uri();
                if g1.borrow().navigation_allowed(&uri) {
                    g1.borrow_mut().navigated(&uri);
                } else {
                    _ = args.set_cancel(true);
                    report(e1.as_ref(), "navigation", &uri);
                }
            }),
        );

        if !o.allow_new_windows {
            let e2 = em.cloned();
            keep(
                host,
                "new window",
                wv.on_new_window_requested(move |args| {
                    _ = args.set_handled(true);
                    let uri = args.uri();
                    match &e2 {
                        Some(e) => e.emit(WebEvent::NewWindow(uri)),
                        None => eprintln!("gui: web view blocked new window: {uri}"),
                    }
                }),
            );
        }
        if !o.allow_permissions {
            let e3 = em.cloned();
            keep(
                host,
                "permission",
                wv.on_permission_requested(move |args| {
                    _ = args.set_state(windows_webview::PermissionState::Deny);
                    report(e3.as_ref(), "permission", &args.uri());
                }),
            );
        }
        if !o.allow_downloads {
            let e4 = em.cloned();
            keep(
                host,
                "download",
                wv.on_download_starting(move |args| {
                    _ = args.set_cancel(true);
                    let uri = args
                        .download_operation()
                        .map(|d| d.uri())
                        .unwrap_or_default();
                    report(e4.as_ref(), "download", &uri);
                }),
            );
        }
        let e5 = em.cloned();
        keep(
            host,
            "process failed",
            wv.on_process_failed(move |args| {
                let kind = format!("{:?}", args.kind());
                match &e5 {
                    Some(e) => e.emit(WebEvent::Crashed(kind)),
                    None => eprintln!("gui: web view process failed: {kind}"),
                }
            }),
        );
    }

    /// Install the page -> application half (called once, before the first navigation).
    /// Page messages are untrusted input: the application decides what to do with them.
    /// Returns false if the bridge script could not even be submitted.
    pub(super) fn wire(
        host: &WebViewHost,
        em: &Emitter,
        inner: &Rc<RefCell<Inner>>,
        key: u64,
        options: &gui_core::WebOptions,
        guard: &Rc<RefCell<gui_core::WebGuard>>,
    ) -> bool {
        let wv = host.webview();
        let em = em.clone();
        match wv.on_web_message_received({
            let em = em.clone();
            let guard = guard.clone();
            move |args| {
                // only the allowed documents may talk to the application
                let source = args.source();
                if !guard.borrow().message_allowed(&source) {
                    report(Some(&em), "message", &source);
                    return;
                }
                // the bridge always sends strings; anything else arrives as its JSON text
                let text = args
                    .try_web_message_as_string()
                    .unwrap_or_else(|_| args.web_message_as_json());
                em.emit(gui_core::decode_incoming(&text));
            }
        }) {
            // the registration unsubscribes when dropped: keep it for the life of the page
            Ok(reg) => host.retain(reg),
            Err(e) => eprintln!("gui: web view message handler failed: {e:?}"),
        }
        // the bridge, then each application script as its own registration (they run in this
        // order, and a script that doesn't parse only loses itself); the view starts when the
        // last one is in
        let scripts = gui_core::init_scripts(options);
        let last = scripts.len() - 1;
        let mut submitted = Ok(());
        for (i, source) in scripts.iter().enumerate() {
            let (inner2, em2) = (inner.clone(), em.clone());
            let r = wv.add_script_to_execute_on_document_created(source, move |r| {
                if let Err(e) = r {
                    eprintln!("gui: web view script {i} failed: {e:?}");
                }
                if i == last {
                    bootstrapped(&inner2, key, &em2);
                }
            });
            if let Err(e) = &r {
                eprintln!("gui: web view script {i} failed: {e:?}");
                if i == 0 {
                    submitted = r.map(|_| ());
                    break;
                }
                if i == last {
                    // its callback will never run: don't leave the view waiting
                    bootstrapped(&inner, key, &em);
                }
            }
        }
        submitted.is_ok()
    }

    /// The bridge script is registered (or failed to be): start the page and release what was
    /// queued meanwhile.
    fn bootstrapped(inner: &Rc<RefCell<Inner>>, key: u64, em: &Emitter) {
        let mut g = inner.borrow_mut();
        let Some(e) = g.views.get_mut(&key) else {
            return; // the view went away while it was waiting
        };
        e.ipc_ready = true;
        e.apply();
        if let State::Ready(host) = &e.state {
            for cmd in std::mem::take(&mut e.pending) {
                exec(host, cmd, em, &e.guard);
            }
            em.emit(WebEvent::Ready);
        }
    }

    /// One command from application code.
    /// Make the page itself ignore the mouse and keyboard (or listen again): capture-phase
    /// listeners that cancel the events before the page sees them, `pointer-events: none` for
    /// good measure, and the focus pushed out. `first` installs the listeners for every later
    /// page too; each change adds a tiny setter that runs after the earlier ones.
    pub(super) fn set_page_no_input(host: &WebViewHost, off: bool, first: bool) {
        const INSTALL: &str = r#"(function(){
  if (window.__guiNoInputInstalled) return;
  window.__guiNoInputInstalled = true;
  var block = function(e){ if (window.__guiNoInput) { e.preventDefault(); e.stopImmediatePropagation(); } };
  ['mousedown','mouseup','click','dblclick','auxclick','contextmenu','wheel','pointerdown','pointerup',
   'touchstart','touchend','keydown','keyup','keypress','dragstart','selectstart']
    .forEach(function(t){ window.addEventListener(t, block, {capture:true, passive:false}); });
  window.addEventListener('focusin', function(e){ if (window.__guiNoInput && e.target && e.target.blur) e.target.blur(); }, true);
  var css = document.createElement('style');
  css.textContent = 'html.gui-no-input, html.gui-no-input * { pointer-events: none !important; user-select: none !important; }';
  (document.head || document.documentElement).appendChild(css);
})();"#;
        let set = format!(
            "(function(){{ window.__guiNoInput = {off}; var h = document.documentElement; if (h) h.classList.toggle('gui-no-input', {off}); if ({off} && document.activeElement && document.activeElement.blur) document.activeElement.blur(); }})();"
        );
        let wv = host.webview();
        if first {
            _ = wv.add_script_to_execute_on_document_created(INSTALL, |r| {
                if let Err(e) = r {
                    eprintln!("gui: web_interactive: install failed: {e:?}");
                }
            });
            _ = wv.execute_script(INSTALL, |_: windows_core::Result<String>| {});
        }
        _ = wv.add_script_to_execute_on_document_created(&set, |r| {
            if let Err(e) = r {
                eprintln!("gui: web_interactive: flag failed: {e:?}");
            }
        });
        _ = wv.execute_script(&set, |_: windows_core::Result<String>| {});
    }

    pub(super) fn exec(
        host: &WebViewHost,
        cmd: WebCmd,
        em: &Emitter,
        guard: &Rc<RefCell<gui_core::WebGuard>>,
    ) {
        let wv = host.webview();

        let r = match cmd {
            WebCmd::Navigate(url) => {
                guard.borrow_mut().trust(&url); // the app's own navigation is allowed
                wv.navigate(url.as_str())
            }
            WebCmd::Stop => wv.stop(),
            WebCmd::OpenDevTools => wv.open_dev_tools_window(),
            WebCmd::ClearCookies => wv.cookie_manager().and_then(|c| c.delete_all_cookies()),
            WebCmd::Reload => wv.reload(),
            WebCmd::Back => wv.go_back(),
            WebCmd::Forward => wv.go_forward(),
            WebCmd::Zoom(z) => host.controller().set_zoom_factor(z),
            WebCmd::Post(text) => wv.post_web_message_as_string(text.as_str()),
            WebCmd::AddScript(js) => {
                // for the pages to come ...
                let r = wv.add_script_to_execute_on_document_created(js.as_str(), |r| {
                    if let Err(e) = r {
                        eprintln!("gui: add_script registration failed: {e:?}");
                    }
                });
                if let Err(e) = r {
                    eprintln!("gui: add_script registration failed: {e:?}");
                }
                // ... and the page that is already there
                wv.execute_script(js.as_str(), |_: windows_core::Result<String>| {})
            }
            WebCmd::Script { id, js } => {
                let em = em.clone();
                wv.execute_script(js.as_str(), move |res: windows_core::Result<String>| {
                    em.emit(WebEvent::ScriptResult {
                        id,
                        result: res.map_err(|e| format!("{e:?}")),
                    });
                })
            }
        };
        if let Err(e) = r {
            eprintln!("gui: web view command failed: {e:?}");
        }
    }
}
