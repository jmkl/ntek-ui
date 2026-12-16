//! Sending messages to the app from other threads.
//!
//! The app and its `update` live on the UI thread. A worker thread never touches the state:
//! it gets a [`Proxy`] and sends a message; the UI thread wakes up, takes the messages out of
//! the mailbox and runs each one through `update`, then redraws.
//!
//! ```
//! use gui_core::proxy;
//!
//! enum Msg { Loaded(String) }
//! let p = proxy::<Msg>();                 // Clone + Send, make it anywhere
//! std::thread::spawn(move || p.send(Msg::Loaded("done".into())));
//! ```
//!
//! Messages sent before the window exists wait in the mailbox and are delivered once it does.
//! There is one mailbox per message type per process, so several apps (windows on separate
//! threads) with distinct `Msg` types each get an independent queue and waker.

use std::any::{Any, TypeId};
use std::collections::{HashMap, VecDeque};
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, OnceLock};

type Waker = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Mailbox {
    queue: VecDeque<Box<dyn Any + Send>>,
    wake: Option<Waker>,
}

static MAILBOXES: OnceLock<Mutex<HashMap<TypeId, Mailbox>>> = OnceLock::new();

fn lock() -> std::sync::MutexGuard<'static, HashMap<TypeId, Mailbox>> {
    MAILBOXES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn mailbox(map: &mut HashMap<TypeId, Mailbox>, ty: TypeId) -> &mut Mailbox {
    map.entry(ty).or_default()
}

/// A handle that sends messages of type `M` to the app's `update`, from any thread. Cheap to
/// clone. `M` must be the app's `Msg` type: delivery is by type, so a proxy for `M` only ever
/// reaches the app whose `Msg` is `M`.
pub struct Proxy<M> {
    _m: PhantomData<fn(M)>,
}

impl<M> Clone for Proxy<M> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<M> Copy for Proxy<M> {}

/// A proxy for the app's message type `M`. Make it before `run` or inside the app, hand
/// clones to your threads. It is only a handle: mailboxes are keyed by message type, so
/// every `proxy::<M>()`, made on any thread (or cloned or copied), delivers to the same app.
pub fn proxy<M: Send + 'static>() -> Proxy<M> {
    Proxy { _m: PhantomData }
}

impl<M: Send + 'static> Proxy<M> {
    /// Queue `msg` for `update` and wake the UI thread. Never blocks on the UI.
    pub fn send(&self, msg: M) {
        let wake = {
            let mut map = lock();
            let box_ = mailbox(&mut map, TypeId::of::<M>());
            box_.queue.push_back(Box::new(msg));
            box_.wake.clone()
        };
        if let Some(w) = wake {
            w();
        }
    }

    /// `send` after `ms` milliseconds (a short-lived helper thread sleeps).
    pub fn send_after(&self, ms: u64, msg: M) {
        let p = *self;
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            p.send(msg);
        });
    }
}

/// Backend side: register the waker for messages of type `M` (the app's own `Msg`).
/// Wakes once right away if messages are already waiting.
pub fn set_waker<M: 'static>(wake: impl Fn() + Send + Sync + 'static) {
    let wake: Waker = Arc::new(wake);
    let pending = {
        let mut map = lock();
        let box_ = mailbox(&mut map, TypeId::of::<M>());
        box_.wake = Some(wake.clone());
        !box_.queue.is_empty()
    };
    if pending {
        wake();
    }
}

/// Backend side: everything sent to `M` so far, oldest first.
pub fn take<M: 'static>() -> Vec<M> {
    let mut map = lock();
    match map.get_mut(&TypeId::of::<M>()) {
        Some(box_) => box_
            .queue
            .drain(..)
            .filter_map(|b| b.downcast::<M>().ok().map(|m| *m))
            .collect(),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    enum Msg {
        N(u32),
    }

    #[test]
    fn messages_cross_threads_in_order_and_wake_the_ui() {
        let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let w = woken.clone();
        set_waker::<Msg>(move || {
            w.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        let p = proxy::<Msg>();
        let t = std::thread::spawn(move || {
            for i in 0..3 {
                p.send(Msg::N(i));
            }
        });
        t.join().unwrap();
        let got = take::<Msg>();
        assert_eq!(got, vec![Msg::N(0), Msg::N(1), Msg::N(2)]);
        assert!(woken.load(std::sync::atomic::Ordering::SeqCst) >= 3);
        assert!(take::<Msg>().is_empty());
    }

    #[test]
    fn mailboxes_are_isolated_per_message_type() {
        #[derive(Debug, PartialEq)]
        enum A {
            X(u32),
        }
        #[derive(Debug, PartialEq)]
        enum B {
            Y(u32),
        }
        set_waker::<A>(|| {});
        set_waker::<B>(|| {});
        proxy::<A>().send(A::X(1));
        proxy::<B>().send(B::Y(2));
        proxy::<A>().send(A::X(3));
        assert_eq!(take::<A>(), vec![A::X(1), A::X(3)]);
        assert_eq!(take::<B>(), vec![B::Y(2)]);
        assert!(take::<A>().is_empty());
    }
}
