//! Headless event-flow tests: scripted input in, messages out. No window, GPU or text
//! backend; sizes are explicit so layout is deterministic.

use super::*;
use crate::{div, text};
use gui_core::WindowRole;
use gui_style::Styled;

struct Fixed;
impl TextMeasure for Fixed {
    fn measure(&mut self, _: &str, _: f32) -> (f32, f32) {
        (10.0, 10.0)
    }
}

/// App whose update just records messages, and whose view is a plain function of the log.
struct Probe {
    log: Vec<String>,
    build: fn(&Probe) -> Element<String>,
}

impl App for Probe {
    type Msg = String;
    fn update(&mut self, msg: String) {
        self.log.push(msg);
    }
    fn view(&self, _: &ViewCx) -> Element<String> {
        (self.build)(self)
    }
    fn web_event(&self, name: &str, event: gui_core::WebEvent) -> Option<String> {
        match event {
            gui_core::WebEvent::Message(t) => Some(format!("{name}:{t}")),
            _ => None, // everything else is ignored
        }
    }
}

struct H {
    ui: Ui<Probe>,
    t0: Instant,
    ms: u64,
}

const NO_MODS: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

impl H {
    fn new(build: fn(&Probe) -> Element<String>) -> H {
        let mut h = H {
            ui: Ui::new(Probe {
                log: Vec::new(),
                build,
            }),
            t0: Instant::now(),
            ms: 0,
        };
        h.frame();
        h
    }

    fn now(&self) -> Instant {
        self.t0 + Duration::from_millis(self.ms)
    }

    /// Paint one frame (build + layout when needed).
    fn frame(&mut self) {
        let now = self.now();
        self.ui.paint(200.0, 200.0, &mut Fixed, now);
    }

    /// Advance the clock and paint until scroll easing settles.
    fn settle(&mut self) {
        for _ in 0..60 {
            self.ms += 16;
            self.frame();
        }
    }

    fn send(&mut self, e: Event) {
        let now = self.now();
        self.ui.event_at(e, now);
        self.frame();
    }

    fn mv(&mut self, x: f32, y: f32) {
        self.send(Event::MouseMove(Point { x, y }));
    }
    fn down(&mut self, x: f32, y: f32) {
        self.send(Event::MouseDown {
            pos: Point { x, y },
            button: MouseButton::Left,
            mods: NO_MODS,
        });
    }
    fn up(&mut self, x: f32, y: f32) {
        self.send(Event::MouseUp {
            pos: Point { x, y },
            button: MouseButton::Left,
            mods: NO_MODS,
        });
    }
    fn click(&mut self, x: f32, y: f32) {
        self.down(x, y);
        self.up(x, y);
    }
    fn key(&mut self, key: Key) {
        self.send(Event::KeyDown(KeyEvent {
            key,
            mods: NO_MODS,
            repeat: false,
        }));
    }
    fn log(&self) -> Vec<&str> {
        self.ui.app.log.iter().map(|s| s.as_str()).collect()
    }
}

fn root() -> Element<String> {
    div().size_full().flex_col()
}

// ---------------------------------------------------------------- clicks

fn button_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w_px(100.0)
            .h_px(30.0)
            .on_click("click".to_string())
            .child(text("ok")),
    )
}

#[test]
fn click_inside_fires_once() {
    let mut h = H::new(button_view);
    h.click(10.0, 10.0);
    assert_eq!(h.log(), ["click"]);
}

#[test]
fn click_miss_and_release_elsewhere_do_nothing() {
    let mut h = H::new(button_view);
    h.click(150.0, 100.0); // empty area
    h.down(10.0, 10.0);
    h.up(150.0, 100.0); // pressed on the button, released outside
    assert!(h.log().is_empty());
}

#[test]
fn hover_and_active_follow_pointer() {
    let mut h = H::new(button_view);
    h.mv(10.0, 10.0);
    assert_eq!(h.ui.hover.len(), 1);
    h.down(10.0, 10.0);
    // the pressed element and its ancestors (like CSS :active): button + root
    assert_eq!(h.ui.active.len(), 2);
    h.up(10.0, 10.0);
    assert!(h.ui.active.is_empty());
    h.mv(150.0, 150.0);
    assert!(h.ui.hover.is_empty());
}

#[test]
fn keyboard_activation() {
    let mut h = H::new(button_view);
    h.key(Key::Tab);
    assert!(h.ui.focused.is_some());
    h.key(Key::Enter);
    h.key(Key::Space);
    assert_eq!(h.log(), ["click", "click"]);
}

#[test]
fn disabled_gets_nothing() {
    fn v(_: &Probe) -> Element<String> {
        root().child(
            div()
                .w_px(100.0)
                .h_px(30.0)
                .disabled(true)
                .on_click("click".to_string())
                .on_pointer_down(|_| Some("down".to_string())),
        )
    }
    let mut h = H::new(v);
    h.click(10.0, 10.0);
    h.key(Key::Tab);
    h.key(Key::Enter);
    assert!(h.log().is_empty());
}

// ------------------------------------------------------------ pointer capture

fn slider_view(_: &Probe) -> Element<String> {
    // 20 px gap above, so local coordinates differ from window coordinates
    root().child(div().h_px(20.0)).child(
        div()
            .w_px(100.0)
            .h_px(20.0)
            .on_pointer_down(|e| {
                Some(format!(
                    "down {:.0},{:.0} of {:.0}",
                    e.local.x, e.local.y, e.size.0
                ))
            })
            .on_pointer_drag(|e| Some(format!("drag {:.0}", e.local.x)))
            .on_pointer_up(|e| Some(format!("up {:.0}", e.local.x)))
            .on_pointer_cancel(|| Some("cancel".to_string())),
    )
}

#[test]
fn drag_is_captured_outside_the_element_and_window() {
    let mut h = H::new(slider_view);
    h.down(30.0, 25.0);
    h.mv(60.0, 100.0); // far below the slider
    h.mv(-40.0, 25.0); // left of the window
    h.up(500.0, 25.0); // released far to the right
    h.mv(70.0, 25.0); // capture is over: no more drag events
    assert_eq!(
        h.log(),
        ["down 30,5 of 100", "drag 60", "drag -40", "up 500"]
    );
}

#[test]
fn moves_without_press_are_not_drags() {
    let mut h = H::new(slider_view);
    h.mv(30.0, 25.0);
    h.mv(40.0, 25.0);
    assert!(h.log().is_empty());
}

#[test]
fn escape_cancels_the_capture() {
    let mut h = H::new(slider_view);
    h.down(30.0, 25.0);
    h.key(Key::Escape);
    h.mv(50.0, 25.0);
    h.up(50.0, 25.0);
    assert_eq!(h.log(), ["down 30,5 of 100", "cancel"]);
}

#[test]
fn window_focus_loss_cancels_the_capture() {
    let mut h = H::new(slider_view);
    h.down(30.0, 25.0);
    h.send(Event::WindowFocus(false));
    h.mv(50.0, 25.0);
    assert_eq!(h.log(), ["down 30,5 of 100", "cancel"]);
}

#[test]
fn capture_survives_rebuilds_while_the_element_exists() {
    let mut h = H::new(slider_view);
    h.down(30.0, 25.0); // update() -> rebuild
    h.mv(40.0, 25.0); // update() -> rebuild
    h.mv(50.0, 25.0);
    assert_eq!(h.log().len(), 3);
}

#[test]
fn capture_is_dropped_when_the_element_disappears() {
    fn v(p: &Probe) -> Element<String> {
        if p.log.is_empty() {
            root().child(
                div()
                    .w_px(100.0)
                    .h_px(20.0)
                    .on_pointer_down(|_| Some("down".to_string()))
                    .on_pointer_drag(|_| Some("drag".to_string()))
                    .on_pointer_up(|_| Some("up".to_string())),
            )
        } else {
            root() // gone after the first message
        }
    }
    let mut h = H::new(v);
    h.down(10.0, 10.0);
    h.mv(20.0, 10.0);
    h.up(20.0, 10.0);
    assert_eq!(h.log(), ["down"]);
    assert!(h.ui.capture.is_none());
}

#[test]
fn local_position_accounts_for_scroll() {
    fn v(_: &Probe) -> Element<String> {
        root().child(
            div()
                .w_px(100.0)
                .h_px(50.0)
                .flex_col()
                .overflow_y_scroll()
                .children((0..5).map(|i| {
                    div()
                        .id(i)
                        .w_px(100.0)
                        .h_px(30.0)
                        .on_pointer_down(move |e| Some(format!("row {i} y {:.0}", e.local.y)))
                })),
        )
    }
    let mut h = H::new(v);
    h.send(Event::Wheel {
        pos: Point { x: 10.0, y: 10.0 },
        dx: 0.0,
        dy: -1.0, // one notch down = 48 px
    });
    h.settle();
    h.down(10.0, 20.0); // content y = 68: row 2 spans 60..90
    assert_eq!(h.log(), ["row 2 y 8"]);
}

// ------------------------------------------------------------- multi-click

fn count_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w_px(100.0)
            .h_px(30.0)
            .on_pointer_down(|e| Some(format!("{}", e.click_count))),
    )
}

#[test]
fn click_count_increments_within_time_and_distance() {
    let mut h = H::new(count_view);
    h.down(10.0, 10.0);
    h.ms += 200;
    h.down(11.0, 10.0);
    h.ms += 200;
    h.down(10.0, 11.0);
    h.ms += 700; // too slow: restarts
    h.down(10.0, 10.0);
    h.ms += 100;
    h.down(40.0, 10.0); // too far: restarts
    assert_eq!(h.log(), ["1", "2", "3", "1", "1"]);
}

// -------------------------------------------------------------------- scroll

#[test]
fn horizontal_container_takes_the_vertical_wheel() {
    fn v(_: &Probe) -> Element<String> {
        root().child(
            div()
                .w_px(100.0)
                .h_px(30.0)
                .flex_row()
                .overflow_x_scroll()
                .children((0..6).map(|i| div().id(i).w_px(60.0).h_px(30.0))),
        )
    }
    let mut h = H::new(v);
    h.send(Event::Wheel {
        pos: Point { x: 10.0, y: 10.0 },
        dx: 0.0,
        dy: -1.0,
    });
    h.settle();
    let key = h.ui.scroll.keys().next().copied().expect("scroll state");
    assert!(h.ui.scroll[&key].pos.0 > 0.0);
}

// ------------------------------------------------------------------ overlays

fn is_open(p: &Probe) -> bool {
    p.log.iter().fold(false, |open, m| match m.as_str() {
        "toggle" => !open,
        "dismiss" => false,
        _ => open,
    })
}

/// 100x30 trigger at the top with a 100x100 "under" area below it; the popup (60x40) hangs
/// under the trigger and overlaps "under".
fn dropdown_view(p: &Probe) -> Element<String> {
    root()
        .child(
            div()
                .w_px(100.0)
                .h_px(30.0)
                .on_click("toggle".to_string())
                .overlay_if(is_open(p), || {
                    Overlay::new(
                        div().w_px(60.0).h_px(40.0).on_click("item".to_string()),
                        Placement::Below,
                    )
                    .on_dismiss("dismiss".to_string())
                }),
        )
        .child(div().w_px(100.0).h_px(100.0).on_click("under".to_string()))
}

#[test]
fn popup_sits_under_its_anchor_and_takes_the_click_first() {
    let mut h = H::new(dropdown_view);
    h.click(10.0, 10.0); // open
    h.click(10.0, 40.0); // popup spans y 34..74, on top of "under"
    assert_eq!(h.log(), ["toggle", "item"]);
}

#[test]
fn press_outside_dismisses_and_still_reaches_what_is_under() {
    let mut h = H::new(dropdown_view);
    h.click(10.0, 10.0);
    h.click(10.0, 100.0); // outside the popup, on "under"
    assert_eq!(h.log(), ["toggle", "dismiss", "under"]);
}

#[test]
fn pressing_the_anchor_toggles_instead_of_dismiss_then_reopen() {
    let mut h = H::new(dropdown_view);
    h.click(10.0, 10.0);
    h.click(10.0, 10.0);
    assert_eq!(h.log(), ["toggle", "toggle"]);
}

#[test]
fn escape_dismisses_the_popup() {
    let mut h = H::new(dropdown_view);
    h.click(10.0, 10.0);
    h.key(Key::Escape);
    assert_eq!(h.log(), ["toggle", "dismiss"]);
    h.key(Key::Escape); // nothing open any more
    assert_eq!(h.log().len(), 2);
}

#[test]
fn popup_gets_hover() {
    let mut h = H::new(dropdown_view);
    h.click(10.0, 10.0);
    h.mv(10.0, 40.0);
    // popup + (its layer root is the popup itself)
    assert_eq!(h.ui.hover.len(), 1);
    h.mv(10.0, 100.0);
    assert_eq!(h.ui.hover.len(), 1); // "under" only
}

#[test]
fn placement_flips_and_stays_inside_the_window() {
    let win = (200.0, 200.0);
    let anchor = Rect {
        x: 150.0,
        y: 170.0,
        w: 40.0,
        h: 20.0,
    };
    // no room below -> above
    let p = place(Placement::Below, anchor, (60.0, 40.0), win);
    assert_eq!((p.x, p.y), (140.0, 126.0));
    // roomy: below, left-aligned
    let a2 = Rect {
        x: 10.0,
        y: 10.0,
        w: 40.0,
        h: 20.0,
    };
    let p = place(Placement::Below, a2, (60.0, 40.0), win);
    assert_eq!((p.x, p.y), (10.0, 34.0));
    // right-aligned
    let p = place(Placement::BelowEnd, a2, (60.0, 40.0), win);
    assert_eq!(p.x, 0.0); // 10 + 40 - 60 = -10, clamped
    let p = place(Placement::Center, a2, (60.0, 40.0), win);
    assert_eq!((p.x, p.y), (70.0, 80.0));
    let p = place(
        Placement::At(Point { x: 500.0, y: -5.0 }),
        a2,
        (60.0, 40.0),
        win,
    );
    assert_eq!((p.x, p.y), (140.0, 0.0));
}

fn is_dialog_open(p: &Probe) -> bool {
    p.log.iter().fold(false, |open, m| match m.as_str() {
        "open" => true,
        "close" => false,
        _ => open,
    })
}

/// Open button + 100x100 "under" area; the dialog (80x60) is centered and modal.
fn modal_view(p: &Probe) -> Element<String> {
    root()
        .overlay_if(is_dialog_open(p), || {
            Overlay::new(
                div()
                    .w_px(80.0)
                    .h_px(60.0)
                    .flex_col()
                    .child(div().w_px(80.0).h_px(20.0).on_click("close".to_string())),
                Placement::Center,
            )
            .modal()
            .on_dismiss("close".to_string())
        })
        .child(div().w_px(100.0).h_px(30.0).on_click("open".to_string()))
        .child(div().w_px(100.0).h_px(100.0).on_click("under".to_string()))
}

#[test]
fn modal_blocks_what_is_under_and_backdrop_press_dismisses() {
    let mut h = H::new(modal_view);
    h.click(10.0, 10.0); // open (centered dialog: x 60..140, y 70..130)
    h.click(10.0, 100.0); // "under", but the modal is in the way
    assert_eq!(h.log(), ["open", "close"]);
}

#[test]
fn modal_body_swallows_clicks_that_hit_nothing() {
    let mut h = H::new(modal_view);
    h.click(10.0, 10.0);
    h.click(100.0, 120.0); // inside the dialog, below its button
    assert_eq!(h.log(), ["open"]);
    h.click(100.0, 80.0); // the dialog's button (y 70..90)
    assert_eq!(h.log(), ["open", "close"]);
}

#[test]
fn modal_wheel_does_not_reach_the_page() {
    let mut h = H::new(modal_view);
    h.click(10.0, 10.0);
    h.send(Event::Wheel {
        pos: Point { x: 10.0, y: 100.0 },
        dx: 0.0,
        dy: -1.0,
    });
    assert!(h.ui.scroll.values().all(|s| s.target == (0.0, 0.0)));
}

#[test]
fn modal_traps_focus_and_gives_it_back() {
    let mut h = H::new(modal_view);
    h.key(Key::Tab); // focus the "open" button
    let before = h.ui.focused;
    assert!(before.is_some());
    h.key(Key::Enter); // opens the dialog
    let inside = h.ui.focused;
    assert!(
        inside.is_some() && inside != before,
        "focus moves into the dialog"
    );
    h.key(Key::Tab);
    h.key(Key::Tab);
    assert_eq!(h.ui.focused, inside, "Tab cannot leave the dialog");
    h.key(Key::Enter); // dialog button: close
    assert_eq!(h.log(), ["open", "close"]);
    assert_eq!(h.ui.focused, before, "focus returns to the opener");
}

#[test]
fn escape_closes_the_modal() {
    let mut h = H::new(modal_view);
    h.click(10.0, 10.0);
    h.key(Key::Escape);
    assert_eq!(h.log(), ["open", "close"]);
}

#[test]
fn overlay_drawn_after_the_page_with_its_backdrop() {
    let mut h = H::new(modal_view);
    h.click(10.0, 10.0);
    let now = h.now();
    let frame = h.ui.paint(200.0, 200.0, &mut Fixed, now);
    // backdrop covers the whole window
    let backdrop = frame.cmds.iter().position(
        |c| matches!(c, DrawCmd::Rect { rect, .. } if rect.w == 200.0 && rect.h == 200.0),
    );
    assert!(backdrop.is_some());
}

// ------------------------------------------------------------------ text wrapping

/// 10 px per character, 20 px lines.
struct Mono;
impl TextMeasure for Mono {
    fn measure(&mut self, t: &str, _: f32) -> (f32, f32) {
        (t.chars().count() as f32 * 10.0, 20.0)
    }
}

/// (text, y) of every drawn text line.
fn texts(ui: &mut Ui<Probe>, w: f32, h: f32, ms: u64, t0: Instant) -> Vec<(String, f32)> {
    let f = ui.paint(w, h, &mut Mono, t0 + Duration::from_millis(ms));
    f.cmds
        .iter()
        .filter_map(|c| match c {
            DrawCmd::Text { text, pos, .. } => Some((text.clone(), pos.y)),
            _ => None,
        })
        .collect()
}

fn lines_of(v: &[(String, f32)]) -> Vec<&str> {
    v.iter().map(|(t, _)| t.as_str()).collect()
}

fn probe(build: fn(&Probe) -> Element<String>) -> Ui<Probe> {
    Ui::new(Probe {
        log: Vec::new(),
        build,
    })
}

#[test]
fn text_wraps_to_its_container_width() {
    fn v(_: &Probe) -> Element<String> {
        root().child(
            div()
                .w_px(100.0)
                .flex_col()
                .child(text("the quick brown fox")),
        )
    }
    let mut ui = probe(v);
    let out = texts(&mut ui, 300.0, 300.0, 0, Instant::now());
    assert_eq!(lines_of(&out), ["the quick", "brown fox"]);
    assert_eq!((out[0].1, out[1].1), (0.0, 20.0)); // stacked by line height
}

#[test]
fn text_reflows_when_the_window_is_resized() {
    fn v(_: &Probe) -> Element<String> {
        root().p(0.0).child(text("aaaa bbbb cccc dddd")) // 190 px on one line
    }
    let t0 = Instant::now();
    let mut ui = probe(v);
    assert_eq!(
        lines_of(&texts(&mut ui, 300.0, 300.0, 0, t0)),
        ["aaaa bbbb cccc dddd"]
    );
    assert_eq!(
        lines_of(&texts(&mut ui, 100.0, 300.0, 16, t0)),
        ["aaaa bbbb", "cccc dddd"]
    );
    assert_eq!(
        lines_of(&texts(&mut ui, 60.0, 300.0, 32, t0)),
        ["aaaa", "bbbb", "cccc", "dddd"]
    );
    // and back
    assert_eq!(
        lines_of(&texts(&mut ui, 300.0, 300.0, 48, t0)),
        ["aaaa bbbb cccc dddd"]
    );
}

#[test]
fn nowrap_text_stays_on_one_line() {
    fn v(_: &Probe) -> Element<String> {
        root().child(
            div()
                .w_px(100.0)
                .flex_col()
                .child(text("the quick brown fox").nowrap()),
        )
    }
    let mut ui = probe(v);
    let out = texts(&mut ui, 300.0, 300.0, 0, Instant::now());
    assert_eq!(lines_of(&out), ["the quick brown fox"]);
}

#[test]
fn wrapped_text_pushes_following_content_down() {
    fn v(_: &Probe) -> Element<String> {
        root()
            .child(
                div()
                    .w_px(100.0)
                    .flex_col()
                    .child(text("the quick brown fox")), // 2 lines = 40 px
            )
            .child(div().w_px(100.0).h_px(10.0).on_click("marker".to_string()))
    }
    let mut ui = probe(v);
    let t = Instant::now();
    ui.paint(300.0, 300.0, &mut Mono, t);
    let m = Modifiers::default();
    let at = Point { x: 5.0, y: 45.0 }; // below the two text lines
    for e in [
        Event::MouseDown {
            pos: at,
            button: MouseButton::Left,
            mods: m,
        },
        Event::MouseUp {
            pos: at,
            button: MouseButton::Left,
            mods: m,
        },
    ] {
        ui.event_at(e, t);
        ui.paint(300.0, 300.0, &mut Mono, t);
    }
    assert_eq!(ui.app.log, ["marker"]);
}

// ------------------------------------------------------------- window frame roles

fn titlebar_view(_: &Probe) -> Element<String> {
    root()
        .child(
            div()
                .w_px(200.0)
                .h_px(30.0)
                .flex_row()
                .window_drag()
                .child(text("title")) // plain text: still the drag region
                .child(div().w_px(50.0).h_px(20.0).on_click("search".to_string()))
                .child(div().grow())
                .child(
                    div()
                        .w_px(30.0)
                        .h_px(30.0)
                        .hover(|s| s.bg(Color::WHITE))
                        .window_role(WindowRole::Close),
                ),
        )
        .child(div().w_px(200.0).h_px(100.0))
}

#[test]
fn frame_roles_follow_the_element_under_the_pointer() {
    let h = H::new(titlebar_view);
    let role = |x, y| h.ui.window_role_at(Point { x, y });
    assert_eq!(role(5.0, 5.0), Some(WindowRole::Drag)); // on the title text
    assert_eq!(role(100.0, 15.0), Some(WindowRole::Drag)); // on the spacer
    assert_eq!(role(185.0, 15.0), Some(WindowRole::Close));
    assert_eq!(role(100.0, 60.0), None); // page content
    // the interactive child sits inside the drag region but is plain client area
    let search = Point { x: 30.0, y: 10.0 };
    assert_eq!(h.ui.window_role_at(search), None);
}

#[test]
fn caption_buttons_get_hover_and_pressed_layers() {
    let mut h = H::new(titlebar_view);
    h.mv(185.0, 15.0);
    assert!(!h.ui.hover.is_empty());
    h.down(185.0, 15.0);
    assert!(!h.ui.active.is_empty());
    h.up(185.0, 15.0);
    assert!(h.ui.active.is_empty());
    assert!(
        h.log().is_empty(),
        "role buttons send no message by themselves"
    );
}

#[test]
fn view_sees_the_maximized_state() {
    use std::cell::Cell;
    struct M(Cell<Option<bool>>);
    impl App for M {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self, cx: &ViewCx) -> Element<()> {
            self.0.set(Some(cx.maximized));
            div().size_full()
        }
    }
    let mut ui = Ui::new(M(Cell::new(None)));
    let t = Instant::now();
    ui.paint(100.0, 100.0, &mut Fixed, t);
    assert_eq!(ui.app.0.get(), Some(false));
    ui.set_maximized(true);
    ui.paint(100.0, 100.0, &mut Fixed, t);
    assert_eq!(ui.app.0.get(), Some(true));
}

// ---------------------------------------------------------------- native views

fn web(url: &str) -> NativeContent {
    NativeContent::Web {
        url: url.into(),
        name: None,
        options: Default::default(),
    }
}

fn rect_of(h: &H, i: usize) -> (f32, f32, f32, f32) {
    let r = h.ui.native_views()[i].rect;
    (r.x, r.y, r.w, r.h)
}

#[test]
fn native_view_follows_its_placeholder() {
    fn v(_: &Probe) -> Element<String> {
        root()
            .child(div().w_px(100.0).h_px(30.0))
            .child(div().w_px(120.0).h_px(80.0).native_view(web("a")))
    }
    let h = H::new(v);
    let views = h.ui.native_views();
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].content, web("a"));
    assert_eq!(rect_of(&h, 0), (0.0, 30.0, 120.0, 80.0));
}

#[test]
fn native_view_is_clipped_and_moves_with_scrolling() {
    fn v(_: &Probe) -> Element<String> {
        root().child(
            div()
                .w_px(100.0)
                .h_px(50.0)
                .flex_col()
                .overflow_y_scroll()
                .child(div().w_px(100.0).h_px(40.0))
                .child(div().w_px(100.0).h_px(60.0).native_view(web("a"))),
        )
    }
    let mut h = H::new(v);
    // top: only 10 of its 60 px are inside the 50 px box
    assert_eq!(rect_of(&h, 0), (0.0, 40.0, 100.0, 10.0));
    h.send(Event::Wheel {
        pos: Point { x: 10.0, y: 10.0 },
        dx: 0.0,
        dy: -1.0,
    });
    h.settle();
    // scrolled to the end (content 100, view 50): the view now fills the box's lower part
    assert_eq!(rect_of(&h, 0), (0.0, 0.0, 100.0, 50.0));
}

#[test]
fn native_view_is_hidden_while_a_modal_is_open() {
    fn v(p: &Probe) -> Element<String> {
        let el = modal_view(p);
        el.child(div().w_px(50.0).h_px(50.0).native_view(web("a")))
    }
    let mut h = H::new(v);
    assert_eq!(rect_of(&h, 0).2, 50.0);
    h.click(10.0, 10.0); // "open"
    assert_eq!(rect_of(&h, 0).2, 0.0);
    h.click(10.0, 190.0); // backdrop: dismiss
    assert_eq!(rect_of(&h, 0).2, 50.0);
}

#[test]
fn views_keep_their_identity_across_rebuilds() {
    fn v(_: &Probe) -> Element<String> {
        root()
            .child(div().w_px(10.0).h_px(10.0).native_view(web("a")))
            .child(div().w_px(10.0).h_px(10.0).native_view(web("b")))
    }
    let mut h = H::new(v);
    let before: Vec<u64> = h.ui.native_views().iter().map(|n| n.key).collect();
    h.ui.invalidate();
    h.frame();
    let after: Vec<u64> = h.ui.native_views().iter().map(|n| n.key).collect();
    assert_eq!(before, after);
    assert_ne!(before[0], before[1]);
}

// ------------------------------------------------------------------ styling & rendering

fn cmds_of(h: &mut H) -> Vec<DrawCmd> {
    let now = h.now();
    h.ui.paint(200.0, 200.0, &mut Fixed, now).cmds
}

fn red() -> Color {
    Color::hex(0xff0000)
}

fn overlap_view(_: &Probe) -> Element<String> {
    // A comes first in the tree but has the higher z-index; both cover (0,0)-(100,100)
    div()
        .w_px(200.0)
        .h_px(200.0)
        .child(
            div()
                .absolute()
                .top(0.0)
                .left(0.0)
                .w_px(100.0)
                .h_px(100.0)
                .bg(red())
                .z_index(1)
                .on_click("A".to_string()),
        )
        .child(
            div()
                .absolute()
                .top(0.0)
                .left(0.0)
                .w_px(100.0)
                .h_px(100.0)
                .bg(Color::hex(0x00ff00))
                .on_click("B".to_string()),
        )
}

#[test]
fn z_index_orders_painting_and_hit_testing() {
    let mut h = H::new(overlap_view);
    h.click(50.0, 50.0);
    assert_eq!(h.log(), ["A"], "the higher z-index is hit first");
    let colors: Vec<Color> = cmds_of(&mut h)
        .iter()
        .filter_map(|c| match c {
            DrawCmd::Rect { color, .. } => Some(*color),
            _ => None,
        })
        .collect();
    assert_eq!(
        colors,
        [Color::hex(0x00ff00), red()],
        "A is painted last (on top)"
    );
}

fn opacity_view(_: &Probe) -> Element<String> {
    div().w_px(200.0).h_px(200.0).opacity(0.5).bg(red()).child(
        div()
            .w_px(50.0)
            .h_px(50.0)
            .bg(Color::hex(0x0000ff))
            .opacity(0.5),
    )
}

#[test]
fn opacity_multiplies_down_the_tree() {
    let mut h = H::new(opacity_view);
    let alphas: Vec<f32> = cmds_of(&mut h)
        .iter()
        .filter_map(|c| match c {
            DrawCmd::Rect { color, .. } => Some(color.a),
            _ => None,
        })
        .collect();
    assert_eq!(alphas, [0.5, 0.25]);
}

fn hidden_view(_: &Probe) -> Element<String> {
    div()
        .w_px(200.0)
        .h_px(200.0)
        .child(
            div()
                .w_px(50.0)
                .h_px(50.0)
                .bg(red())
                .opacity(0.0)
                .child(text("gone")),
        )
        .child(
            div()
                .w_px(50.0)
                .h_px(50.0)
                .bg(red())
                .on_click("hit".to_string()),
        )
}

#[test]
fn fully_transparent_subtrees_are_not_painted() {
    let mut h = H::new(hidden_view);
    let cmds = cmds_of(&mut h);
    assert_eq!(
        cmds.iter()
            .filter(|c| matches!(c, DrawCmd::Rect { .. }))
            .count(),
        1
    );
    assert!(!cmds.iter().any(|c| matches!(c, DrawCmd::Text { .. })));
}

fn fancy_view(_: &Probe) -> Element<String> {
    div()
        .w_px(100.0)
        .h_px(60.0)
        .rounded(2.0)
        .shadow(0.0, 4.0, 12.0, Color::BLACK.with_alpha(0.5))
        .shadow_spread(2.0)
        .gradient_y(red(), Color::hex(0x0000ff))
}

#[test]
fn shadow_comes_first_and_gradient_replaces_the_flat_fill() {
    let mut h = H::new(fancy_view);
    let cmds = cmds_of(&mut h);
    match &cmds[0] {
        DrawCmd::Shadow {
            rect, blur, radius, ..
        } => {
            // offset by dy, grown by the spread
            assert_eq!((rect.x, rect.y, rect.w, rect.h), (-2.0, 2.0, 104.0, 64.0));
            assert_eq!(*blur, 12.0);
            assert_eq!(*radius, 10.0);
        }
        other => panic!("expected a shadow first, got {other:?}"),
    }
    match &cmds[1] {
        DrawCmd::Gradient { dir, from, .. } => {
            assert!(
                dir[0].abs() < 1e-5 && (dir[1] - 1.0).abs() < 1e-5,
                "{dir:?}"
            );
            assert_eq!(*from, red());
        }
        other => panic!("expected a gradient, got {other:?}"),
    }
    assert!(!cmds.iter().any(|c| matches!(c, DrawCmd::Rect { .. })));
}

fn image_view(p: &Probe) -> Element<String> {
    let img = gui_core::Image::from_rgba(2, 1, vec![255; 8]).unwrap();
    let e = crate::image(img);
    if p.log.is_empty() {
        e
    } else {
        e.w_px(100.0)
            .h_px(100.0)
            .image_fit(gui_core::ImageFit::Cover)
    }
}

#[test]
fn images_size_to_the_picture_and_crop_for_cover() {
    let mut h = H::new(image_view);
    let cmds = cmds_of(&mut h);
    match &cmds[0] {
        DrawCmd::Image { rect, .. } => assert_eq!((rect.w, rect.h), (2.0, 1.0)),
        other => panic!("{other:?}"),
    }
    h.ui.app.log.push("cover".into());
    h.ui.invalidate();
    let cmds = cmds_of(&mut h);
    assert!(matches!(cmds[0], DrawCmd::PushClip(_)), "{cmds:?}");
    match &cmds[1] {
        DrawCmd::Image { rect, .. } => assert_eq!((rect.w, rect.h), (200.0, 100.0)),
        other => panic!("{other:?}"),
    }
    assert!(matches!(cmds[2], DrawCmd::PopClip));
}

#[test]
fn web_events_reach_the_app_and_none_is_ignored() {
    let mut h = H::new(overlap_view);
    assert!(h.ui.web_event("docs", gui_core::WebEvent::Message("hi".into())));
    assert_eq!(h.log(), ["docs:hi"]);
    assert!(
        !h.ui.web_event("docs", gui_core::WebEvent::Ready),
        "no msg, no redraw"
    );
    assert_eq!(h.log(), ["docs:hi"]);
}

// ---------------------------------------------------------------- icons and animation

const BAR_SVG: &str = r#"<svg viewBox="0 0 10 10"><rect x="0" y="4" width="10" height="2"/></svg>"#;

fn icon_view(_: &Probe) -> Element<String> {
    div()
        .w_px(100.0)
        .h_px(100.0)
        .text_color(Color {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        })
        .child(crate::icon(gui_core::icon_svg(BAR_SVG)).size(5.0))
}

#[test]
fn an_icon_draws_a_mask_tinted_by_the_nearest_text_color() {
    let mut h = H::new(icon_view);
    let cmds = cmds_of(&mut h);
    let imgs: Vec<_> = cmds
        .iter()
        .filter_map(|c| match c {
            DrawCmd::Image {
                rect, image, tint, ..
            } => Some((*rect, image.clone(), *tint)),
            _ => None,
        })
        .collect();
    assert_eq!(imgs.len(), 1);
    let (rect, image, tint) = &imgs[0];
    assert_eq!((rect.w, rect.h), (20.0, 20.0));
    assert_eq!((image.width, image.height), (40, 40), "2x the logical size");
    assert_eq!((tint.r, tint.g, tint.b), (1.0, 0.0, 0.0), "parent's color");
}

fn spin_view(_: &Probe) -> Element<String> {
    crate::icon(gui_core::icon_svg(BAR_SVG))
        .size(5.0)
        .animate(gui_style::Animation::spin(1000.0))
}

fn first_image_id(h: &mut H) -> u64 {
    cmds_of(h)
        .iter()
        .find_map(|c| match c {
            DrawCmd::Image { image, .. } => Some(image.id),
            _ => None,
        })
        .unwrap()
}

#[test]
fn an_animation_runs_frame_by_frame_and_keeps_the_frame_loop_going() {
    let mut h = H::new(spin_view);
    let before = first_image_id(&mut h);
    h.ms += 250;
    let now = h.now();
    let frame = h.ui.paint(200.0, 200.0, &mut Fixed, now);
    assert!(frame.animating, "a looping animation never settles");
    let after = first_image_id(&mut h);
    assert_ne!(before, after, "a quarter turn is a different raster");
}

fn fade_view(_: &Probe) -> Element<String> {
    div()
        .w_px(50.0)
        .h_px(50.0)
        .bg(red())
        .animate(gui_style::Animation::fade_out(100.0))
}

#[test]
fn a_one_shot_animation_ends_and_holds_its_last_frame() {
    let mut h = H::new(fade_view);
    h.ms += 500;
    let now = h.now();
    let frame = h.ui.paint(200.0, 200.0, &mut Fixed, now);
    assert!(!frame.animating);
    assert!(
        !frame.cmds.iter().any(|c| matches!(c, DrawCmd::Rect { .. })),
        "faded to nothing"
    );
}

// ---------------------------------------------------------------- exit animations

fn presence_view(p: &Probe) -> Element<String> {
    let shown = p.log.is_empty();
    div().w_px(200.0).h_px(200.0).children(shown.then(|| {
        div().id(7).w_px(50.0).h_px(50.0).bg(red()).exit(
            gui_style::Animation::slide_out(0.0, 20.0, 100.0).easing(gui_style::Easing::Linear),
        )
    }))
}

fn red_rects(cmds: &[DrawCmd]) -> Vec<(f32, f32, f32)> {
    cmds.iter()
        .filter_map(|c| match c {
            DrawCmd::Rect { rect, color, .. } if color.r == 1.0 => Some((rect.y, rect.h, color.a)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_removed_element_fades_out_as_a_ghost_then_disappears() {
    let mut h = H::new(presence_view);
    assert_eq!(red_rects(&cmds_of(&mut h)), [(0.0, 50.0, 1.0)]);

    // the view stops returning it
    h.ui.app.log.push("hide".into());
    h.ui.invalidate();
    h.ms += 50;
    let now = h.now();
    let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
    assert!(f.animating, "the ghost keeps the frame loop going");
    assert_eq!(
        red_rects(&f.cmds),
        [(0.0, 50.0, 1.0)],
        "starts where it was"
    );
    h.ms += 50;
    let now = h.now();
    let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
    let r = red_rects(&f.cmds);
    assert_eq!(r.len(), 1, "drawn once, as a ghost");
    assert!(r[0].2 < 1.0 && r[0].2 > 0.0, "half faded: {r:?}");
    assert!(r[0].0 > 0.0, "and sliding down");

    h.ms += 200;
    let now = h.now();
    let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
    assert!(!f.animating);
    assert!(red_rects(&f.cmds).is_empty(), "gone");
}

#[test]
fn an_element_that_comes_back_cancels_its_ghost() {
    let mut h = H::new(presence_view);
    cmds_of(&mut h);
    h.ui.app.log.push("hide".into());
    h.ui.invalidate();
    h.ms += 30;
    cmds_of(&mut h);
    h.ui.app.log.clear();
    h.ui.invalidate();
    h.ms += 10;
    let r = red_rects(&cmds_of(&mut h));
    assert_eq!(
        r,
        [(0.0, 50.0, 1.0)],
        "the live element, not a second ghost"
    );
}

#[test]
fn an_exit_node_inside_a_removed_parent_is_not_drawn_twice() {
    fn view(p: &Probe) -> Element<String> {
        div()
            .w_px(200.0)
            .h_px(200.0)
            .children(p.log.is_empty().then(|| {
                div()
                    .id(1)
                    .w_px(60.0)
                    .h_px(60.0)
                    .exit(gui_style::Animation::fade_out(100.0))
                    .child(
                        div()
                            .id(2)
                            .w_px(30.0)
                            .h_px(30.0)
                            .bg(red())
                            .exit(gui_style::Animation::fade_out(100.0)),
                    )
            }))
    }
    let mut h = H::new(view);
    cmds_of(&mut h);
    h.ui.app.log.push("x".into());
    h.ui.invalidate();
    h.ms += 20;
    assert_eq!(red_rects(&cmds_of(&mut h)).len(), 1);
}

// ---------------------------------------------------------------- autofocus

fn focus_view(p: &Probe) -> Element<String> {
    let show = !p.log.iter().any(|l| l == "hide");
    div()
        .w_px(200.0)
        .h_px(200.0)
        .child(
            div()
                .id(1)
                .w_px(50.0)
                .h_px(20.0)
                .focus_name("first")
                .on_key_down(|_| Some("first".to_string())),
        )
        .children(show.then(|| {
            div()
                .id(2)
                .w_px(50.0)
                .h_px(20.0)
                .autofocus(true)
                .focus_name("second")
                .on_key_down(|_| Some("second".to_string()))
        }))
}

fn pressed(h: &mut H) -> String {
    h.ui.app.log.retain(|l| l == "hide");
    h.key(Key::Enter);
    h.ui.app
        .log
        .iter()
        .find(|l| *l != "hide")
        .cloned()
        .unwrap_or_default()
}

#[test]
fn autofocus_focuses_what_appears_and_leaves_it_alone_afterwards() {
    let mut h = H::new(focus_view);
    assert_eq!(pressed(&mut h), "second", "on the first frame");

    gui_ui_set_focus("first");
    h.ui.invalidate();
    h.frame();
    assert_eq!(pressed(&mut h), "first", "set_focus by name");

    // a rebuild does not steal focus back while the autofocus element stays
    h.ui.invalidate();
    h.frame();
    assert_eq!(pressed(&mut h), "first");

    // hide and show again: it is new again, so it takes focus
    h.ui.app.log.push("hide".into());
    h.ui.invalidate();
    h.frame();
    h.ui.app.log.clear();
    h.ui.invalidate();
    h.frame();
    assert_eq!(pressed(&mut h), "second");
}

fn gui_ui_set_focus(name: &str) {
    crate::set_focus(name);
}
