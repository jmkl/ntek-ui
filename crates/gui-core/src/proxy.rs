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
type Queue = VecDeque<Box<dyn Any + Send>>;

/// Everything waiting for one message type.
#[derive(Default)]
struct Mailbox {
    /// sent with [`proxy`]: for whichever window of this type takes it first
    shared: Queue,
    /// sent with [`proxy_to`]: for that window only
    named: HashMap<&'static str, Queue>,
    /// one waker per window of this type (`None`: a window without a name)
    wake: HashMap<Option<String>, Waker>,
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

/// A handle that sends messages of type `M` to an app's `update`, from any thread. Cheap to
/// clone and `Copy`. `M` must be the app's `Msg` type: delivery is by type, so a proxy for `M`
/// only ever reaches apps whose `Msg` is `M`.
pub struct Proxy<M> {
    /// `Some(name)`: only the window opened with that `WindowOptions::name`
    to: Option<&'static str>,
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
/// every `proxy::<M>()`, made on any thread (or cloned or copied), delivers to the app of that
/// type. With **several windows that share one `Msg` type**, the first of them to run takes
/// the message; use [`proxy_to`] to pick the window.
pub fn proxy<M: Send + 'static>() -> Proxy<M> {
    Proxy {
        to: None,
        _m: PhantomData,
    }
}

/// A proxy that reaches only the window called `window` (its `WindowOptions::name`, or its title
/// when it has none), even when other windows use the same `Msg` type. Messages for a window that
/// is not open yet wait for it. To reach a window with a different `Msg` type, use
/// `proxy::<ThatType>()`.
pub fn proxy_to<M: Send + 'static>(window: &'static str) -> Proxy<M> {
    Proxy {
        to: Some(window),
        _m: PhantomData,
    }
}

impl<M: Send + 'static> Proxy<M> {
    /// Queue `msg` for `update` and wake the UI thread. Never blocks on the UI.
    pub fn send(&self, msg: M) {
        let wakers: Vec<Waker> = {
            let mut map = lock();
            let box_ = mailbox(&mut map, TypeId::of::<M>());
            match self.to {
                None => {
                    box_.shared.push_back(Box::new(msg));
                    box_.wake.values().cloned().collect()
                }
                Some(name) => {
                    box_.named.entry(name).or_default().push_back(Box::new(msg));
                    box_.wake
                        .get(&Some(name.to_string()))
                        .cloned()
                        .into_iter()
                        .collect()
                }
            }
        };
        for w in wakers {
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

/// Backend side: register the waker of the window of this thread (see `fx::set_window_name`)
/// for messages of type `M`. Wakes once right away if messages are already waiting for it.
pub fn set_waker<M: 'static>(wake: impl Fn() + Send + Sync + 'static) {
    let wake: Waker = Arc::new(wake);
    let me = crate::fx::current();
    let pending = {
        let mut map = lock();
        let box_ = mailbox(&mut map, TypeId::of::<M>());
        let named = me
            .as_deref()
            .is_some_and(|n| box_.named.get(n).is_some_and(|q| !q.is_empty()));
        box_.wake.insert(me, wake.clone());
        !box_.shared.is_empty() || named
    };
    if pending {
        wake();
    }
}

/// Backend side: everything waiting for the window of this thread, oldest first: what was sent
/// to it by name, then what was sent to the type.
pub fn take<M: 'static>() -> Vec<M> {
    let me = crate::fx::current();
    let mut map = lock();
    let Some(box_) = map.get_mut(&TypeId::of::<M>()) else {
        return Vec::new();
    };
    let mut out: Vec<Box<dyn Any + Send>> = Vec::new();
    if let Some(q) = me.as_deref().and_then(|n| box_.named.get_mut(n)) {
        out.extend(q.drain(..));
    }
    out.extend(box_.shared.drain(..));
    out.into_iter()
        .filter_map(|b| b.downcast::<M>().ok().map(|m| *m))
        .collect()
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

    #[test]
    fn a_named_proxy_reaches_only_its_window_even_with_a_shared_type() {
        #[derive(Debug, PartialEq)]
        enum C {
            Z(u32),
        }
        let hits = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        // two windows (two threads) with the same Msg type
        let mut handles = Vec::new();
        for name in ["win-a", "win-b"] {
            let hits = hits.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
            handles.push((
                std::thread::spawn(move || {
                    crate::fx::set_window_name(name);
                    let h2 = hits.clone();
                    set_waker::<C>(move || h2.lock().unwrap().push(name));
                    tx.send(()).unwrap();
                    done_rx.recv().unwrap();
                    take::<C>()
                }),
                rx,
                done_tx,
            ));
        }
        for (_, rx, _) in &handles {
            rx.recv().unwrap();
        }
        proxy_to::<C>("win-b").send(C::Z(7));
        assert_eq!(*hits.lock().unwrap(), vec!["win-b"]);
        let mut got = Vec::new();
        for (h, _, done) in handles {
            done.send(()).unwrap();
            got.push(h.join().unwrap());
        }
        assert_eq!(got, vec![vec![], vec![C::Z(7)]]);
    }
}
