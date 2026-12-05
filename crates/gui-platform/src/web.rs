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
use windows_webview::WebViewHost;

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
    url: String,
    /// what the page was last navigated to / given
    shown_url: Option<String>,
    bounds: Bounds,
    applied_bounds: Option<Bounds>,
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
                                url: url.clone(),
                                shown_url: None,
                                bounds,
                                applied_bounds: None,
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
            let started = WebViewHost::builder().create_for_hwnd(hwnd, move |result| {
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
                            if let Some(em) = &em {
                                // `Ready` and the first navigation follow once the bridge is
                                // registered (`ffi::bootstrapped`); if it can't be, carry on
                                // without it
                                if !ffi::wire(&host, em, &inner, key, &e.options) {
                                    e.ipc_ready = true;
                                }
                            }
                            e.state = State::Ready(host);
                            e.apply();
                            if let (Some(em), State::Ready(host), true) =
                                (&em, &e.state, e.ipc_ready)
                            {
                                for cmd in std::mem::take(&mut e.pending) {
                                    ffi::exec(host, cmd, em);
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
                State::Ready(host) if e.ipc_ready => ffi::exec(host, cmd, &em),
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

    /// Install the page -> application half (called once, before the first navigation).
    /// Page messages are untrusted input: the application decides what to do with them.
    /// Returns false if the bridge script could not even be submitted.
    pub(super) fn wire(
        host: &WebViewHost,
        em: &Emitter,
        inner: &Rc<RefCell<Inner>>,
        key: u64,
        options: &gui_core::WebOptions,
    ) -> bool {
        let wv = host.webview();
        let em = em.clone();
        match wv.on_web_message_received({
            let em = em.clone();
            move |args| {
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
        let inner = inner.clone();
        let source = gui_core::init_script_source(options);
        let submitted = wv.add_script_to_execute_on_document_created(&source, move |r| {
            if let Err(e) = r {
                eprintln!("gui: web view ipc script failed: {e:?}");
            }
            bootstrapped(&inner, key, &em);
        });
        if let Err(e) = &submitted {
            eprintln!("gui: web view ipc script failed: {e:?}");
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
                exec(host, cmd, em);
            }
            em.emit(WebEvent::Ready);
        }
    }

    /// One command from application code.
    pub(super) fn exec(host: &WebViewHost, cmd: WebCmd, em: &Emitter) {
        let wv = host.webview();
        let r = match cmd {
            WebCmd::Navigate(url) => wv.navigate(url.as_str()),
            WebCmd::Reload => wv.reload(),
            WebCmd::Back => wv.go_back(),
            WebCmd::Forward => wv.go_forward(),
            WebCmd::Zoom(z) => host.controller().set_zoom_factor(z),
            WebCmd::Post(text) => wv.post_web_message_as_string(text.as_str()),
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
