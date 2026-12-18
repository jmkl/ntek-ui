# Web view

An embedded WebView2 page (needs the `webview` feature of `gui`):

```rust
webview("https://example.com")
    .web_name("docs")                      // lets you drive it: gui::web("docs")
    .web_init_script("window.APP = 1")     // runs in every page, before the page's own scripts
    .web_allow_origin("https://example.com")   // only this origin gets window.ipc
    .web_dev_tools(true)
    .w_full().flex_1()
```

It is a native child window: it draws above everything we render (a dropdown that overlaps it is
hidden behind it, a modal dialog hides it while open), takes its own mouse and keyboard input
and has square corners.

## Settings (fixed when the view is created)

| method | |
|---|---|
| `.web_name(name)` | the name `gui::web(name)` and `App::web_event` use; unique among the views on screen |
| `.web_init_script(js)` | repeatable; see below |
| `.web_allow_origin(origin)` | origins whose pages get `window.ipc` (default: the top-level page only, never iframes) |
| `.web_allow_navigation(origin)` | cancel navigation to other origins (reported as `WebEvent::Blocked`) |
| `.web_no_context_menu()` | hide the right-click menu |
| `.web_interactive(bool)` | switch the page's input on or off **at run time**: `.web_interactive(self.page_active)` follows each rebuild (the other web options are fixed at creation). `.web_no_input()` is `.web_interactive(false)`; same rules as below |
| `.web_no_input()` | the page takes **no input**: clicks, wheel and keys do nothing and it can never take the keyboard focus from your app. For pages that are only shown. Clicks are *not* passed to the elements behind it. Done twice (the page-side blocker is in place from the very first document when the view starts with no input, and is switched by script afterwards): the page's native windows are disabled (re-applied while it lays out), and the page itself gets capture-phase listeners that cancel mouse, wheel and key events and `pointer-events: none`, so it still works if WebView2 ignores the first. The first start prints `gui: web_interactive(false): no native window found ...` if it found none. Untested on Windows |
| `.web_user_data_dir(path)` | keep this view's browser data (cache, cookies, logins) in `path` instead of WebView2's default folder for the app. Views with the same folder share cookies and storage; a separate folder isolates a view. Fixed when the view is created |
| `.web_dev_tools(bool)` | default: on in debug builds only |
| `.web_options(WebOptions)` | everything at once, including `user_agent`, `allow_permissions`, `allow_downloads`, `allow_new_windows` |

The defaults are locked down: pages can't ask for permissions, start downloads or open windows.

## Init scripts: when they run

Scripts are registered once, when the view is created, and the browser runs them **again for
every new document**: first load, reload (`web(..).reload()`, F5), full navigations and
redirects. They do **not** run again for in-page navigation that loads no new document (a
single-page app switching views), because the page, and your script's state, is still alive.

Every load starts from a clean JavaScript state. Whatever your script was in the middle of
(a pending request, a timer) is gone, so have it announce itself when it starts (the gpt example
posts `ready`) and treat each such message as "the page was (re)loaded".

Each script:

* runs inside a function of its own and a `try`, so a top-level `return` and top-level `const`s
  are fine and an exception doesn't affect other scripts,
* is plain injected source, not `eval`ed: a page's Content-Security-Policy (no `unsafe-eval`)
  can't block it,
* is registered together with the `window.ipc` bridge, so `window.ipc` is there whatever order
  the browser runs scripts in,
* is lost on its own if it doesn't parse (a syntax error is not reported in the page console;
  check the script with `node --check` first).

## Talking to the page

```rust
web("docs").post_message("text");                       // page: ipc.onmessage = (t) => ..
web("docs").emit("tick", "42");                         // page: ipc.listen("tick", (n) => ..)
let id = web("docs").execute_script("document.title");  // result: WebEvent::ScriptResult
web("docs").add_script("document.body.classList.add('app')");  // now and on every later page load
// page -> Rust: ipc.postMessage(..), ipc.emit(name, payload), await ipc.invoke(cmd, args)
```

Events arrive in `App::web_event(&self, name, WebEvent) -> Option<Msg>`. Commands sent before
the view exists are dropped: wait for `WebEvent::Ready`. A full example is in
[Drive a web page from Rust](../recipes-web.md).

Messages from pages are untrusted input: validate them like any user input.
