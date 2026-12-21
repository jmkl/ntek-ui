//! Toasts: short notices that appear in a corner of the window and go away by themselves.
//!
//! Call from anywhere on the UI thread (usually `update`); the library queues, draws,
//! animates and times them out:
//!
//! ```ignore
//! use gui::ui::{toast, Toast};
//! toast("Saved");                                            // info, 3.5 s
//! toast(Toast::new("Export failed").error().detail("disk full"));
//! toast(Toast::new("Deleted 3 items").action("Undo", Msg::Undo)); // button sends a message
//! toast(Toast::new("Syncing…").key("sync").sticky());        // same key: replaced in place
//! gui::ui::dismiss_toast("sync");
//! ```
//!
//! Click a toast to dismiss it. The timer pauses while the pointer is over the stack. At most
//! five are shown; the oldest leaves when a sixth arrives. The look follows the theme
//! (`gui_widgets::theme` keeps `set_toast_theme` in step); the default is a dark card.

use std::any::Any;
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::time::Instant;

use gui_core::{Color, CursorIcon, Point};
use gui_style::{Animation, Easing, ExitSpace, Styled};

use crate::element::{Element, Overlay, Placement, div, text};
use gui_style::{full, px};

const MAX_SHOWN: usize = 5;
const WIDTH: f32 = 340.0;
/// how long the (empty) stack stays after the last toast, so its exit animation can play
const GRACE_MS: f32 = 320.0;

/// How a toast looks and how long it stays by default: info 3.5 s, success 3 s, warning 5 s, error 7 s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastKind {
    /// Neutral information (the default).
    #[default]
    Info,
    /// Something worked.
    Success,
    /// Something needs attention.
    Warning,
    /// Something failed.
    Error,
}

/// A notice to show. Build it, then hand it to [`toast`].
#[derive(Clone)]
pub struct Toast {
    key: Option<u64>,
    text: String,
    detail: Option<String>,
    kind: ToastKind,
    /// `None`: stays until dismissed
    ms: Option<f32>,
    /// button label + `Rc<dyn Fn() -> M>` (erased: the queue is not generic)
    action: Option<(String, Rc<dyn Any>)>,
}

impl Toast {
    /// A toast with this text: an info toast that disappears after 3.5 s.
    pub fn new(text: impl Into<String>) -> Toast {
        Toast {
            key: None,
            text: text.into(),
            detail: None,
            kind: ToastKind::Info,
            ms: Some(default_ms(ToastKind::Info)),
            action: None,
        }
    }

    fn kind(mut self, kind: ToastKind) -> Toast {
        // a duration the caller set explicitly survives a later kind change
        if self.ms == Some(default_ms(self.kind)) {
            self.ms = Some(default_ms(kind));
        }
        self.kind = kind;
        self
    }
    /// Make it an info toast (the default); an unchanged display time follows the kind.
    pub fn info(self) -> Toast {
        self.kind(ToastKind::Info)
    }
    /// Make it a success toast; an unchanged display time follows the kind (3 s).
    pub fn success(self) -> Toast {
        self.kind(ToastKind::Success)
    }
    /// Make it a warning toast; an unchanged display time follows the kind (5 s).
    pub fn warning(self) -> Toast {
        self.kind(ToastKind::Warning)
    }
    /// Make it an error toast; an unchanged display time follows the kind (7 s).
    pub fn error(self) -> Toast {
        self.kind(ToastKind::Error)
    }

    /// A second, dimmer line.
    pub fn detail(mut self, s: impl Into<String>) -> Toast {
        self.detail = Some(s.into());
        self
    }

    /// Show for this many milliseconds (the default depends on the kind).
    pub fn duration(mut self, ms: f32) -> Toast {
        self.ms = Some(ms.max(1.0));
        self
    }

    /// Stay until clicked or dismissed from code.
    pub fn sticky(mut self) -> Toast {
        self.ms = None;
        self
    }

    /// Showing a toast with a key that is already on screen replaces that one in place (and
    /// restarts its timer) instead of stacking a new one: progress, "saving…", repeats.
    pub fn key(mut self, key: impl Hash) -> Toast {
        self.key = Some(hash_of(&key));
        self
    }

    /// A button on the toast; pressing it dismisses the toast and sends `msg`.
    pub fn action<M: Clone + 'static>(mut self, label: impl Into<String>, msg: M) -> Toast {
        let f: Rc<dyn Fn() -> M> = Rc::new(move || msg.clone());
        self.action = Some((label.into(), Rc::new(f)));
        self
    }
}

impl From<&str> for Toast {
    fn from(s: &str) -> Toast {
        Toast::new(s)
    }
}
impl From<String> for Toast {
    fn from(s: String) -> Toast {
        Toast::new(s)
    }
}

fn default_ms(kind: ToastKind) -> f32 {
    match kind {
        ToastKind::Info => 3500.0,
        ToastKind::Success => 3000.0,
        ToastKind::Warning => 5000.0,
        ToastKind::Error => 7000.0,
    }
}

fn hash_of(k: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    k.hash(&mut h);
    h.finish()
}

// ------------------------------------------------------------------ the queue (from update)

enum Cmd {
    Show(Toast),
    DismissKey(u64),
    DismissId(u64),
    Clear,
}

thread_local! {
    static QUEUE: RefCell<Vec<Cmd>> = const { RefCell::new(Vec::new()) };
    static THEME: std::cell::Cell<ToastTheme> = std::cell::Cell::new(ToastTheme::dark());
}

/// Show a toast. A `&str` / `String` is an info toast with the default time.
pub fn toast(t: impl Into<Toast>) {
    let t = t.into();
    QUEUE.with(|q| q.borrow_mut().push(Cmd::Show(t)));
}

/// Dismiss the toast shown with `Toast::key(key)`.
pub fn dismiss_toast(key: impl Hash) {
    let k = hash_of(&key);
    QUEUE.with(|q| q.borrow_mut().push(Cmd::DismissKey(k)));
}

/// Dismiss every toast.
pub fn clear_toasts() {
    QUEUE.with(|q| q.borrow_mut().push(Cmd::Clear));
}

fn dismiss_id(id: u64) {
    QUEUE.with(|q| q.borrow_mut().push(Cmd::DismissId(id)));
}

// ------------------------------------------------------------------ look

/// Colors and shape of the toast card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToastTheme {
    /// card background (unless `glass` is set)
    pub bg: Color,
    /// text color
    pub fg: Color,
    /// card outline color
    pub border: Color,
    /// accent color of info toasts
    pub info: Color,
    /// accent color of success toasts
    pub success: Color,
    /// accent color of warning toasts
    pub warning: Color,
    /// accent color of error toasts
    pub error: Color,
    /// corner radius, logical px
    pub radius: f32,
    /// the shadow's color (drawn at 35%)
    pub shadow: Color,
    /// frosted glass instead of the solid `bg`
    pub glass: Option<gui_style::Glass>,
}

impl ToastTheme {
    /// The built-in dark card.
    pub fn dark() -> ToastTheme {
        ToastTheme {
            bg: Color::hex(0x1e2430),
            fg: Color::hex(0xe6e9ef),
            border: Color::hex(0x333b4a),
            info: Color::hex(0x4c9aff),
            success: Color::hex(0x3dc97e),
            warning: Color::hex(0xf0b429),
            error: Color::hex(0xf05d5e),
            radius: 10.0,
            shadow: Color::hex(0x000000),
            glass: None,
        }
    }
}

/// The look of toasts from now on. `gui_widgets::theme::apply` / `define` call this.
pub fn set_toast_theme(t: ToastTheme) {
    THEME.with(|c| c.set(t));
}

fn accent(t: &ToastTheme, kind: ToastKind) -> Color {
    match kind {
        ToastKind::Info => t.info,
        ToastKind::Success => t.success,
        ToastKind::Warning => t.warning,
        ToastKind::Error => t.error,
    }
}

// ------------------------------------------------------------------ the stack

struct Item {
    id: u64,
    toast: Toast,
    /// ms left; `None`: sticky
    left: Option<f32>,
}

fn item_name(id: u64) -> String {
    format!("__toast{id}")
}

/// What the `Ui` keeps: the toasts on screen and their clocks.
#[derive(Default)]
pub(crate) struct Toasts {
    items: Vec<Item>,
    seq: u64,
    tick: Option<Instant>,
    /// the empty stack stays until then (exit animations need their parent)
    grace: Option<Instant>,
}

impl Toasts {
    /// Apply what `update` queued, move the clocks, drop what ran out. Returns whether the
    /// stack changed (the view must be rebuilt) and when to wake up next (ms), if ever.
    pub(crate) fn update(&mut self, now: Instant, pointer: Option<Point>) -> (bool, Option<u32>) {
        let had = !self.items.is_empty();
        let mut changed = false;
        let cmds = QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()));
        for cmd in cmds {
            changed = true;
            match cmd {
                Cmd::Show(t) => {
                    let left = t.ms;
                    let same = t
                        .key
                        .and_then(|k| self.items.iter().position(|i| i.toast.key == Some(k)));
                    match same {
                        Some(i) => {
                            self.items[i].toast = t;
                            self.items[i].left = left;
                        }
                        None => {
                            self.seq += 1;
                            self.items.push(Item {
                                id: self.seq,
                                toast: t,
                                left,
                            });
                            if self.items.len() > MAX_SHOWN {
                                self.items.remove(0);
                            }
                        }
                    }
                }
                Cmd::DismissKey(k) => self.items.retain(|i| i.toast.key != Some(k)),
                Cmd::DismissId(id) => self.items.retain(|i| i.id != id),
                Cmd::Clear => self.items.clear(),
            }
        }

        // clocks: paused while the pointer is over any toast
        let dt = match self.tick {
            Some(t) if !self.items.is_empty() => (now - t).as_secs_f32() * 1000.0,
            _ => 0.0,
        };
        self.tick = (!self.items.is_empty()).then_some(now);
        let paused = pointer.is_some_and(|p| {
            self.items
                .iter()
                .any(|i| crate::rect_of(&item_name(i.id)).is_some_and(|r| r.contains(p)))
        });
        if !paused && dt > 0.0 {
            for i in &mut self.items {
                if let Some(l) = &mut i.left {
                    *l -= dt;
                }
            }
            let n = self.items.len();
            self.items.retain(|i| i.left.is_none_or(|l| l > 0.0));
            changed |= self.items.len() != n;
        }

        // the empty stack lingers briefly so the last exit animation has a parent
        if had && self.items.is_empty() {
            self.grace = Some(now + std::time::Duration::from_secs_f32(GRACE_MS / 1000.0));
        }
        if !self.items.is_empty() {
            self.grace = None;
        } else if self.grace.is_some_and(|g| now >= g) {
            self.grace = None;
            changed = true;
        }

        let mut wake: Option<f32> = None;
        let mut soonest = |ms: f32| wake = Some(wake.map_or(ms, |w: f32| w.min(ms)));
        if !paused {
            for i in &self.items {
                if let Some(l) = i.left {
                    soonest(l);
                }
            }
        }
        if let Some(g) = self.grace {
            soonest((g - now).as_secs_f32() * 1000.0);
        }
        (changed, wake.map(|ms| ms.ceil().max(1.0) as u32))
    }

    /// Put the stack on top of `el` (as an overlay in the bottom-right corner).
    pub(crate) fn attach<M: 'static>(&self, el: Element<M>) -> Element<M> {
        if self.items.is_empty() && self.grace.is_none() {
            return el;
        }
        let theme = THEME.with(|c| c.get());
        let stack = div()
            .flex_col()
            .gap(2.5)
            .w(px(WIDTH))
            .children(self.items.iter().map(|i| card::<M>(i, &theme)));
        el.overlay(Overlay::new(stack, Placement::Aligned(1.0, 1.0, 16.0)))
    }
}

/// The tooltip bubble of `Element::tooltip`, in the toast theme's colors.
pub(crate) fn tooltip_bubble<M: 'static>(label: &str) -> Element<M> {
    let th = THEME.with(|c| c.get());
    let mut el = div();
    if let Some(g) = th.glass {
        el = el.glass_with(g);
    }
    el.px(2.5)
        .py(1.5)
        .max_w(60.0)
        .bg(if th.glass.is_some() {
            Color::TRANSPARENT
        } else {
            th.bg
        })
        .border(1.0)
        .border_color(th.border)
        .rounded((th.radius * 0.6).min(8.0))
        .shadow(0.0, 4.0, 14.0, th.shadow.with_alpha(0.3))
        .enter(Animation::pop_in(0.96, 110.0))
        .child(text(label.to_string()).text_size(12.0).text_color(th.fg))
}

fn card<M: 'static>(item: &Item, th: &ToastTheme) -> Element<M> {
    let id = item.id;
    let t = &item.toast;
    let tone = accent(th, t.kind);
    let mut body = div().flex_col().flex_1().gap(0.5).child(
        text(t.text.clone())
            .text_size(14.0)
            .font_semibold()
            .text_color(th.fg),
    );
    if let Some(d) = &t.detail {
        body = body.child(
            text(d.clone())
                .text_size(12.0)
                .text_color(th.fg.with_alpha(0.62)),
        );
    }
    let mut row = div();
    if let Some(g) = th.glass {
        row = row.glass_with(g);
    }
    let mut row = row
        .name(item_name(id))
        .id(id)
        .flex_row()
        .items_center()
        .gap(3.0)
        .px(4.0)
        .py(3.0)
        .w(full())
        .bg(if th.glass.is_some() {
            Color::TRANSPARENT
        } else {
            th.bg
        })
        .border(1.0)
        .border_color(th.border)
        .rounded(th.radius)
        .shadow(0.0, 8.0, 24.0, th.shadow.with_alpha(0.35))
        .cursor(CursorIcon::Pointer)
        .layout_transition(200.0)
        .enter(
            Animation::new(320.0)
                .easing(Easing::spring(0.18))
                .from(|k| k.translate(0.0, 22.0).opacity(0.0).scale(0.97))
                .to(|k| k.translate(0.0, 0.0).opacity(1.0).scale(1.0)),
        )
        .exit(Animation::slide_out(28.0, 0.0, 170.0))
        .exit_space(ExitSpace::Collapse)
        .on_click_with(move || {
            dismiss_id(id);
            None
        })
        .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(tone))
        .child(body);
    if let Some((label, f)) = &t.action {
        if let Some(f) = f.downcast_ref::<Rc<dyn Fn() -> M>>() {
            let f = f.clone();
            row = row.child(
                div()
                    .px(2.5)
                    .py(1.0)
                    .rounded(6.0)
                    .transition(120.0)
                    .hover(move |s| s.bg(tone.with_alpha(0.16)))
                    .child(
                        text(label.clone())
                            .text_size(13.0)
                            .font_semibold()
                            .text_color(tone),
                    )
                    .on_click_with(move || {
                        dismiss_id(id);
                        Some(f())
                    }),
            );
        }
    }
    row
}
