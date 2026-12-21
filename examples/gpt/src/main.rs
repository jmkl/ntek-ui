//! ChatGPT image bridge demo: a ChatGPT page on the left, a prompt box on the right; the
//! generated image comes back as PNG and shows under the prompt.
//! Run with `cargo run -p gpt` (needs the WebView2 runtime; sign in to ChatGPT in the page).

mod bridge;

use bridge::GptEvent;
use gui::core::Image;
use gui::prelude::*;
use gui::widgets::webview;

#[derive(Clone)]
enum Msg {
    Prompt(gui::widgets::TextField),
    Send,
    Abort,
    /// ask the page what the bridge sees (debugging)
    Probe,
    Web(WebEvent),
}

struct Demo {
    prompt: gui::widgets::TextField,
    /// the script runs in a ChatGPT page and can take requests
    ready: bool,
    /// request in flight
    busy: Option<String>,
    next_id: u32,
    status: String,
    result: Option<Image>,
}

impl App for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Prompt(f) => self.prompt = f,
            Msg::Send => {
                let text = self.prompt.text().trim().to_string();
                if !self.ready || self.busy.is_some() || text.is_empty() {
                    return;
                }
                self.next_id += 1;
                let id = format!("req-{}", self.next_id);
                bridge::send_prompt(&id, &text, None);
                self.status = "sending...".into();
                self.busy = Some(id);
            }
            Msg::Abort => {
                bridge::abort(None);
                self.busy = None;
                self.status = "aborted".into();
            }
            Msg::Web(WebEvent::Crashed(kind)) => {
                self.ready = false;
                self.status = format!("page crashed ({kind}); reloading");
                web(bridge::VIEW).reload();
            }
            Msg::Web(WebEvent::Message(text)) => match bridge::parse(&text) {
                Some(GptEvent::Ready { .. }) => {
                    self.ready = true;
                    self.status = "ready".into();
                }
                Some(GptEvent::PromptSent { .. }) => {
                    self.status = "waiting for the image...".into()
                }
                Some(GptEvent::Image {
                    id,
                    png,
                    width,
                    height,
                }) => {
                    if self.busy.as_deref() == Some(&id) {
                        self.busy = None;
                    }
                    let path = std::env::temp_dir().join(format!("{id}.png"));
                    let saved = std::fs::write(&path, &png).is_ok();
                    match Image::from_png(&png) {
                        Ok(img) => {
                            self.result = Some(img);
                            self.status = format!(
                                "{width} x {height}{}",
                                if saved {
                                    format!(", saved to {}", path.display())
                                } else {
                                    String::new()
                                }
                            );
                        }
                        Err(e) => self.status = format!("got an image, can't show it: {e}"),
                    }
                }
                Some(GptEvent::Error { id, message }) => {
                    if self.busy.as_deref() == Some(&id) {
                        self.busy = None;
                    }
                    self.status = format!("error: {message}");
                    toast(Toast::new(message).error());
                }
                None => {}
            },
            Msg::Probe => {
                web(bridge::VIEW).execute_script(
                    "JSON.stringify({ipc: !!window.ipc, script: !!window.__gpasteLoaded, \
                     top: window === window.top, origin: location.origin})",
                );
            }
            Msg::Web(WebEvent::Ready) => {
                self.status = "browser up, waiting for the page script".into()
            }
            Msg::Web(WebEvent::Blocked { what, uri }) => {
                self.status = format!("blocked {what}: {uri}")
            }
            Msg::Web(WebEvent::ScriptResult { result, .. }) => {
                self.status = format!("probe: {}", result.unwrap_or_else(|e| format!("error {e}")))
            }
            Msg::Web(_) => {}
        }
    }

    fn web_event(&self, name: &str, e: WebEvent) -> Option<Msg> {
        (name == bridge::VIEW).then(|| Msg::Web(e))
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let busy = self.busy.is_some();
        div()
            .size(full())
            .flex_col()
            .child(titlebar("ChatGPT image bridge", cx.maximized))
            .child(
                div()
                    .flex_1()
                    .min_h(0.0)
                    .flex_row()
                    .child(
                        webview("https://chatgpt.com/")
                            .web_name(bridge::VIEW)
                            .web_options(bridge::options())
                            .flex_1()
                            .h(full()),
                    )
                    .child(
                        div()
                            .w(90.0)
                            .flex_col()
                            .gap(3.0)
                            .p(4.0)
                            .child(heading("Prompt"))
                            .child(text_area(&self.prompt, Msg::Prompt).rows(4).w(full()))
                            .child(
                                div()
                                    .flex_row()
                                    .gap(2.0)
                                    .child(button("Send", Msg::Send).disabled(!self.ready || busy))
                                    .child(button("Probe", Msg::Probe).ghost())
                                    .child(
                                        button("Abort", Msg::Abort)
                                            .tone(Tone::Neutral)
                                            .soft()
                                            .disabled(!busy),
                                    ),
                            )
                            .child(muted(self.status.clone()))
                            .children(self.result.clone().map(|img| image(img).w(full()))),
                    ),
            )
    }
}

fn main() {
    run_with(
        "ChatGPT image bridge",
        (1400, 860),
        WindowOptions {
            frameless: true,
            ..WindowOptions::default()
        },
        Demo {
            prompt: gui::widgets::TextField::new(""),
            ready: false,
            busy: None,
            next_id: 0,
            status: "loading ChatGPT...".into(),
            result: None,
        },
    )
    .expect("window");
}
