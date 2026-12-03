//! Embedded web pages: one WebView2 controller per native view, kept in step with the
//! placeholder elements after every frame. Only built with the `webview` feature.
//!
//! WebView2 creates its controller asynchronously (the callback arrives through the message
//! loop), so a view goes `Creating` -> `Ready`. Bounds and URL changes that arrive while it is
//! still being created are remembered and applied when it is ready.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

use gui_core::{NativeContent, NativeView};
use windows_webview::WebViewHost;

type Bounds = (i32, i32, i32, i32);

enum State {
    Creating,
    Ready(WebViewHost),
    /// creation failed (no WebView2 runtime, ...): the placeholder stays an empty box
    Failed,
}

struct Entry {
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

/// Shared with the creation callbacks, which outlive any one call.
#[derive(Clone, Default)]
pub(crate) struct WebManager {
    inner: Rc<RefCell<Inner>>,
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
        if self.shown_url.as_deref() != Some(self.url.as_str()) {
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
                if let Some(Entry {
                    state: State::Ready(h),
                    ..
                }) = g.views.remove(&k)
                {
                    gone.push(h);
                }
            }
            for v in views {
                let NativeContent::Web { url } = &v.content;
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
                        g.views.insert(
                            v.key,
                            Entry {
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
        for key in to_create {
            let inner = self.inner.clone();
            let started = WebViewHost::builder().create_for_hwnd(hwnd, move |result| {
                let mut g = inner.borrow_mut();
                let closing = g.closing;
                let present = g.views.contains_key(&key);
                match result {
                    Ok(host) if !closing && present => {
                        if let Some(e) = g.views.get_mut(&key) {
                            e.state = State::Ready(host);
                            e.apply();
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
