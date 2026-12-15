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

A proxy for the app's message type `M`. Make it before `run` or inside the app, hand clones to your threads. It is only a handle: there is **one** queue per process, so every `proxy::<M>()`, made on any thread (or cloned or copied), delivers to the same app. Make one wherever you need it. `M` must be the app's own message type, or the message is not delivered.

### `set_waker`

```rust
fn set_waker(wake: impl Fn() + Send + Sync + 'static)
```

Backend side: how to wake the UI thread. Wakes once right away if messages are waiting.

### `take`

```rust
fn take() -> Vec<Box<dyn Any + Send>>
```

Backend side: everything sent so far, oldest first.
