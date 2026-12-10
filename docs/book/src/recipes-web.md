# Drive a web page from Rust

`examples/gpt` types a prompt into ChatGPT, waits for the generated image and receives it as PNG
bytes. It shows the whole pattern; the pieces are reusable for any page.

## 1. The script (`gpt-bridge.js`)

Plain JavaScript. It may `return` at the top level and use `const`. It talks to the app through
`window.ipc`:

```js
// page -> Rust: one text message, fields joined with U+001F, first field says what it is
window.ipc.postMessage(["gpt", "image_copied", id, "image/png", w, h, base64].join("\u001f"));

// Rust -> page: events with JSON payloads
window.ipc.listen("prompt", (m) => processPrompt(m.image || null, m.text, m.id));
window.ipc.listen("abort", (id) => abortPrompt(id || undefined));

window.ipc.postMessage(["gpt", "ready", location.href].join("\u001f"));   // on every load
```

Using a delimited text frame instead of JSON keeps the Rust side free of a JSON parser.

## 2. The options

```rust
pub fn options() -> WebOptions {
    WebOptions {
        scripts: vec![include_str!("gpt-bridge.js").to_string()],
        allowed_origins: vec!["https://chatgpt.com".into(), "https://chat.openai.com".into()],
        dev_tools: Some(true),
        ..WebOptions::default()
    }
}
```

`allowed_origins` means only chatgpt.com pages get the bridge and may message the app.

## 3. The view and the loop

```rust
webview("https://chatgpt.com/").web_name("gpt").web_options(bridge::options())
```

```rust
fn web_event(&self, name: &str, e: WebEvent) -> Option<Msg> {
    (name == "gpt").then(|| Msg::Web(e))
}
// update: Msg::Web(WebEvent::Message(text)) => match bridge::parse(&text) {
//     Some(GptEvent::Ready { .. })   => self.ready = true,   // also after every reload
//     Some(GptEvent::Image { png, .. }) => { /* PNG bytes: Image::from_png(&png) */ }
//     Some(GptEvent::Error { message, .. }) => toast(Toast::new(message).error()),
//     _ => {}
// }
```

Send with `bridge::send_prompt("req-1", "a cat in a hat", None)` (or `Some(&png_bytes)` to attach
an image first) and cancel with `bridge::abort(None)`.

## Things to remember

* **Reloads:** the script runs again and posts `ready` again; a request in flight is lost.
  Clear your "busy" state on `Ready`. See [Web view](widgets/webview.md).
* **One request at a time:** a second one gets an `Error` back.
* **Debugging:** `execute_script("JSON.stringify({ipc: !!window.ipc, script: !!window.__gpasteLoaded})")`
  tells you whether the bridge and your script are there (the demo has a Probe button).
* The page's markup changes without notice. The selectors at the top of the script are the
  part that will need updating.
