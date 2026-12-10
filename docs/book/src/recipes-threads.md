# Background work: update state from other threads

The app, its `update` and its `view` live on the UI thread. A worker thread never touches the
state. It gets a **proxy** and *sends a message*; the UI thread wakes up, runs the message
through `update` like a click, and redraws.

```rust
use gui::prelude::*;

enum Msg { Start, Progress(u32), Done(String) }

struct App { pct: u32, result: Option<String> }

impl gui::ui::App for App {
    type Msg = Msg;                       // must be Send to cross threads

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Start => {
                let tx = gui::proxy::<Msg>();       // Copy + Send: move it into the thread
                std::thread::spawn(move || {
                    for i in 1..=100 {
                        expensive_step(i);
                        tx.send(Msg::Progress(i));  // from any thread, never blocks the UI
                    }
                    tx.send(Msg::Done("ready".into()));
                });
            }
            Msg::Progress(p) => self.pct = p,
            Msg::Done(s) => self.result = Some(s),
        }
    }
    // view: progress(self.pct as f32 / 100.0), button("Start", Msg::Start) ...
}
```

Several threads can hold the same proxy at once; messages arrive in the order they were sent.

## Rules

* **`Msg` must be `Send`.** Plain data is fine; closures capturing `Rc`, or types that are not
  `Send`, are not. Send the *result* and let `update` store it.
* **Send small messages.** Each one is one `update` and one redraw. A progress loop that sends
  every iteration should send every 50 ms instead (`if last.elapsed() > ...`).
* **Never share the app state with a thread** (`Arc<Mutex<App>>`): nothing would tell the UI
  to redraw, and `view` would see half-written data. Messages are the only way in.
* `tx.send_after(ms, msg)` delivers a message later (a debounce, a delayed toast) without
  your own thread.
* A message sent before the window exists is kept and delivered once it does.
* The proxy is per process: one window, one `Msg` type. A message of another type than the
  app's `Msg` is dropped and logged (`GUI_TRACE=1`).

## How it works

`proxy::<M>()` is a zero-size handle onto a process-wide mailbox. `send` pushes the boxed
message into it and posts a private window message (`WM_APP`-range) to the UI thread, which
drains the mailbox in its message loop. Posting is thread-safe on Windows, so no locks are
held while `update` runs.
