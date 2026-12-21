# Proxy (messages from other threads)

Send messages into `update` from any thread. Generated from the source by `tools/gen_book_reference.py`.

## General

### `send`

```rust
fn send(&self, msg: M)
```

Queue `msg` for `update` and wake the UI thread. Never blocks on the UI.

### `send_after`

```rust
fn send_after(&self, ms: u64, msg: M)
```

`send` after `ms` milliseconds (a short-lived helper thread sleeps).

### `proxy`

```rust
fn proxy<M: Send + 'static>() -> Proxy<M>
```

A proxy for the app's message type `M`. Make it before `run` or inside the app, hand clones to your threads. It is only a handle: mailboxes are keyed by message type, so every `proxy::<M>()`, made on any thread (or cloned or copied), delivers to the app of that type. With **several windows that share one `Msg` type**, the first of them to run takes the message; use [`proxy_to`] to pick the window.

### `proxy_to`

```rust
fn proxy_to<M: Send + 'static>(window: &'static str) -> Proxy<M>
```

A proxy that reaches only the window called `window` (its `WindowOptions::name`, or its title when it has none), even when other windows use the same `Msg` type. Messages for a window that is not open yet wait for it. To reach a window with a different `Msg` type, use `proxy::<ThatType>()`.

### `set_waker`

```rust
fn set_waker<M: 'static>(wake: impl Fn() + Send + Sync + 'static)
```

Backend side: register the waker of the window of this thread (see `fx::set_window_name`) for messages of type `M`. Wakes once right away if messages are already waiting for it.

### `take`

```rust
fn take<M: 'static>() -> Vec<M>
```

Backend side: everything waiting for the window of this thread, oldest first: what was sent to it by name, then what was sent to the type.
