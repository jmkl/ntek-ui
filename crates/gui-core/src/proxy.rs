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

use std::any::Any;
use std::collections::VecDeque;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex};

type Waker = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Mailbox {
    queue: VecDeque<Box<dyn Any + Send>>,
    wake: Option<Waker>,
}

static MAILBOX: Mutex<Mailbox> = Mutex::new(Mailbox {
    queue: VecDeque::new(),
    wake: None,
});

fn lock() -> std::sync::MutexGuard<'static, Mailbox> {
    MAILBOX.lock().unwrap_or_else(|e| e.into_inner())
}

/// A handle that sends messages of type `M` to the app's `update`, from any thread. Cheap to
/// clone. `M` must be the app's `Msg` type (a message of another type is dropped when it is
/// delivered).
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
/// clones to your threads. It is only a handle: there is **one** queue per process, so every
/// `proxy::<M>()`, made on any thread (or cloned or copied), delivers to the same app. Make one
/// wherever you need it. `M` must be the app's own message type, or the message is not delivered.
pub fn proxy<M: Send + 'static>() -> Proxy<M> {
    Proxy { _m: PhantomData }
}

impl<M: Send + 'static> Proxy<M> {
    /// Queue `msg` for `update` and wake the UI thread. Never blocks on the UI.
    pub fn send(&self, msg: M) {
        let wake = {
            let mut m = lock();
            m.queue.push_back(Box::new(msg));
            m.wake.clone()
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

/// Backend side: how to wake the UI thread. Wakes once right away if messages are waiting.
pub fn set_waker(wake: impl Fn() + Send + Sync + 'static) {
    let wake: Waker = Arc::new(wake);
    let pending = {
        let mut m = lock();
        m.wake = Some(wake.clone());
        !m.queue.is_empty()
    };
    if pending {
        wake();
    }
}

/// Backend side: everything sent so far, oldest first.
pub fn take() -> Vec<Box<dyn Any + Send>> {
    lock().queue.drain(..).collect()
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
        set_waker(move || {
            w.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        let p = proxy::<Msg>();
        let t = std::thread::spawn(move || {
            for i in 0..3 {
                p.send(Msg::N(i));
            }
        });
        t.join().unwrap();
        let got: Vec<Msg> = take()
            .into_iter()
            .filter_map(|b| b.downcast::<Msg>().ok().map(|m| *m))
            .collect();
        assert_eq!(got, vec![Msg::N(0), Msg::N(1), Msg::N(2)]);
        assert!(woken.load(std::sync::atomic::Ordering::SeqCst) >= 3);
        assert!(take().is_empty());
    }
}
