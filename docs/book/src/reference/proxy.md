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

A proxy for the app's message type `M`. Make it before `run` or inside the app, hand clones to your threads. It is only a handle: mailboxes are keyed by message type, so every `proxy::<M>()`, made on any thread (or cloned or copied), delivers to the same app.

### `set_waker`

```rust
fn set_waker<M: 'static>(wake: impl Fn() + Send + Sync + 'static)
```

Backend side: register the waker for messages of type `M` (the app's own `Msg`). Wakes once right away if messages are already waiting.

### `take`

```rust
fn take<M: 'static>() -> Vec<M>
```

Backend side: everything sent to `M` so far, oldest first.
