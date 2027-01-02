//! Headless event-flow tests: scripted input in, messages out. No window, GPU or text
//! backend; sizes are explicit so layout is deterministic.

use super::*;
use crate::{Action, Keymap, Nav, div, text};
use gui_core::WindowRole;
use gui_style::Styled;
use gui_style::{full, px};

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
    keymap: fn() -> Keymap<String>,
}

impl App for Probe {
    type Msg = String;
    fn update(&mut self, msg: String) {
        self.log.push(msg);
    }
    fn view(&self, _: &ViewCx) -> Element<String> {
        (self.build)(self)
    }
    fn keys(&self) -> Keymap<String> {
        (self.keymap)()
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
        H::with_keys(build, Keymap::new)
    }

    fn with_keys(build: fn(&Probe) -> Element<String>, keymap: fn() -> Keymap<String>) -> H {
        let mut h = H {
            ui: Ui::new(Probe {
                log: Vec::new(),
                build,
                keymap,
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
    fn key_mods(&mut self, key: Key, mods: Modifiers) {
        self.send(Event::KeyDown(KeyEvent {
            key,
            mods,
            repeat: false,
        }));
    }
    fn log(&self) -> Vec<&str> {
        self.ui.app.log.iter().map(|s| s.as_str()).collect()
    }
}

fn root() -> Element<String> {
    div().size(full()).flex_col()
}

// ---------------------------------------------------------------- clicks

fn button_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w(px(100.0))
            .h(px(30.0))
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
                .w(px(100.0))
                .h(px(30.0))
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
    root().child(div().h(px(20.0))).child(
        div()
            .w(px(100.0))
            .h(px(20.0))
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
fn the_app_hears_when_the_window_becomes_active_or_inactive() {
    use std::cell::RefCell;
    struct F(RefCell<Vec<bool>>);
    impl App for F {
        type Msg = bool;
        fn update(&mut self, m: bool) {
            self.0.borrow_mut().push(m);
        }
        fn view(&self, _: &ViewCx) -> Element<bool> {
            div().size(full())
        }
        fn window_focus(&self, focused: bool) -> Option<bool> {
            Some(focused)
        }
    }
    let mut ui = Ui::new(F(RefCell::new(Vec::new())));
    assert!(ui.event_at(Event::WindowActive(false), Instant::now()));
    ui.event_at(Event::WindowActive(true), Instant::now());
    // keyboard focus moving elsewhere (into a web view) is not a deactivation
    ui.event_at(Event::WindowFocus(false), Instant::now());
    assert_eq!(*ui.app.0.borrow(), [false, true]);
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
                    .w(px(100.0))
                    .h(px(20.0))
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
                .w(px(100.0))
                .h(px(50.0))
                .flex_col()
                .overflow_y_scroll()
                .children((0..5).map(|i| {
                    div()
                        .id(i)
                        .w(px(100.0))
                        .h(px(30.0))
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

// -------------------------------------------------------------- scrollbar drag

/// 100 x 50 box with five 30 px rows: 100 px of scroll, thumb 16.7 px long in a 50 px track.
fn bar_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w(px(100.0))
            .h(px(50.0))
            .flex_col()
            .overflow_y_scroll()
            .children((0..5).map(|i| {
                div()
                    .id(i)
                    .w(px(100.0))
                    .h(px(30.0))
                    .on_pointer_down(move |e| Some(format!("row {i} y {:.0}", e.local.y)))
            })),
    )
}

#[test]
fn dragging_the_thumb_scrolls_the_content_and_swallows_the_press() {
    let mut h = H::new(bar_view);
    h.down(95.0, 5.0); // on the thumb (x within 10 px of the right edge, y within 0..16.7)
    assert!(
        h.log().is_empty(),
        "a press on a thumb is not a press on the row"
    );
    h.mv(95.0, 60.0); // far past the end of the track
    h.up(95.0, 60.0);
    h.settle();
    h.down(10.0, 25.0); // content y = 100 + 25: row 4 starts at 120
    assert_eq!(h.log(), ["row 4 y 5"]);
}

#[test]
fn the_thumb_follows_the_pointer_without_easing() {
    let mut h = H::new(bar_view);
    h.down(95.0, 5.0);
    // half way down the track: (50 - 16.7) / 2 = 16.7 px of thumb travel = 50 px of scroll
    h.mv(95.0, 5.0 + (50.0 - 50.0 * 50.0 / 150.0) / 2.0);
    // no h.settle(): a drag lands at once. content y = 50 + 10 = 60 is the start of row 2
    h.up(10.0, 10.0);
    h.down(10.0, 10.0);
    assert_eq!(h.log(), ["row 2 y 0"]);
}

#[test]
fn the_rest_of_the_edge_still_clicks_through() {
    let mut h = H::new(bar_view);
    h.down(95.0, 40.0); // below the thumb: the row there gets the press (content y = 40)
    assert_eq!(h.log(), ["row 1 y 10"]);
}

#[test]
fn releasing_ends_the_drag() {
    let mut h = H::new(bar_view);
    h.down(95.0, 5.0);
    h.up(95.0, 5.0);
    assert!(h.ui.bar_drag.is_none());
    h.mv(95.0, 60.0); // no longer dragging
    h.settle();
    h.down(10.0, 10.0);
    assert_eq!(h.log(), ["row 0 y 10"]);
}

// ------------------------------------------------------------- multi-click

fn count_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w(px(100.0))
            .h(px(30.0))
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
                .w(px(100.0))
                .h(px(30.0))
                .flex_row()
                .overflow_x_scroll()
                .children((0..6).map(|i| div().id(i).w(px(60.0)).h(px(30.0)))),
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
                .w(px(100.0))
                .h(px(30.0))
                .on_click("toggle".to_string())
                .overlay_if(is_open(p), || {
                    Overlay::new(
                        div().w(px(60.0)).h(px(40.0)).on_click("item".to_string()),
                        Placement::Below,
                    )
                    .on_dismiss("dismiss".to_string())
                }),
        )
        .child(
            div()
                .w(px(100.0))
                .h(px(100.0))
                .on_click("under".to_string()),
        )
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
                    .w(px(80.0))
                    .h(px(60.0))
                    .flex_col()
                    .child(div().w(px(80.0)).h(px(20.0)).on_click("close".to_string())),
                Placement::Center,
            )
            .modal()
            .on_dismiss("close".to_string())
        })
        .child(div().w(px(100.0)).h(px(30.0)).on_click("open".to_string()))
        .child(
            div()
                .w(px(100.0))
                .h(px(100.0))
                .on_click("under".to_string()),
        )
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
        keymap: Keymap::new,
    })
}

#[test]
fn text_wraps_to_its_container_width() {
    fn v(_: &Probe) -> Element<String> {
        root().child(
            div()
                .w(px(100.0))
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
                .w(px(100.0))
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
                    .w(px(100.0))
                    .flex_col()
                    .child(text("the quick brown fox")), // 2 lines = 40 px
            )
            .child(
                div()
                    .w(px(100.0))
                    .h(px(10.0))
                    .on_click("marker".to_string()),
            )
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
                .w(px(200.0))
                .h(px(30.0))
                .flex_row()
                .window_drag()
                .child(text("title")) // plain text: still the drag region
                .child(div().w(px(50.0)).h(px(20.0)).on_click("search".to_string()))
                .child(div().grow(1.0))
                .child(
                    div()
                        .w(px(30.0))
                        .h(px(30.0))
                        .hover(|s| s.bg(Color::WHITE))
                        .window_role(WindowRole::Close),
                ),
        )
        .child(div().w(px(200.0)).h(px(100.0)))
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
            div().size(full())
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
            .child(div().w(px(100.0)).h(px(30.0)))
            .child(div().w(px(120.0)).h(px(80.0)).native_view(web("a")))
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
                .w(px(100.0))
                .h(px(50.0))
                .flex_col()
                .overflow_y_scroll()
                .child(div().w(px(100.0)).h(px(40.0)))
                .child(div().w(px(100.0)).h(px(60.0)).native_view(web("a"))),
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
        el.child(div().w(px(50.0)).h(px(50.0)).native_view(web("a")))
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
            .child(div().w(px(10.0)).h(px(10.0)).native_view(web("a")))
            .child(div().w(px(10.0)).h(px(10.0)).native_view(web("b")))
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
        .w(px(200.0))
        .h(px(200.0))
        .child(
            div()
                .absolute()
                .top(0.0)
                .left(0.0)
                .w(px(100.0))
                .h(px(100.0))
                .bg(red())
                .z_index(1)
                .on_click("A".to_string()),
        )
        .child(
            div()
                .absolute()
                .top(0.0)
                .left(0.0)
                .w(px(100.0))
                .h(px(100.0))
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
    div()
        .w(px(200.0))
        .h(px(200.0))
        .opacity(0.5)
        .bg(red())
        .child(
            div()
                .w(px(50.0))
                .h(px(50.0))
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
        .w(px(200.0))
        .h(px(200.0))
        .child(
            div()
                .w(px(50.0))
                .h(px(50.0))
                .bg(red())
                .opacity(0.0)
                .child(text("gone")),
        )
        .child(
            div()
                .w(px(50.0))
                .h(px(50.0))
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
        .w(px(100.0))
        .h(px(60.0))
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
        e.w(px(100.0))
            .h(px(100.0))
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

#[test]
fn a_shortcut_pressed_in_a_web_view_runs_the_apps_keymap() {
    fn keys() -> Keymap<String> {
        Keymap::new().bind("ctrl+t", Action::msg("new-tab".to_string()))
    }
    let mut h = H::with_keys(overlap_view, keys);
    let key = |spec: &str| gui_core::WebEvent::Key {
        spec: spec.into(),
        repeat: false,
    };
    assert!(h.ui.web_event("docs", key("ctrl+t")));
    assert_eq!(h.log(), ["new-tab"]);
    // nothing bound: nothing happens (the page keeps the key anyway)
    assert!(!h.ui.web_event("docs", key("ctrl+j")));
    // an unparsable spec from an untrusted page is ignored
    assert!(!h.ui.web_event("docs", key("ctrl+nonsense")));
    assert_eq!(h.log(), ["new-tab"]);
}

// ---------------------------------------------------------------- icons and animation

const BAR_SVG: &str = r#"<svg viewBox="0 0 10 10"><rect x="0" y="4" width="10" height="2"/></svg>"#;

fn icon_view(_: &Probe) -> Element<String> {
    div()
        .w(px(100.0))
        .h(px(100.0))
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
    h.ui.set_scale(2.0);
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
    assert_eq!(
        (image.width, image.height),
        (40, 40),
        "rasterized at the device size (scale 2)"
    );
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
        .w(px(50.0))
        .h(px(50.0))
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
    div().w(px(200.0)).h(px(200.0)).children(shown.then(|| {
        div().id(7).w(px(50.0)).h(px(50.0)).bg(red()).exit(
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
            .w(px(200.0))
            .h(px(200.0))
            .children(p.log.is_empty().then(|| {
                div()
                    .id(1)
                    .w(px(60.0))
                    .h(px(60.0))
                    .exit(gui_style::Animation::fade_out(100.0))
                    .child(
                        div()
                            .id(2)
                            .w(px(30.0))
                            .h(px(30.0))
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
        .w(px(200.0))
        .h(px(200.0))
        .child(
            div()
                .id(1)
                .w(px(50.0))
                .h(px(20.0))
                .name("first")
                .on_key_down(|_| Some("first".to_string())),
        )
        .children(show.then(|| {
            div()
                .id(2)
                .w(px(50.0))
                .h(px(20.0))
                .autofocus(true)
                .name("second")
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

fn font_view(_: &Probe) -> Element<String> {
    div()
        .font_family("Inter")
        .font_bold()
        .child(text("inherits"))
        .child(text("italic too").italic())
        .child(text("own family").font_family("Mono").font_normal())
}

/// Fonts are inherited down the tree and each property overlays the parent's.
#[test]
fn font_properties_inherit_and_overlay() {
    use gui_core::font;
    let mut h = H::new(font_view);
    let cmds = cmds_of(&mut h);
    let face = |t: &str| {
        cmds.iter()
            .find_map(|c| match c {
                DrawCmd::Text { text, font: f, .. } if text == t => Some(font::key(*f)),
                _ => None,
            })
            .unwrap()
    };
    let (inter, mono) = (font::family("Inter"), font::family("Mono"));
    let a = face("inherits");
    assert_eq!((a.family, a.weight, a.italic), (Some(inter), 700, false));
    let b = face("italic too");
    assert_eq!((b.family, b.weight, b.italic), (Some(inter), 700, true));
    let c = face("own family");
    assert_eq!((c.family, c.weight, c.italic), (Some(mono), 400, false));
}

/// Text without any font property draws in the default UI font.
#[test]
fn plain_text_uses_the_default_font() {
    let mut h = H::new(|_| div().child(text("plain")));
    let cmds = cmds_of(&mut h);
    assert!(
        cmds.iter().any(|c| matches!(c,
        DrawCmd::Text { text, font, .. } if text == "plain" && *font == gui_core::FontId::DEFAULT))
    );
}

// ---------------------------------------------------------------- scale + exit space

fn scaled_view(_: &Probe) -> Element<String> {
    div().w(px(200.0)).h(px(200.0)).child(
        div()
            .w(px(100.0))
            .h(px(40.0))
            .bg(red())
            .rounded(2.0)
            .animate(
                gui_style::Animation::new(100.0)
                    .easing(gui_style::Easing::Linear)
                    .from(|k| k.scale(0.5))
                    .to(|k| k.scale(1.0)),
            ),
    )
}

#[test]
fn an_animated_scale_resizes_about_the_center() {
    let mut h = H::new(scaled_view);
    let rect_at = |h: &mut H, ms: u64| {
        h.ms = ms;
        let now = h.now();
        let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
        f.cmds
            .iter()
            .find_map(|c| match c {
                DrawCmd::Rect { rect, color, .. } if color.r == 1.0 => Some(*rect),
                _ => None,
            })
            .unwrap()
    };
    let a = rect_at(&mut h, 0);
    assert_eq!((a.w, a.h), (50.0, 20.0), "half size at the start");
    assert_eq!(
        (a.x + a.w / 2.0, a.y + a.h / 2.0),
        (50.0, 20.0),
        "same center"
    );
    let b = rect_at(&mut h, 200);
    assert_eq!(
        (b.x, b.y, b.w, b.h),
        (0.0, 0.0, 100.0, 40.0),
        "natural size at the end"
    );
}

fn list_view(p: &Probe) -> Element<String> {
    let space = if p.log.iter().any(|l| l == "collapse") {
        gui_style::ExitSpace::Collapse
    } else if p.log.iter().any(|l| l == "hold") {
        gui_style::ExitSpace::Hold
    } else {
        gui_style::ExitSpace::Release
    };
    let removed = p.log.iter().any(|l| l == "remove");
    let item = |id: u32, c: gui_core::Color| div().id(id).w(px(100.0)).h(px(20.0)).bg(c);
    div()
        .w(px(200.0))
        .h(px(200.0))
        .flex_col()
        .child(item(1, red()))
        .children((!removed).then(|| {
            item(2, gui_core::rgb(0x00ff00))
                .exit(gui_style::Animation::fade_out(100.0).easing(gui_style::Easing::Linear))
                .exit_space(space)
        }))
        .child(item(3, gui_core::rgb(0x0000ff)))
}

/// y of the blue item
fn blue_y(f: &Frame) -> f32 {
    f.cmds
        .iter()
        .find_map(|c| match c {
            DrawCmd::Rect { rect, color, .. } if color.b == 1.0 && color.r == 0.0 => Some(rect.y),
            _ => None,
        })
        .unwrap()
}

fn remove_with(space: &str) -> (H, Vec<f32>) {
    let mut h = H::new(list_view);
    // the space behavior comes from the element as it was last drawn
    h.ui.app.log.push(space.into());
    h.ui.invalidate();
    let f0 = {
        let now = h.now();
        h.ui.paint(200.0, 200.0, &mut Fixed, now)
    };
    assert_eq!(blue_y(&f0), 40.0);
    h.ui.app.log.push("remove".into());
    h.ui.invalidate();
    let mut ys = Vec::new();
    for ms in [10u64, 60, 150] {
        h.ms = ms;
        let now = h.now();
        let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
        ys.push(blue_y(&f));
    }
    (h, ys)
}

#[test]
fn released_space_closes_at_once() {
    let (_, ys) = remove_with("release");
    assert_eq!(ys, [20.0, 20.0, 20.0]);
}

#[test]
fn held_space_stays_until_the_exit_ends() {
    let (_, ys) = remove_with("hold");
    assert_eq!(ys, [40.0, 40.0, 20.0]);
}

#[test]
fn collapsing_space_shrinks_while_the_exit_plays() {
    let (_, ys) = remove_with("collapse");
    assert_eq!(ys[2], 20.0, "done: {ys:?}");
    assert!(ys[0] > ys[1] && ys[1] > 20.0 && ys[0] <= 40.0, "{ys:?}");
}

// ---------------------------------------------------------------- layout transitions

fn glide_view(p: &Probe) -> Element<String> {
    let pushed = p.log.is_empty();
    div()
        .w(px(200.0))
        .h(px(200.0))
        .flex_col()
        .children(pushed.then(|| div().id(1).w(px(100.0)).h(px(20.0))))
        .child(
            div()
                .id(2)
                .w(px(100.0))
                .h(px(20.0))
                .bg(red())
                .layout_transition(100.0),
        )
}

#[test]
fn a_box_glides_to_its_new_place() {
    let mut h = H::new(glide_view);
    let y_at = |h: &mut H, ms: u64| {
        h.ms = ms;
        let now = h.now();
        let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
        (red_rects(&f.cmds)[0].0, f.animating)
    };
    assert_eq!(y_at(&mut h, 0).0, 20.0);
    // the first child goes: the layout puts the box at y = 0
    h.ui.app.log.push("go".into());
    h.ui.invalidate();
    assert_eq!(y_at(&mut h, 10).0, 20.0, "starts where it was");
    let (mid, animating) = y_at(&mut h, 60);
    assert!(mid > 0.0 && mid < 20.0 && animating, "on its way: {mid}");
    let (end, animating) = y_at(&mut h, 200);
    assert_eq!(end, 0.0);
    assert!(!animating, "settled: the frame loop can rest");
}

#[test]
fn a_box_that_never_moves_does_not_animate() {
    let mut h = H::new(glide_view);
    let _ = cmds_of(&mut h);
    h.ms = 500;
    let now = h.now();
    let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
    assert!(!f.animating);
}

fn auto_view(p: &Probe) -> Element<String> {
    let pushed = p.log.is_empty();
    div()
        .w(px(200.0))
        .h(px(200.0))
        .flex_col()
        .children_transition(100.0)
        .children(pushed.then(|| div().id(1).w(px(100.0)).h(px(20.0))))
        .child(div().id(2).w(px(100.0)).h(px(20.0)).bg(red()))
}

#[test]
fn children_transition_makes_every_child_glide() {
    let mut h = H::new(auto_view);
    let y_at = |h: &mut H, ms: u64| {
        h.ms = ms;
        let now = h.now();
        let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
        red_rects(&f.cmds)[0].0
    };
    assert_eq!(y_at(&mut h, 0), 20.0);
    h.ui.app.log.push("go".into());
    h.ui.invalidate();
    assert_eq!(y_at(&mut h, 10), 20.0);
    let mid = y_at(&mut h, 60);
    assert!(mid > 0.0 && mid < 20.0, "on its way: {mid}");
    assert_eq!(y_at(&mut h, 200), 0.0);
}

fn spring_view(p: &Probe) -> Element<String> {
    let pushed = p.log.is_empty();
    div()
        .w(px(200.0))
        .h(px(200.0))
        .flex_col()
        .children(pushed.then(|| div().id(1).w(px(100.0)).h(px(20.0))))
        .child(
            div()
                .id(2)
                .w(px(100.0))
                .h(px(20.0))
                .bg(red())
                .layout_transition(200.0)
                .ease(gui_style::Easing::spring(0.6)),
        )
}

#[test]
fn a_spring_overshoots_then_settles() {
    let mut h = H::new(spring_view);
    h.ms = 0;
    let now = h.now();
    h.ui.paint(200.0, 200.0, &mut Fixed, now);
    h.ui.app.log.push("go".into());
    h.ui.invalidate();
    let mut lowest = f32::MAX;
    for ms in (0..=300).step_by(10) {
        h.ms = ms;
        let now = h.now();
        let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
        lowest = lowest.min(red_rects(&f.cmds)[0].0);
    }
    assert!(lowest < -0.5, "went past y = 0: {lowest}");
    h.ms = 400;
    let now = h.now();
    let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
    assert_eq!(red_rects(&f.cmds)[0].0, 0.0);
}

fn manual_view(_: &Probe) -> Element<String> {
    div().w(px(200.0)).h(px(200.0)).child(
        div()
            .w(px(50.0))
            .h(px(50.0))
            .bg(Color::WHITE)
            .animate_manual(
                "fade",
                gui_style::Animation::new(100.0)
                    .easing(gui_style::Easing::Linear)
                    .from(|k| k.opacity(0.0))
                    .to(|k| k.opacity(1.0)),
            ),
    )
}

#[test]
fn a_named_animation_starts_pauses_resumes_and_stops_from_code() {
    let mut h = H::new(manual_view);
    let alpha = |h: &mut H, ms: u64| {
        h.ms = ms;
        let now = h.now();
        let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
        let a = f.cmds.iter().find_map(|c| match c {
            DrawCmd::Rect { rect, color, .. } if rect.w == 50.0 => Some(color.a),
            _ => None,
        });
        (a.unwrap_or(0.0), f.animating)
    };
    // waits for start()
    assert_eq!(alpha(&mut h, 0), (1.0, false));
    crate::animation("fade").start();
    let (a, animating) = alpha(&mut h, 1000);
    assert!(a < 0.05 && animating, "starts at the beginning: {a}");
    let (a, _) = alpha(&mut h, 1050);
    assert!((a - 0.5).abs() < 0.05, "{a}");
    crate::animation("fade").pause();
    let (a, animating) = alpha(&mut h, 1055);
    assert!(!animating, "a paused animation lets the frame loop rest");
    let held = a;
    assert_eq!(alpha(&mut h, 1500).0, held, "frozen");
    crate::animation("fade").resume();
    let _ = alpha(&mut h, 1500);
    assert_eq!(alpha(&mut h, 1700), (1.0, false), "ran out the rest");
    crate::animation("fade").restart();
    assert!(alpha(&mut h, 1800).0 < 0.05);
    crate::animation("fade").stop();
    assert_eq!(alpha(&mut h, 1850), (1.0, false), "stopped: plain style");
}

#[test]
fn a_named_animation_seeks_changes_speed_and_reverses() {
    let mut h = H::new(manual_view);
    let alpha = |h: &mut H, ms: u64| {
        h.ms = ms;
        let now = h.now();
        let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
        f.cmds
            .iter()
            .find_map(|c| match c {
                DrawCmd::Rect { rect, color, .. } if rect.w == 50.0 => Some(color.a),
                _ => None,
            })
            .unwrap_or(0.0)
    };
    let _ = alpha(&mut h, 0);
    // seek on a stopped animation shows that frame, paused
    crate::animation("fade").seek(50.0);
    assert!((alpha(&mut h, 10) - 0.5).abs() < 0.05);
    assert!((alpha(&mut h, 500) - 0.5).abs() < 0.05, "stays paused");
    // double speed from there: 25 ms of wall clock = 50 ms of animation
    crate::animation("fade").resume();
    let _ = alpha(&mut h, 1000);
    crate::animation("fade").speed(2.0);
    let _ = alpha(&mut h, 1000);
    let a = alpha(&mut h, 1015);
    assert!((a - 0.8).abs() < 0.06, "{a}");
    // reverse: runs back towards the start and stops there
    crate::animation("fade").speed(1.0);
    crate::animation("fade").reverse();
    let _ = alpha(&mut h, 1015);
    let a = alpha(&mut h, 1035);
    assert!(a < 0.7 && a > 0.4, "{a}");
    let _ = alpha(&mut h, 2000);
    assert!(alpha(&mut h, 2100) < 0.02, "rests at the start");
}

fn rect_view(_: &Probe) -> Element<String> {
    div().w(px(300.0)).h(px(300.0)).p(2.5).child(
        div()
            .w(px(100.0))
            .h(px(40.0))
            .mt(5.0)
            .bg(Color::WHITE)
            .name("box"),
    )
}

#[test]
fn rect_of_reports_a_named_elements_window_rect() {
    let mut h = H::new(rect_view);
    assert!(crate::rect_of("box").is_none() || h.ms == 0);
    let now = h.now();
    h.ui.paint(300.0, 300.0, &mut Fixed, now);
    let r = crate::rect_of("box").expect("measured");
    assert_eq!((r.x, r.y, r.w, r.h), (10.0, 30.0, 100.0, 40.0));
    assert!(crate::rect_of("nope").is_none());
}

fn grid_panel_view(_: &Probe) -> Element<String> {
    div().w(px(400.0)).h(px(600.0)).child(
        div()
            .flex_col()
            .gap(3.0)
            .w(full())
            .h(full())
            .items_center()
            .justify_between()
            .child(div().w(full()).h(px(30.0)))
            .child(
                crate::virtual_grid(600, 112.0, 132.0, |_| div().w(px(50.0)).h(px(50.0)))
                    .name("g1")
                    .w(full())
                    .flex_1()
                    .cell_gap(8.0, 8.0)
                    .cell_stretch(true),
            )
            .child(div().w(full()).h(px(20.0))),
    )
}

#[test]
fn a_flex_1_grid_in_a_column_fills_the_free_height() {
    let mut h = H::new(grid_panel_view);
    let now = h.now();
    h.ui.paint(400.0, 600.0, &mut Fixed, now);
    let now = h.now();
    h.ui.paint(400.0, 600.0, &mut Fixed, now);
    let r = crate::rect_of("g1").expect("measured");
    assert!(r.h > 500.0, "grid height {}", r.h);
}

fn group_hover_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w(px(100.0))
            .h(px(100.0))
            .on_click("card".to_string())
            .child(
                div()
                    .w(px(20.0))
                    .h(px(20.0))
                    .bg(red())
                    .opacity(0.0)
                    .group_hover(|s| s.opacity(1.0)),
            ),
    )
}

#[test]
fn group_hover_shows_a_child_while_the_parent_is_hovered() {
    let mut h = H::new(group_hover_view);
    let visible = |h: &mut H| red_rects(&cmds_of(h)).iter().any(|r| r.2 > 0.5);
    assert!(!visible(&mut h), "hidden before hover");
    h.mv(90.0, 90.0); // on the card, away from the child
    assert!(visible(&mut h), "shown while the card is hovered");
    h.mv(150.0, 150.0);
    assert!(!visible(&mut h), "hidden again after the pointer leaves");
    h.key(Key::Tab); // keyboard focus on the card does not reveal it
    assert!(!visible(&mut h), "keyboard focus does not trigger it");
}

fn remote_style_view(_: &Probe) -> Element<String> {
    root().child(
        div().name("card").w(px(100.0)).h(px(100.0)).child(
            div()
                .w(px(20.0))
                .h(px(20.0))
                .hover_of("card", |s| s.bg(red())),
        ),
    )
}

#[test]
fn a_child_can_style_a_named_ancestor_while_it_is_hovered() {
    let mut h = H::new(remote_style_view);
    let tall = |h: &mut H| red_rects(&cmds_of(h)).iter().any(|r| r.1 == 100.0);
    assert!(!tall(&mut h), "plain card before hover");
    h.mv(10.0, 10.0); // over the child
    assert!(tall(&mut h), "card turns red while the child is hovered");
    h.mv(90.0, 90.0); // on the card, off the child
    assert!(
        !tall(&mut h),
        "and back when the pointer moves off the child"
    );
}

#[test]
fn a_chain_runs_its_actions_in_order() {
    fn keys() -> Keymap<String> {
        Keymap::new()
            .bind("/", Action::focus("search"))
            .bind(
                "down",
                Action::chain([Action::Blur, Action::msg("after-blur".to_string())]),
            )
            .typing()
    }
    let mut h = H::with_keys(typing_view, keys);
    h.key(Key::Char('/'));
    assert!(h.ui.focused.is_some());
    h.key(Key::Down);
    assert!(h.ui.focused.is_none(), "the field lost focus");
    assert_eq!(h.log(), ["after-blur"]);
}

#[test]
fn an_invalid_hotkey_is_skipped_not_a_panic() {
    fn keys() -> Keymap<String> {
        Keymap::new()
            .bind("ctrl+nonsense", Action::msg("never".to_string()))
            .bind("alt+right", Action::msg("next".to_string()))
    }
    fn view(_: &Probe) -> Element<String> {
        root().child(
            div()
                .w(px(50.0))
                .h(px(20.0))
                .hotkey("bogus+key+")
                .on_click("x".to_string()),
        )
    }
    let mut h = H::with_keys(view, keys);
    h.key_mods(Key::Right, alt());
    assert_eq!(h.log(), ["next"]);
}

// ---------------------------------------------------------------- components / cascade

fn probe_w(name: &'static str) -> Element<String> {
    // a widget whose width reports what it inherited: density*100 + text size
    crate::component(move |cx| {
        div()
            .w(px(cx.density() as f32 * 100.0
                + cx.text_size().unwrap_or(0.0)
                + 300.0))
            .h(px(10.0))
            .name(name)
    })
}

fn cascade_view(_: &Probe) -> Element<String> {
    root().density(1).text_size(20.0).child(probe_w("a")).child(
        div()
            .density(-1)
            .child(probe_w("b"))
            .child(probe_w("c").density(2).text_size(7.0)),
    )
}

#[test]
fn a_component_sees_what_its_ancestors_cascade_and_the_nearest_one_wins() {
    let h = H::new(cascade_view);
    let w = |n: &str| crate::rect_of(n).map(|r| r.w);
    assert_eq!(
        w("a"),
        Some(300.0 + 100.0 + 20.0),
        "root's density and text size"
    );
    assert_eq!(
        w("b"),
        Some(300.0 - 100.0 + 20.0),
        "a nearer density wins, text size still inherited"
    );
    assert_eq!(
        w("c"),
        Some(300.0 + 200.0 + 7.0),
        "the widget's own values win"
    );
    drop(h);
}

#[test]
fn what_the_caller_sets_on_a_component_wins_and_provided_values_reach_it() {
    fn view(_: &Probe) -> Element<String> {
        root().provide(5u32).child(
            div().provide(9u32).child(
                crate::component(|cx| {
                    let n = *cx.get::<u32>().expect("provided");
                    div().w(px(n as f32)).h(px(10.0)).bg(red())
                })
                .h(px(33.0)) // the caller's size wins over the widget's
                .name("p"),
            ),
        )
    }
    let _h = H::new(view);
    let r = crate::rect_of("p").expect("named by the caller");
    assert_eq!((r.w, r.h), (9.0, 33.0), "nearest provider, caller's height");
}

#[test]
fn a_component_keeps_its_clickability_and_identity_across_rebuilds() {
    fn view(_: &Probe) -> Element<String> {
        root()
            .child(crate::component(|_| div().w(px(40.0)).h(px(20.0))).on_click("hit".to_string()))
    }
    let mut h = H::new(view);
    h.click(10.0, 10.0);
    h.ui.invalidate();
    h.frame();
    h.click(10.0, 10.0);
    assert_eq!(h.log(), ["hit", "hit"]);
}

// ---------------------------------------------------------------- toasts

fn toast_page(_: &Probe) -> Element<String> {
    root().child(div().w(px(50.0)).h(px(20.0)))
}

fn paint_at(h: &mut H, ms: u64) -> Frame {
    h.ms = ms;
    let now = h.now();
    h.ui.paint(800.0, 600.0, &mut Fixed, now)
}

#[test]
fn a_toast_appears_bottom_right_and_times_out() {
    let mut h = H::new(toast_page);
    crate::toast(crate::Toast::new("Saved").duration(1000.0));
    paint_at(&mut h, 0);
    paint_at(&mut h, 16); // laid out
    let r = crate::rect_of("__toast1").expect("toast is on screen");
    assert!(
        r.x + r.w > 780.0 && r.y + r.h > 570.0,
        "bottom-right: {r:?}"
    );
    // idle but timed: the backend is told when to come back, not asked for frames
    let f = paint_at(&mut h, 600);
    assert!(
        f.wake_ms.is_some_and(|ms| ms <= 400),
        "wake {:?}",
        f.wake_ms
    );
    paint_at(&mut h, 1100); // out of time: view rebuilt without it
    paint_at(&mut h, 3000); // exit animation and the grace period are over
    paint_at(&mut h, 3016);
    assert!(crate::rect_of("__toast1").is_none());
}

#[test]
fn a_keyed_toast_is_replaced_in_place_and_can_be_dismissed() {
    let mut h = H::new(toast_page);
    crate::toast(crate::Toast::new("Saving 1/3").key("save").sticky());
    paint_at(&mut h, 0);
    crate::toast(crate::Toast::new("Saving 2/3").key("save").sticky());
    paint_at(&mut h, 16);
    paint_at(&mut h, 32);
    assert!(crate::rect_of("__toast1").is_some());
    assert!(crate::rect_of("__toast2").is_none(), "no second toast");
    crate::dismiss_toast("save");
    paint_at(&mut h, 48);
    paint_at(&mut h, 3000);
    paint_at(&mut h, 3016);
    assert!(crate::rect_of("__toast1").is_none());
}

#[test]
fn the_toast_timer_pauses_while_the_pointer_is_over_the_stack() {
    let mut h = H::new(toast_page);
    crate::toast(crate::Toast::new("hover me").duration(500.0));
    paint_at(&mut h, 0);
    paint_at(&mut h, 16);
    let r = crate::rect_of("__toast1").unwrap();
    h.ms = 100;
    let now = h.now();
    h.ui.event_at(
        Event::MouseMove(Point {
            x: r.x + 10.0,
            y: r.y + 10.0,
        }),
        now,
    );
    paint_at(&mut h, 120);
    let f = paint_at(&mut h, 2000); // way past 500 ms, but held
    assert!(
        crate::rect_of("__toast1").is_some(),
        "still there while hovered"
    );
    assert_eq!(f.wake_ms, None, "no timer runs while paused");
}

#[test]
fn clicking_a_toast_dismisses_it_and_its_action_sends_the_message() {
    let mut h = H::new(toast_page);
    crate::toast(
        crate::Toast::new("Deleted")
            .action("Undo", "undo".to_string())
            .sticky(),
    );
    crate::toast(crate::Toast::new("Plain").sticky());
    paint_at(&mut h, 0);
    paint_at(&mut h, 400);
    let plain = crate::rect_of("__toast2").unwrap();
    let c = Point {
        x: plain.x + 20.0,
        y: plain.y + plain.h / 2.0,
    };
    h.ms = 410;
    let now = h.now();
    h.ui.event_at(
        Event::MouseDown {
            pos: c,
            button: MouseButton::Left,
            mods: NO_MODS,
        },
        now,
    );
    h.ui.event_at(
        Event::MouseUp {
            pos: c,
            button: MouseButton::Left,
            mods: NO_MODS,
        },
        now,
    );
    paint_at(&mut h, 420);
    paint_at(&mut h, 3000);
    paint_at(&mut h, 3016);
    assert!(
        crate::rect_of("__toast2").is_none(),
        "clicked toast is gone"
    );
    // the other one has an action button on its right edge
    let first = crate::rect_of("__toast1").expect("still shown");
    let p = Point {
        x: first.x + first.w - 30.0,
        y: first.y + first.h / 2.0,
    };
    h.ms = 3100;
    let now = h.now();
    h.ui.event_at(
        Event::MouseDown {
            pos: p,
            button: MouseButton::Left,
            mods: NO_MODS,
        },
        now,
    );
    h.ui.event_at(
        Event::MouseUp {
            pos: p,
            button: MouseButton::Left,
            mods: NO_MODS,
        },
        now,
    );
    assert_eq!(h.log(), ["undo"]);
}

#[test]
fn enter_once_plays_the_first_time_only() {
    fn view(p: &Probe) -> Element<String> {
        let shown = p.log.len() % 2 == 0;
        root().child(if shown {
            div()
                .id("cell")
                .w(px(40.0))
                .h(px(40.0))
                .bg(red())
                .enter_once(Animation::fade_in(100.0).easing(gui_style::Easing::Linear))
        } else {
            div().w(px(1.0)).h(px(1.0))
        })
    }
    let mut h = H::new(view);
    let faded = |h: &mut H| red_rects(&cmds_of(h)).iter().any(|r| r.2 < 0.99);
    h.ms += 50;
    assert!(faded(&mut h), "fades in the first time");
    h.ms += 500;
    h.frame();
    assert!(!faded(&mut h), "settled");
    h.ui.app.update("gone".into());
    h.ui.invalidate();
    h.frame();
    h.ui.app.update("back".into());
    h.ui.invalidate();
    h.ms += 16;
    h.frame();
    assert!(!faded(&mut h), "no replay when it comes back");
}

// ---------------------------------------------------------------- virtual lists / grids

thread_local! {
    static BUILT: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn built() -> Vec<usize> {
    BUILT.with(|b| std::mem::take(&mut *b.borrow_mut()))
}

fn vlist_view(_: &Probe) -> Element<String> {
    root().child(
        crate::virtual_list(1000, 20.0, |i| {
            BUILT.with(|b| b.borrow_mut().push(i));
            div()
                .bg(red())
                .on_pointer_down(move |_| Some(format!("row {i}")))
        })
        .w(px(100.0))
        .h(px(100.0)),
    )
}

/// Rows (index, y) drawn on screen, from the red rects.
fn drawn_rows(h: &mut H) -> Vec<f32> {
    cmds_of(h)
        .iter()
        .filter_map(|c| match c {
            DrawCmd::Rect { rect, color, .. } if color.r == 1.0 && color.g == 0.0 => Some(rect.y),
            _ => None,
        })
        .collect()
}

#[test]
fn a_virtual_list_builds_only_what_is_in_view() {
    built();
    let mut h = H::new(vlist_view);
    let b = built();
    // 5 rows of 20 px fit in 100 px; 2 more are built beyond them
    assert_eq!(b, (0..7).collect::<Vec<_>>(), "{b:?}");
    let ys = drawn_rows(&mut h);
    assert_eq!(ys.len(), 7, "{ys:?}");
    assert_eq!(ys[0], 0.0);
    assert_eq!(ys[1], 20.0);
}

#[test]
fn scrolling_moves_the_window_of_built_rows() {
    built();
    let mut h = H::new(vlist_view);
    built();
    // 10 notches of 48 px = 480 px: row 24 at the top
    for _ in 0..10 {
        h.send(Event::Wheel {
            pos: Point { x: 10.0, y: 10.0 },
            dx: 0.0,
            dy: -1.0,
        });
    }
    h.settle();
    let b = built();
    assert!(b.contains(&24) && !b.contains(&0), "{b:?}");
    assert!(b.len() < 200, "nowhere near all 1000: {}", b.len());
    // a click lands on the right row: y = 10 is 10 px into the first visible row
    h.down(10.0, 10.0);
    assert_eq!(h.log(), ["row 24"]);
}

#[test]
fn a_virtual_list_scrolls_the_height_of_all_its_rows() {
    let mut h = H::new(vlist_view);
    // scroll as far as the wheel goes: the end of 1000 rows of 20 px
    for _ in 0..500 {
        h.send(Event::Wheel {
            pos: Point { x: 10.0, y: 10.0 },
            dx: 0.0,
            dy: -10.0,
        });
    }
    h.settle();
    let ys = drawn_rows(&mut h);
    let last = ys.iter().cloned().fold(f32::MIN, f32::max);
    assert!(
        last >= 80.0 - 0.5 && last <= 100.0,
        "last row at the bottom: {ys:?}"
    );
}

fn vgrid_view(_: &Probe) -> Element<String> {
    root().child(
        crate::virtual_grid(100, 30.0, 20.0, |i| {
            BUILT.with(|b| b.borrow_mut().push(i));
            div().bg(red())
        })
        .cell_gap(5.0, 5.0)
        .w(px(100.0))
        .h(px(60.0)),
    )
}

#[test]
fn a_virtual_grid_fills_rows_with_as_many_columns_as_fit() {
    built();
    let mut h = H::new(vgrid_view);
    let _ = built();
    let cmds = cmds_of(&mut h);
    let xs: std::collections::BTreeSet<i32> = cmds
        .iter()
        .filter_map(|c| match c {
            DrawCmd::Rect { rect, color, .. }
                if color.r == 1.0 && color.g == 0.0 && rect.y == 0.0 =>
            {
                Some(rect.x as i32)
            }
            _ => None,
        })
        .collect();
    // 100 px wide, 30 px cells, 5 px gaps: 3 columns at x = 0, 35, 70
    assert_eq!(xs.into_iter().collect::<Vec<_>>(), [0, 35, 70]);
}

fn vcount_view(p: &Probe) -> Element<String> {
    let n = if p.log.is_empty() { 1000 } else { 3 };
    root().child(
        crate::virtual_list(n, 20.0, |_| div().bg(red()))
            .w(px(100.0))
            .h(px(100.0)),
    )
}

#[test]
fn a_shorter_list_rebuilds_with_fewer_rows() {
    let mut h = H::new(vcount_view);
    assert_eq!(drawn_rows(&mut h).len(), 7);
    h.ui.app.log.push("filter".into());
    h.ui.invalidate();
    h.frame();
    assert_eq!(drawn_rows(&mut h).len(), 3);
}

fn big_grid_view(_: &Probe) -> Element<String> {
    root().child(
        crate::virtual_grid(200_000, 120.0, 140.0, |i| {
            div()
                .flex_col()
                .gap(1.0)
                .child(div().w(px(120.0)).h(px(110.0)).bg(red()))
                .child(text(format!("image {i}.png")))
        })
        .cell_gap(8.0, 8.0)
        .w(px(1000.0))
        .h(px(700.0)),
    )
}

/// `cargo test -p gui-ui --release big_grid -- --ignored --nocapture`
#[test]
#[ignore]
fn big_grid_frame_cost() {
    let mut h = H::new(big_grid_view);
    let t = Instant::now();
    let n = 200;
    for _ in 0..n {
        h.ui.invalidate(); // a rebuild per frame, as every event causes
        h.ms += 16;
        h.send(Event::Wheel {
            pos: Point { x: 10.0, y: 10.0 },
            dx: 0.0,
            dy: -1.0,
        });
    }
    println!(
        "{:.3} ms per rebuilt + scrolled frame, 200000 cells",
        t.elapsed().as_secs_f64() * 1000.0 / n as f64
    );
}

// ---------------------------------------------------------------- benchmarks
//
// Run with real numbers (release, real taffy): `cargo test -p gui-ui --release bench_ -- --ignored
// --nocapture`. Each prints the cost of one frame that rebuilds `view()` and lays the tree out, as
// every event does.

fn bench_frames(name: &str, build: fn(&Probe) -> Element<String>) {
    let mut h = H::new(build);
    let n = 100;
    let t = Instant::now();
    for _ in 0..n {
        h.ui.invalidate();
        h.ms += 16;
        h.frame();
    }
    println!(
        "{name}: {:.3} ms per rebuilt frame",
        t.elapsed().as_secs_f64() * 1000.0 / n as f64
    );
}

fn flat_rows_view(rows: usize) -> Element<String> {
    let mut col = div().flex_col().gap(1.0);
    for i in 0..rows {
        col = col.child(
            div()
                .id(i)
                .flex_row()
                .gap(2.0)
                .p(2.0)
                .bg(red())
                .hover(|s| s.bg(red()))
                .child(text(format!("row {i}")))
                .child(div().flex_1())
                .child(text("detail")),
        );
    }
    root().child(col.overflow_y_scroll().w(px(400.0)).h(px(600.0)))
}

fn deep_view(depth: usize, fan: usize) -> Element<String> {
    fn level(d: usize, fan: usize) -> Element<String> {
        let mut e = div().flex_col().p(0.5).bg(red());
        if d == 0 {
            return e.child(text("leaf"));
        }
        for _ in 0..fan {
            e = e.child(level(d - 1, fan));
        }
        e
    }
    root().child(level(depth, fan))
}

#[test]
#[ignore]
fn bench_flat_1k_rows() {
    bench_frames("1,000 plain rows", |_| flat_rows_view(1000));
}

#[test]
#[ignore]
fn bench_flat_10k_rows() {
    bench_frames("10,000 plain rows", |_| flat_rows_view(10_000));
}

#[test]
#[ignore]
fn bench_deep_tree() {
    bench_frames("tree, depth 8, fan-out 3 (13k nodes)", |_| deep_view(8, 3));
}

#[test]
#[ignore]
fn bench_element_size() {
    println!(
        "size_of Element = {} bytes, StyleRefinement = {} bytes",
        std::mem::size_of::<Element<String>>(),
        std::mem::size_of::<gui_style::StyleRefinement>()
    );
}

/// Splits the cost of a frame: constructing the `Element` tree alone, with no UI or layout.
#[test]
#[ignore]
fn bench_build_only_deep_tree() {
    let n = 20;
    let t = Instant::now();
    for _ in 0..n {
        std::hint::black_box(deep_view(8, 3));
    }
    println!(
        "tree, depth 8, fan-out 3: {:.3} ms to construct the elements alone",
        t.elapsed().as_secs_f64() * 1000.0 / n as f64
    );
}

#[test]
#[ignore]
fn bench_variable_height_list_100k() {
    bench_frames("virtual list, 100,000 rows of varying height", |_| {
        root().child(
            crate::virtual_list(100_000, 28.0, |i| {
                div().id(i).bg(red()).child(text(format!("{i}")))
            })
            .row_heights(|i| 20.0 + (i % 5) as f32 * 8.0)
            .w(px(400.0))
            .h(px(600.0)),
        )
    });
}

// ---------------------------------------------------------------- shortcuts

fn typing_view(_: &Probe) -> Element<String> {
    root()
        .child(
            div()
                .w(px(100.0))
                .h(px(30.0))
                .name("search")
                .on_char(|c| Some(format!("char:{c}"))),
        )
        .child(
            div()
                .w(px(100.0))
                .h(px(30.0))
                .name("btn")
                .on_click("pressed".to_string()),
        )
        .child(
            div()
                .w(px(100.0))
                .h(px(30.0))
                .hotkey("f2")
                .on_click("f2".to_string()),
        )
}

fn typing_keys() -> Keymap<String> {
    Keymap::new()
        .bind("/", Action::focus("search"))
        .bind("alt+right", Action::msg("next".to_string()))
        .bind("ctrl+b", Action::press("btn"))
        .bind("a", Action::msg("plain-a".to_string()))
        .bind("esc", Action::msg("esc".to_string()))
        .typing()
        .bind("alt+left", Action::msg("prev".to_string()))
        .bind("alt+up", Action::msg("up".to_string()))
        .repeat()
}

fn alt() -> Modifiers {
    Modifiers {
        alt: true,
        ..NO_MODS
    }
}

fn ctrl() -> Modifiers {
    Modifiers {
        ctrl: true,
        ..NO_MODS
    }
}

#[test]
fn a_shortcut_focuses_a_named_field_and_the_slash_is_not_typed() {
    let mut h = H::with_keys(typing_view, typing_keys);
    h.send(Event::Char('x')); // nothing focused: goes nowhere
    assert!(h.log().is_empty());
    h.key(Key::Char('/'));
    h.send(Event::Char('/')); // the character that goes with the shortcut
    assert!(h.log().is_empty(), "{:?}", h.log());
    h.send(Event::Char('q'));
    assert_eq!(h.log(), ["char:q"]);
}

#[test]
fn plain_shortcuts_stay_quiet_while_typing() {
    let mut h = H::with_keys(typing_view, typing_keys);
    h.key(Key::Char('/'));
    h.key(Key::Char('a')); // bound to plain-a, but the field has focus
    h.send(Event::Char('a'));
    assert_eq!(h.log(), ["char:a"]);
    h.key(Key::Char('/')); // not a shortcut now: typed
    h.send(Event::Char('/'));
    assert_eq!(h.log(), ["char:a", "char:/"]);
    h.key(Key::Escape); // typing() still fires
    assert_eq!(h.log().last(), Some(&"esc"));
}

#[test]
fn plain_shortcuts_fire_outside_a_text_field() {
    let mut h = H::with_keys(typing_view, typing_keys);
    h.key(Key::Char('a'));
    assert_eq!(h.log(), ["plain-a"]);
}

#[test]
fn modified_shortcuts_work_in_a_field_and_alt_arrows_reach_the_ui() {
    let mut h = H::with_keys(typing_view, typing_keys);
    h.key(Key::Char('/'));
    h.key_mods(Key::Right, alt());
    h.key_mods(Key::Left, alt());
    assert_eq!(h.log(), ["next", "prev"]);
}

#[test]
fn a_shortcut_presses_a_named_element() {
    let mut h = H::with_keys(typing_view, typing_keys);
    h.key_mods(Key::Char('b'), ctrl());
    assert_eq!(h.log(), ["pressed"]);
}

#[test]
fn an_element_hotkey_clicks_the_element() {
    let mut h = H::with_keys(typing_view, typing_keys);
    h.key(Key::F(2));
    assert_eq!(h.log(), ["f2"]);
}

#[test]
fn held_keys_repeat_only_for_repeating_binds() {
    let mut h = H::with_keys(typing_view, typing_keys);
    let rep = |key, mods| {
        Event::KeyDown(KeyEvent {
            key,
            mods,
            repeat: true,
        })
    };
    h.send(rep(Key::Right, alt())); // bind: not repeated
    h.send(rep(Key::Up, alt())); // repeat(): fires
    assert_eq!(h.log(), ["up"]);
}

#[test]
fn an_unbound_key_still_does_its_default() {
    let mut h = H::with_keys(typing_view, typing_keys);
    h.key(Key::Tab); // focus moves
    h.send(Event::Char('z'));
    assert_eq!(h.log(), ["char:z"]);
}

// ---- grid cursor

fn grid_active(p: &Probe) -> Option<usize> {
    p.log
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix("active:")?.parse().ok())
}

fn grid_view(p: &Probe) -> Element<String> {
    root()
        .child(
            div()
                .w(px(100.0))
                .h(px(20.0))
                .name("search")
                .on_char(|c| Some(format!("char:{c}"))),
        )
        .child(
            crate::virtual_grid(100, 30.0, 20.0, |i| {
                div().bg(red()).child(text(format!("{i}")))
            })
            .name("grid")
            .focusable()
            .flex_1()
            .active_cell(grid_active(p))
            .on_cell_active(|i| format!("active:{i}"))
            .on_cell_activate(|i| format!("go:{i}")),
        )
}

fn grid_keys() -> Keymap<String> {
    Keymap::new()
        .bind("g", Action::focus("grid"))
        .bind("down", Action::nav("grid", Nav::Down))
        .typing()
        .repeat()
        .bind("enter", Action::press("grid"))
}

fn grid_h() -> H {
    let mut h = H::with_keys(grid_view, grid_keys);
    h.key(Key::Char('g')); // focus the grid
    h
}

#[test]
fn arrow_keys_move_the_grid_cursor_and_enter_activates_it() {
    let mut h = grid_h();
    h.key(Key::Right); // first key: the cursor appears on cell 0
    assert_eq!(h.log(), ["active:0"]);
    h.key(Key::Right);
    h.key(Key::Down); // 200 px wide / 30 px cells = 6 columns
    assert_eq!(h.log().last(), Some(&"active:7"));
    h.key(Key::Left);
    assert_eq!(h.log().last(), Some(&"active:6"));
    h.key(Key::Enter);
    assert_eq!(h.log().last(), Some(&"go:6"));
    h.key(Key::End);
    assert_eq!(h.log().last(), Some(&"active:99"));
    h.key(Key::Home);
    assert_eq!(h.log().last(), Some(&"active:0"));
}

#[test]
fn quick_key_repeats_do_not_lose_steps() {
    let mut h = grid_h();
    h.key(Key::Right);
    // three presses before the next frame: the app has not handed the new cursor back yet
    let now = h.now();
    for _ in 0..3 {
        h.ui.event_at(
            Event::KeyDown(KeyEvent {
                key: Key::Right,
                mods: NO_MODS,
                repeat: true,
            }),
            now,
        );
    }
    assert_eq!(h.log().last(), Some(&"active:3"));
}

#[test]
fn the_grid_cursor_scrolls_into_view() {
    let mut h = grid_h();
    h.key(Key::Right);
    h.settle();
    let top = |h: &H| h.ui.scroll.values().map(|s| s.target.1).fold(0.0, f32::max);
    assert_eq!(top(&h), 0.0);
    h.key(Key::End); // the last cell: far below the window
    h.settle();
    assert!(top(&h) > 100.0, "scrolled to {}", top(&h));
    h.key(Key::Home);
    h.settle();
    assert_eq!(top(&h), 0.0);
}

#[test]
fn a_keymap_can_drive_the_grid_from_the_search_box() {
    let mut h = grid_h();
    h.key(Key::Tab); // focus moves on (grid -> search wraps around the two stops)
    h.send(Event::Char('k'));
    assert_eq!(h.log().last(), Some(&"char:k"), "search should have focus");
    h.key(Key::Down); // typing(): moves the grid cursor, focus stays
    h.send(Event::Char('m'));
    assert_eq!(h.log(), ["char:k", "active:0", "char:m"]);
}

#[test]
fn enter_through_the_keymap_activates_the_cursor_cell() {
    let mut h = H::with_keys(grid_view, || {
        Keymap::new().bind("enter", Action::press("grid")).typing()
    });
    h.key(Key::Tab); // search box
    h.key(Key::Tab); // grid
    h.key(Key::Right); // the cursor appears on cell 0
    h.key(Key::Enter);
    assert!(
        h.log().iter().any(|l| l.starts_with("go:")),
        "{:?}",
        h.log()
    );
}

#[test]
fn text_takes_the_color_of_the_nearest_ancestor_that_set_one() {
    fn v(_: &Probe) -> Element<String> {
        div()
            .w(px(100.0))
            .h(px(50.0))
            .text_color(Color::hex(0xff0000))
            .child(text("x"))
    }
    let mut h = H::new(v);
    let now = h.now();
    let f = h.ui.paint(100.0, 50.0, &mut Fixed, now);
    let c = f.cmds.iter().find_map(|c| match c {
        DrawCmd::Text { color, .. } => Some(*color),
        _ => None,
    });
    assert_eq!(c, Some(Color::hex(0xff0000)));
}

#[test]
fn a_text_color_of_its_own_beats_the_inherited_one() {
    fn v(_: &Probe) -> Element<String> {
        div()
            .w(px(100.0))
            .h(px(50.0))
            .text_color(Color::hex(0xff0000))
            .child(div().text_color(Color::hex(0x00ff00)).child(text("a")))
            .child(text("b").text_color(Color::hex(0x0000ff)))
    }
    let mut h = H::new(v);
    let now = h.now();
    let f = h.ui.paint(100.0, 50.0, &mut Fixed, now);
    let colors: Vec<_> = f
        .cmds
        .iter()
        .filter_map(|c| match c {
            DrawCmd::Text { text, color, .. } => Some((text.clone(), *color)),
            _ => None,
        })
        .collect();
    assert_eq!(
        colors,
        [
            ("a".to_string(), Color::hex(0x00ff00)),
            ("b".to_string(), Color::hex(0x0000ff))
        ]
    );
}

fn hover_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w(px(100.0))
            .h(px(40.0))
            .on_mouse_enter("enter parent".to_string())
            .on_mouse_leave("leave parent".to_string())
            .child(
                div()
                    .w(px(50.0))
                    .h(px(40.0))
                    .on_mouse_enter("enter a".to_string())
                    .on_mouse_leave("leave a".to_string())
                    .on_mouse_move(|e| Some(format!("move a {:.0}", e.local.x))),
            )
            .child(
                div()
                    .w(px(50.0))
                    .h(px(40.0))
                    .on_mouse_enter("enter b".to_string()),
            ),
    )
}

#[test]
fn mouse_enter_and_leave_follow_the_hovered_path() {
    let mut h = H::new(hover_view);
    h.mv(10.0, 10.0);
    h.mv(20.0, 10.0);
    h.mv(70.0, 10.0); // a sibling: the parent stays entered
    h.mv(300.0, 10.0);
    assert_eq!(
        h.log(),
        [
            "enter parent",
            "enter a",
            "move a 10",
            "move a 20",
            "leave a",
            "enter b",
            "leave parent"
        ]
    );
}

fn vis_view(_: &Probe) -> Element<String> {
    use gui_style::Visibility::*;
    root()
        .child(
            div()
                .w(px(50.0))
                .h(px(20.0))
                .visibility(Invisible)
                .on_click("a".to_string()),
        )
        .child(
            div()
                .w(px(50.0))
                .h(px(20.0))
                .visibility(Hidden)
                .on_click("b".to_string()),
        )
        .child(div().w(px(50.0)).h(px(20.0)).on_click("c".to_string()))
}

#[test]
fn hidden_and_invisible_get_no_events_and_hidden_takes_no_space() {
    let mut h = H::new(vis_view);
    h.down(10.0, 10.0); // the invisible one keeps its space but ignores the pointer
    h.up(10.0, 10.0);
    h.down(10.0, 30.0); // the hidden one has no space: the visible one is right below
    h.up(10.0, 30.0);
    assert_eq!(h.log(), ["c"]);
}

fn tip_view(_: &Probe) -> Element<String> {
    root().child(div().w(px(50.0)).h(px(20.0)).tooltip("hello tip"))
}

fn has_tip(h: &mut H) -> bool {
    let mut seen = false;
    for _ in 0..12 {
        // the bubble fades in
        h.ms += 16;
        let now = h.now();
        let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
        seen |= format!("{:?}", f.cmds).contains("hello tip");
    }
    seen
}

#[test]
fn tooltip_appears_after_the_delay_and_goes_with_the_pointer() {
    let mut h = H::new(tip_view);
    h.mv(10.0, 10.0);
    h.ms += 450;
    assert!(has_tip(&mut h));
    h.mv(150.0, 150.0);
    h.settle();
    assert!(!has_tip(&mut h));
}

fn tall(_: &Probe) -> Element<String> {
    root().child(
        div()
            .id("sc")
            .w(px(100.0))
            .h(px(100.0))
            .overflow_y_scroll()
            .scrollbar_track_click(true)
            .child(
                div()
                    .w(px(80.0))
                    .h(px(1000.0))
                    .on_click("inner".to_string()),
            ),
    )
}

#[test]
fn clicking_the_scrollbar_track_pages_toward_the_pointer() {
    let mut h = H::new(tall);
    // the thumb sits at the top; a press lower down on the right edge pages down
    h.down(97.0, 90.0);
    h.up(97.0, 90.0);
    h.settle();
    // paged by about a view (60 px): the content's top is no longer under y = 10
    assert!(h.log().is_empty(), "paging does not click the content");
    h.down(10.0, 10.0);
    h.up(10.0, 10.0);
    assert_eq!(h.log(), ["inner"]);
    let before = h.log().len();
    // a press at the top of the track pages back up
    h.down(97.0, 2.0);
    h.up(97.0, 2.0);
    h.settle();
    assert_eq!(h.log().len(), before, "paging does not click the content");
}

fn edge_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w(px(100.0))
            .h(px(100.0))
            .overflow_y_scroll()
            .scroll_edge(Color::WHITE, 20.0)
            .child(div().w(px(80.0)).h(px(1000.0))),
    )
}

#[test]
fn scroll_edge_fades_only_where_content_is_scrolled_under() {
    let count = |h: &mut H| {
        h.ms += 16;
        let now = h.now();
        let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
        f.cmds
            .iter()
            .filter(|c| matches!(c, DrawCmd::Gradient { .. }))
            .count()
    };
    let mut h = H::new(edge_view);
    assert_eq!(count(&mut h), 1, "at the top: only the bottom edge fades");
    for _ in 0..3 {
        h.send(Event::Wheel {
            pos: Point { x: 10.0, y: 10.0 },
            dx: 0.0,
            dy: -1.0,
        });
    }
    h.settle();
    assert_eq!(count(&mut h), 2, "in the middle: both edges");
}

thread_local! {
    static IDS: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[test]
fn widget_ids_differ_in_a_loop_and_survive_rebuilds() {
    fn build(_: &Probe) -> Element<String> {
        div().children((0..3).map(|_| {
            div().with_component(|cx| {
                IDS.with(|v| v.borrow_mut().push(cx.id()));
                div()
            })
        }))
    }
    let mut h = H::new(build);
    let first: Vec<u64> = IDS.with(|v| v.borrow().clone());
    assert_eq!(first.len(), 3);
    assert!(first[0] != first[1] && first[1] != first[2] && first[0] != first[2]);
    IDS.with(|v| v.borrow_mut().clear());
    h.ui.invalidate();
    h.frame();
    let second: Vec<u64> = IDS.with(|v| v.borrow().clone());
    assert_eq!(&second[second.len() - 3..], &first[..]);
}

fn effect_view(_: &Probe) -> Element<String> {
    div()
        .w(px(100.0))
        .h(px(50.0))
        .child(div().w(px(100.0)).h(px(50.0)).effect("fx-test"))
        .child(
            div()
                .w(px(10.0))
                .h(px(10.0))
                .effect(gui_core::fx::Effect::new("fx-still").still()),
        )
}

fn effects(h: &mut H) -> Vec<(String, f32)> {
    cmds_of(h)
        .into_iter()
        .filter_map(|c| match c {
            DrawCmd::Effect { rect, effect, .. } => Some((effect.name.to_string(), rect.w)),
            _ => None,
        })
        .collect()
}

#[test]
fn an_element_effect_becomes_a_draw_command_over_its_box() {
    let mut h = H::new(effect_view);
    let e = effects(&mut h);
    assert!(e.contains(&("fx-test".to_string(), 100.0)));
    assert!(e.contains(&("fx-still".to_string(), 10.0)));
}

#[test]
fn reduce_motion_drops_live_effects_but_keeps_still_ones() {
    let mut a = gui_core::accessibility();
    let old = a;
    a.reduce_motion = true;
    gui_core::set_accessibility(a);
    let mut h = H::new(effect_view);
    let e = effects(&mut h);
    gui_core::set_accessibility(old);
    assert!(e.iter().all(|(n, _)| n != "fx-test"), "live effect dropped");
    assert!(e.iter().any(|(n, _)| n == "fx-still"), "still effect kept");
}

#[test]
fn the_window_wide_effect_is_last() {
    gui_core::fx::set_screen(Some(gui_core::fx::Effect::new("fx-screen")));
    let mut h = H::new(effect_view);
    let cmds = cmds_of(&mut h);
    gui_core::fx::set_screen(None);
    match cmds.last() {
        Some(DrawCmd::Effect { rect, effect, .. }) => {
            assert_eq!(effect.name.as_ref(), "fx-screen");
            assert_eq!((rect.w, rect.h), (200.0, 200.0));
        }
        other => panic!("last command was {other:?}"),
    }
}

fn click_fx_view(_: &Probe) -> Element<String> {
    div()
        .w(px(100.0))
        .h(px(50.0))
        .effect_on_click(gui_core::fx::Effect::new("fx-click"))
}

fn once_fx_view(_: &Probe) -> Element<String> {
    div()
        .w(px(100.0))
        .h(px(50.0))
        .effect(gui_core::fx::Effect::new("fx-once").duration_ms(100.0))
}

fn elapsed_of(h: &mut H, name: &str) -> Option<Option<f32>> {
    cmds_of(h).into_iter().find_map(|c| match c {
        DrawCmd::Effect {
            effect, elapsed_ms, ..
        } if &*effect.name == name => Some(elapsed_ms),
        _ => None,
    })
}

#[test]
fn a_click_effect_plays_for_its_duration_and_ends() {
    let mut h = H::new(click_fx_view);
    assert_eq!(elapsed_of(&mut h, "fx-click"), None, "idle before a click");
    h.click(10.0, 10.0);
    h.ms += 120;
    let mid = elapsed_of(&mut h, "fx-click")
        .expect("playing")
        .expect("timed");
    assert!((100.0..140.0).contains(&mid), "elapsed {mid}");
    h.ms += 400; // past the default 300 ms
    assert_eq!(elapsed_of(&mut h, "fx-click"), None);
    // and again on the next click
    h.click(10.0, 10.0);
    assert!(elapsed_of(&mut h, "fx-click").is_some());
}

#[test]
fn a_timed_effect_plays_once_after_the_element_appears() {
    let mut h = H::new(once_fx_view);
    assert!(elapsed_of(&mut h, "fx-once").is_some());
    h.ms += 150;
    assert_eq!(elapsed_of(&mut h, "fx-once"), None);
    h.ms += 150;
    assert_eq!(elapsed_of(&mut h, "fx-once"), None, "does not restart");
}

#[test]
fn reduce_motion_skips_timed_effects() {
    let mut a = gui_core::accessibility();
    let old = a;
    a.reduce_motion = true;
    gui_core::set_accessibility(a);
    let mut h = H::new(once_fx_view);
    let e = elapsed_of(&mut h, "fx-once");
    gui_core::set_accessibility(old);
    assert_eq!(e, None);
}

// ---- shortcut priority: top-most layer > focus > everything else

fn prio_view(p: &Probe) -> Element<String> {
    root()
        .overlay_if(is_dialog_open(p), || {
            Overlay::new(
                div().w(px(80.0)).h(px(60.0)).child(
                    div()
                        .w(px(80.0))
                        .h(px(20.0))
                        .hotkey("f3")
                        .on_click("dialog-f3".to_string()),
                ),
                Placement::Center,
            )
            .modal()
        })
        .child(div().w(px(100.0)).h(px(30.0)).on_click("open".to_string()))
        .child(
            div()
                .w(px(100.0))
                .h(px(20.0))
                .hotkey("f3")
                .on_click("page-f3".to_string()),
        )
        .child(
            div()
                .w(px(100.0))
                .h(px(20.0))
                .hotkey("f4")
                .on_click("page-f4".to_string()),
        )
        .child(
            div()
                .w(px(100.0))
                .h(px(20.0))
                .hotkey("f7")
                .on_click("first-f7".to_string()),
        )
        .child(
            div()
                .w(px(100.0))
                .h(px(20.0))
                .hotkey("f7")
                .on_click("second-f7".to_string()),
        )
}

fn prio_keys() -> Keymap<String> {
    Keymap::new()
        .bind("f5", Action::msg("app-f5".to_string()))
        .bind("f6", Action::msg("app-f6".to_string()))
        .global()
}

#[test]
fn a_dialog_shuts_out_the_page_shortcuts() {
    let mut h = H::with_keys(prio_view, prio_keys);
    h.key(Key::F(3));
    h.key(Key::F(4));
    h.key(Key::F(5));
    assert_eq!(h.log(), ["page-f3", "page-f4", "app-f5"]);
    h.click(10.0, 10.0); // open the modal dialog
    h.key(Key::F(3)); // the dialog's own wins over the page's
    h.key(Key::F(4)); // the page's: shut out
    h.key(Key::F(5)); // the keymap: shut out
    h.key(Key::F(6)); // a global bind still fires
    assert_eq!(
        h.log()[3..],
        ["open", "dialog-f3", "app-f6"],
        "{:?}",
        h.log()
    );
}

#[test]
fn the_focused_element_beats_the_rest_of_the_page() {
    let mut h = H::with_keys(prio_view, prio_keys);
    h.key(Key::F(7)); // nothing focused: tree order
    assert_eq!(h.log(), ["first-f7"]);
    for _ in 0..5 {
        h.key(Key::Tab); // open, f3, f4, first, second
    }
    h.key(Key::F(7));
    assert_eq!(h.log().last().copied(), Some("second-f7"), "{:?}", h.log());
}

#[test]
fn view_cx_reports_focus_by_name() {
    let cx = ViewCx {
        width: 1.0,
        height: 1.0,
        maximized: false,
        focused: Some("search".into()),
    };
    assert!(cx.has_focus("search") && !cx.has_focus("grid"));
}

// ---- modifiers pressed or released in the middle of a drag

fn shift_drag_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w(px(100.0))
            .h(px(30.0))
            .on_pointer_down(|e| Some(format!("down shift={}", e.mods.shift)))
            .on_pointer_drag(|e| Some(format!("drag shift={}", e.mods.shift))),
    )
}

#[test]
fn shift_pressed_or_released_mid_drag_reaches_the_drag_handler_at_once() {
    let shift = Modifiers {
        shift: true,
        ..NO_MODS
    };
    let mut h = H::new(shift_drag_view);
    h.down(10.0, 10.0);
    h.mv(20.0, 10.0);
    // Shift goes down without the mouse moving
    h.send(Event::KeyDown(KeyEvent {
        key: Key::Other(0x10),
        mods: shift,
        repeat: false,
    }));
    // ...and up again
    h.send(Event::KeyUp(KeyEvent {
        key: Key::Other(0x10),
        mods: NO_MODS,
        repeat: false,
    }));
    assert_eq!(
        h.log(),
        [
            "down shift=false",
            "drag shift=false",
            "drag shift=true",
            "drag shift=false"
        ]
    );
    // later mouse moves keep the latest modifiers
    h.send(Event::KeyDown(KeyEvent {
        key: Key::Other(0x10),
        mods: shift,
        repeat: false,
    }));
    h.mv(30.0, 10.0);
    assert_eq!(h.log().last().copied(), Some("drag shift=true"));
}

// ---- line_clamp / truncate

fn clamp_in(el: Element<String>) -> Element<String> {
    root().child(div().w(px(100.0)).flex_col().child(el).child(text("next")))
}

fn run(v: fn(&Probe) -> Element<String>) -> Vec<(String, f32)> {
    texts(&mut probe(v), 300.0, 300.0, 0, Instant::now())
}

#[test]
fn truncate_cuts_one_line_with_an_ellipsis() {
    let out = run(|_| clamp_in(text("the quick brown fox").truncate()));
    assert_eq!(lines_of(&out), ["the quick\u{2026}", "next"], "{out:?}");
    assert_eq!(out[1].1, 20.0, "one line high");
}

#[test]
fn truncate_leaves_a_short_text_alone() {
    let out = run(|_| clamp_in(text("short").truncate()));
    assert_eq!(lines_of(&out), ["short", "next"]);
}

#[test]
fn line_clamp_keeps_n_lines_and_ends_the_last_with_an_ellipsis() {
    let out = run(|_| clamp_in(text("aaaa bbbb cccc dddd eeee").line_clamp(2)));
    assert_eq!(
        lines_of(&out),
        ["aaaa bbbb", "cccc dddd\u{2026}", "next"],
        "{out:?}"
    );
    assert_eq!(out[2].1, 40.0, "two lines high");
}

#[test]
fn line_clamp_that_fits_changes_nothing() {
    let out = run(|_| clamp_in(text("aaaa bbbb cccc dddd").line_clamp(3)));
    assert_eq!(lines_of(&out), ["aaaa bbbb", "cccc dddd", "next"]);
}

// ---- style(|s| ..) and when(..)

#[test]
fn style_closure_and_when_set_styles_in_one_go() {
    use gui_style::Styled as _;
    let on = div::<String>().bg(Color::BLACK).style(|s| match 1 {
        1 => s.bg(Color::WHITE).p(2.0),
        _ => s,
    });
    assert_eq!(
        on.style.bg,
        Some(Color::WHITE),
        "the closure's bg wins over the earlier one"
    );
    assert_eq!(on.style.padding[0], Some(8.0));
    let off = div::<String>().bg(Color::BLACK).style(|s| s);
    assert_eq!(
        off.style.bg,
        Some(Color::BLACK),
        "an empty style changes nothing"
    );
    let w = div::<String>().when(false, |d| d.bg(Color::WHITE));
    assert_eq!(w.style.bg, None);
    let w = div::<String>().when(true, |d| d.bg(Color::WHITE));
    assert_eq!(w.style.bg, Some(Color::WHITE));
}

// ---- effect_on_change

fn change_view(p: &Probe) -> Element<String> {
    root()
        .child(div().w(px(50.0)).h(px(20.0)).on_click("tab".to_string()))
        .child(div().w(px(100.0)).h(px(40.0)).effect_on_change(
            p.log.len(),
            gui_core::fx::Effect::new("x").duration_ms(500.0),
        ))
}

fn effects_now(h: &mut H) -> usize {
    let now = h.now();
    let f = h.ui.paint(200.0, 200.0, &mut Fixed, now);
    f.cmds
        .iter()
        .filter(|c| matches!(c, DrawCmd::Effect { .. }))
        .count()
}

#[test]
fn effect_on_change_plays_when_the_value_changes_and_not_at_first() {
    let mut h = H::new(change_view);
    assert_eq!(effects_now(&mut h), 0, "an initial value does not play");
    h.ms += 100;
    assert_eq!(effects_now(&mut h), 0);
    h.click(10.0, 10.0); // the log grows: the watched value changes
    assert_eq!(h.log(), ["tab"]);
    assert_eq!(effects_now(&mut h), 1, "plays after the change");
    h.ms += 300;
    assert_eq!(effects_now(&mut h), 1, "still within 500 ms");
    h.ms += 400;
    assert_eq!(effects_now(&mut h), 0, "and ends");
    h.click(10.0, 10.0);
    assert_eq!(effects_now(&mut h), 1, "plays again on the next change");
}

// ---- modifiers at click time

fn mods_view(_: &Probe) -> Element<String> {
    root().child(div().w(px(50.0)).h(px(20.0)).on_click_with(|| {
        let m = gui_core::modifiers();
        format!("ctrl={} shift={}", m.ctrl, m.shift)
    }))
}

#[test]
fn a_click_knows_which_modifiers_were_held_and_gui_modifiers_follows_key_events() {
    let ctrl = Modifiers {
        ctrl: true,
        ..NO_MODS
    };
    let mut h = H::new(mods_view);
    h.click(10.0, 10.0);
    h.send(Event::MouseDown {
        pos: Point { x: 10.0, y: 10.0 },
        button: MouseButton::Left,
        mods: ctrl,
    });
    h.send(Event::MouseUp {
        pos: Point { x: 10.0, y: 10.0 },
        button: MouseButton::Left,
        mods: ctrl,
    });
    assert_eq!(h.log(), ["ctrl=false shift=false", "ctrl=true shift=false"]);
    h.send(Event::KeyDown(KeyEvent {
        key: Key::Other(0x10),
        mods: Modifiers {
            shift: true,
            ..NO_MODS
        },
        repeat: false,
    }));
    assert!(gui_core::modifiers().shift && !gui_core::modifiers().ctrl);
    h.send(Event::KeyUp(KeyEvent {
        key: Key::Other(0x10),
        mods: NO_MODS,
        repeat: false,
    }));
    assert_eq!(gui_core::modifiers(), NO_MODS);
}

// ------------------------------------------- virtual lists: heights, focus, overlays in cells

fn row_height(i: usize) -> f32 {
    if i % 2 == 0 { 20.0 } else { 40.0 }
}

fn vheights_view(_: &Probe) -> Element<String> {
    root().child(
        crate::virtual_list(1000, 28.0, |i| {
            BUILT.with(|b| b.borrow_mut().push(i));
            div()
                .bg(red())
                .on_pointer_down(move |_| Some(format!("row {i}")))
        })
        .row_heights(row_height)
        .w(px(100.0))
        .h(px(100.0)),
    )
}

#[test]
fn rows_of_different_heights_stack_at_their_own_offsets() {
    built();
    let mut h = H::new(vheights_view);
    let ys = drawn_rows(&mut h);
    // 20, 40, 20, 40 ...: tops at 0, 20, 60, 80, 120
    assert_eq!(&ys[..4], &[0.0, 20.0, 60.0, 80.0], "{ys:?}");
    // only rows that reach the 100 px window (plus overscan) are built
    let b = built();
    assert!(b.contains(&3) && !b.contains(&50), "{b:?}");
    h.down(10.0, 30.0); // inside the 40 px row 1
    h.down(10.0, 70.0); // inside row 2 (60..80)
    assert_eq!(h.log(), ["row 1", "row 2"]);
}

#[test]
fn a_variable_list_is_as_tall_as_all_its_rows() {
    let mut h = H::new(vheights_view);
    for _ in 0..800 {
        h.send(Event::Wheel {
            pos: Point { x: 10.0, y: 10.0 },
            dx: 0.0,
            dy: -10.0,
        });
    }
    h.settle();
    // 500 rows of 20 + 500 of 40 = 30000 px
    let max = h.ui.scroll.values().map(|s| s.target.1).fold(0.0, f32::max);
    assert!((max - 29_900.0).abs() < 1.0, "{max}");
}

fn focus_cells_view(p: &Probe) -> Element<String> {
    let _ = p;
    root().child(
        crate::virtual_list(50, 20.0, |i| {
            div().bg(red()).focusable().name(format!("c{i}"))
        })
        .on_cell_active(|i| format!("active:{i}"))
        .w(px(100.0))
        .h(px(100.0)),
    )
}

#[test]
fn the_cursor_follows_the_focus_into_a_cell() {
    let mut h = H::new(focus_cells_view);
    h.key(Key::Tab);
    assert_eq!(h.log(), ["active:0"]);
    h.key(Key::Tab);
    let l = h.log();
    assert_eq!(
        l.last(),
        Some(&"active:1"),
        "{l:?} focus {:?}",
        h.ui.focused
    );
}

fn cell_overlay_view(p: &Probe) -> Element<String> {
    let open = is_dialog_open(p);
    root().child(
        crate::virtual_list(50, 20.0, move |i| {
            let c = div().bg(red()).on_click(if i == 1 {
                "open".to_string()
            } else {
                "x".to_string()
            });
            if i == 1 && open {
                c.overlay(Overlay::new(
                    div().w(px(30.0)).h(px(30.0)).on_click("inner".to_string()),
                    Placement::Center,
                ))
            } else {
                c
            }
        })
        .w(px(100.0))
        .h(px(100.0)),
    )
}

#[test]
fn a_cell_can_open_an_overlay() {
    let mut h = H::new(cell_overlay_view);
    assert_eq!(h.ui.root.as_ref().unwrap().overlays.len(), 0);
    h.click(10.0, 30.0); // row 1: opens its overlay
    h.settle();
    assert_eq!(
        h.ui.root.as_ref().unwrap().overlays.len(),
        1,
        "{:?}",
        h.log()
    );
    h.click(100.0, 100.0); // the overlay is centered in the cell: its own click answers
    assert_eq!(h.log().last(), Some(&"inner"));
}

thread_local! {
    static DIRS: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[test]
fn cell_builders_see_which_way_the_list_scrolls() {
    DIRS.with(|d| d.borrow_mut().clear());
    let mut h = H::new(|_| {
        root().child(
            crate::virtual_list(1000, 20.0, |_| {
                DIRS.with(|d| d.borrow_mut().push(crate::scroll_direction()));
                div().bg(red())
            })
            .w(px(100.0))
            .h(px(100.0)),
        )
    });
    let wheel = |h: &mut H, dy: f32| {
        h.send(Event::Wheel {
            pos: Point { x: 10.0, y: 10.0 },
            dx: 0.0,
            dy,
        });
        h.settle();
    };
    DIRS.with(|d| d.borrow_mut().clear());
    wheel(&mut h, -3.0); // down
    let down = DIRS.with(|d| std::mem::take(&mut *d.borrow_mut()));
    assert!(
        !down.is_empty() && down.iter().all(|&d| d == 1.0),
        "{down:?}"
    );
    wheel(&mut h, 3.0); // back up
    wheel(&mut h, 3.0);
    let up = DIRS.with(|d| d.borrow().clone());
    assert!(up.contains(&-1.0), "{up:?}");
}

fn typing_dialog_view(p: &Probe) -> Element<String> {
    root()
        .overlay_if(is_dialog_open(p), || {
            Overlay::new(
                div().w(px(80.0)).h(px(60.0)).child(
                    div()
                        .w(px(80.0))
                        .h(px(20.0))
                        .focusable()
                        .on_char(|_| None)
                        .name("field"),
                ),
                Placement::Center,
            )
            .modal()
            .on_dismiss("close".to_string())
        })
        .child(div().w(px(100.0)).h(px(30.0)).on_click("open".to_string()))
}

#[test]
fn esc_closes_a_dialog_while_a_field_in_it_has_the_focus() {
    let mut h = H::new(typing_dialog_view);
    h.click(10.0, 10.0); // open
    h.ui.focus_named("field");
    h.key(Key::Escape);
    assert_eq!(h.log().last(), Some(&"close"), "{:?}", h.log());
}

#[test]
fn a_global_typing_bind_fires_in_a_dialog_with_a_field() {
    let mut h = H::with_keys(typing_dialog_view, || {
        Keymap::new()
            .bind("esc", Action::msg("esc".to_string()))
            .typing()
            .global()
    });
    h.click(10.0, 10.0);
    h.ui.focus_named("field");
    h.key(Key::Escape);
    assert_eq!(h.log().last(), Some(&"esc"), "{:?}", h.log());
}

#[test]
fn a_plain_typing_bind_is_silent_behind_a_modal_dialog() {
    let mut h = H::with_keys(typing_dialog_view, || {
        Keymap::new()
            .bind("esc", Action::msg("esc".to_string()))
            .typing()
    });
    h.click(10.0, 10.0);
    h.ui.focus_named("field");
    h.key(Key::Escape);
    assert!(!h.log().contains(&"esc"), "{:?}", h.log());
}

#[test]
fn the_last_effect_call_wins_with_its_own_trigger() {
    let e: Element<String> = div()
        .effect_on_change(1, gui_core::fx::Effect::new("a"))
        .effect(gui_core::fx::Effect::new("b"));
    assert_eq!(e.effect.as_ref().map(|x| &*x.name), Some("b"));
    assert!(e.effect_change.is_none() && !e.effect_click);
    let e: Element<String> = div()
        .effect(gui_core::fx::Effect::new("b"))
        .effect_on_change(2, gui_core::fx::Effect::new("a"));
    assert!(e.effect_change.is_some());
}

#[test]
fn a_focused_field_gets_its_keys_before_typing_shortcuts() {
    fn view(_: &Probe) -> Element<String> {
        root().child(
            div()
                .w(px(100.0))
                .h(px(30.0))
                .name("f")
                .on_char(|c| Some(format!("char:{c}")))
                .on_key_down(|k| match k.key {
                    Key::Left => Some("field-left".to_string()),
                    Key::Enter => Some("field-enter".to_string()),
                    _ => None,
                }),
        )
    }
    fn keys() -> Keymap<String> {
        Keymap::new()
            .bind("/", Action::focus("f"))
            .bind("left", Action::msg("map-left".to_string()))
            .typing()
            .bind("enter", Action::msg("map-enter".to_string()))
            .typing()
            .bind("esc", Action::msg("map-esc".to_string()))
            .typing()
    }
    let mut h = H::with_keys(view, keys);
    h.key(Key::Char('/'));
    h.key(Key::Left); // the field uses it
    h.key(Key::Enter); // the field's, never the shortcut's
    h.key(Key::Escape); // the field does not use it: the shortcut runs
    assert_eq!(h.log(), ["field-left", "field-enter", "map-esc"]);
}

#[test]
fn enter_in_a_field_without_a_handler_does_not_reach_a_typing_shortcut() {
    let mut h = H::with_keys(typing_view, || {
        Keymap::new()
            .bind("/", Action::focus("search"))
            .bind("enter", Action::msg("map-enter".to_string()))
            .typing()
    });
    h.key(Key::Enter); // nothing focused: the shortcut runs
    assert_eq!(h.log(), ["map-enter"]);
    h.key(Key::Char('/'));
    h.key(Key::Enter);
    assert_eq!(h.log(), ["map-enter"]);
}

#[test]
fn virtual_list_with_hands_the_snapshot_to_every_row() {
    fn view(_: &Probe) -> Element<String> {
        let snap = std::rc::Rc::new(vec!["a".to_string(), "b".to_string(), "c".to_string()]);
        root().child(
            crate::virtual_list_with(snap, 3, 20.0, |s, i| {
                let label = s[i].clone();
                div()
                    .bg(red())
                    .on_pointer_down(move |_| Some(format!("row {label}")))
            })
            .w(px(100.0))
            .h(px(100.0)),
        )
    }
    let mut h = H::new(view);
    h.down(10.0, 30.0);
    assert_eq!(h.log(), ["row b"]);
}

#[test]
fn on_hover_reports_enter_and_leave_in_one_handler() {
    fn view(_: &Probe) -> Element<String> {
        root().child(
            div()
                .w(px(50.0))
                .h(px(50.0))
                .bg(red())
                .on_hover(|on| format!("hover {on}")),
        )
    }
    let mut h = H::new(view);
    h.mv(10.0, 10.0);
    h.mv(200.0, 200.0);
    assert_eq!(h.log(), ["hover true", "hover false"]);
}

fn covered_button(through: bool) -> Element<String> {
    root()
        .child(
            div()
                .w(px(50.0))
                .h(px(50.0))
                .bg(red())
                .on_click("below".to_string())
                .on_hover(|on| format!("hover {on}")),
        )
        .child(
            div()
                .absolute()
                .left(0.0)
                .top(0.0)
                .w(px(50.0))
                .h(px(50.0))
                .bg(red())
                .click_through(through),
        )
}

#[test]
fn a_click_through_overlay_lets_the_pointer_reach_what_is_below() {
    // a plain overlay covers the button: it neither clicks nor hovers
    let mut h = H::new(|_: &Probe| covered_button(false));
    h.mv(10.0, 10.0);
    h.click(10.0, 10.0);
    assert!(h.log().is_empty(), "{:?}", h.log());
    // click-through: the button underneath gets both
    let mut h = H::new(|_: &Probe| covered_button(true));
    h.mv(10.0, 10.0);
    h.click(10.0, 10.0);
    assert_eq!(h.log(), ["hover true", "below"]);
}

fn scaled_box(k: f32, origin: Option<(f32, f32)>) -> Element<String> {
    let b = div()
        .absolute()
        .right(0.0)
        .bottom(0.0)
        .w(px(100.0))
        .h(px(50.0))
        .bg(red())
        .scale(k);
    root().w(px(200.0)).h(px(200.0)).child(match origin {
        Some((x, y)) => b.scale_origin(x, y),
        None => b,
    })
}

#[test]
fn scale_holds_the_center_still_unless_given_an_origin() {
    let boxed = |k: f32, origin: Option<(f32, f32)>| {
        let mut h = H::new(match (k, origin) {
            (k, None) if k == 1.0 => |_: &Probe| scaled_box(1.0, None),
            (_, None) => |_: &Probe| scaled_box(0.5, None),
            _ => |_: &Probe| scaled_box(0.5, Some((1.0, 1.0))),
        });
        cmds_of(&mut h)
            .iter()
            .find_map(|c| match c {
                DrawCmd::Rect { rect, color, .. } if *color == red() => Some(*rect),
                _ => None,
            })
            .unwrap()
    };
    let full = boxed(1.0, None);
    let mid = boxed(0.5, None);
    let corner = boxed(0.5, Some((1.0, 1.0)));
    for r in [mid, corner] {
        assert_eq!((r.w, r.h), (full.w / 2.0, full.h / 2.0));
    }
    // default: the center stays where it was
    assert_eq!(
        (mid.x + mid.w / 2.0, mid.y + mid.h / 2.0),
        (full.x + full.w / 2.0, full.y + full.h / 2.0)
    );
    // origin (1, 1): the bottom-right corner stays
    assert_eq!(
        (corner.x + corner.w, corner.y + corner.h),
        (full.x + full.w, full.y + full.h)
    );
}

// ---------------------------------------------------------------- aux buttons, key realm

fn aux_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w(px(100.0))
            .h(px(100.0))
            .focusable()
            .on_aux_pointer(|e| {
                Some(format!(
                    "{:?}:{:?}:{:.0}",
                    e.button, e.phase, e.pointer.local.x
                ))
            }),
    )
}

impl H {
    fn button(&mut self, down: bool, button: MouseButton, x: f32, y: f32) {
        let pos = Point { x, y };
        self.send(if down {
            Event::MouseDown {
                pos,
                button,
                mods: NO_MODS,
            }
        } else {
            Event::MouseUp {
                pos,
                button,
                mods: NO_MODS,
            }
        });
    }
}

#[test]
fn middle_and_right_buttons_reach_on_aux_pointer_and_capture_the_drag() {
    let mut h = H::new(aux_view);
    h.button(true, MouseButton::Middle, 10.0, 10.0);
    h.mv(40.0, 20.0);
    // dragging outside the element still reaches it
    h.mv(300.0, 20.0);
    h.button(false, MouseButton::Middle, 300.0, 20.0);
    assert_eq!(
        h.log(),
        [
            "Middle:Down:10",
            "Middle:Drag:40",
            "Middle:Drag:300",
            "Middle:Up:300"
        ]
    );
    // the other button does nothing while one is held, and moves without a button are not drags
    h.mv(20.0, 20.0);
    assert_eq!(h.log().len(), 4);
}

fn realm_view(_: &Probe) -> Element<String> {
    root().child(
        div()
            .w(px(100.0))
            .h(px(100.0))
            .focusable()
            .own_keys()
            .on_key_down(|k| matches!(k.key, Key::Char('x')).then(|| "own x".to_string()))
            .on_char(|c| Some(format!("char {c}"))),
    )
}

fn realm_keys() -> Keymap<String> {
    Keymap::new()
        .bind("x", Action::msg("app x".to_string()))
        .bind("m", Action::msg("app m".to_string()))
}

#[test]
fn own_keys_keeps_every_key_from_the_app() {
    let mut h = H::with_keys(realm_view, realm_keys);
    // outside the realm the app's keymap works
    h.key(Key::Char('m'));
    assert_eq!(h.log(), ["app m"]);
    h.click(10.0, 10.0);
    h.key(Key::Char('x'));
    h.key(Key::Char('m'));
    // x went to the element, m went nowhere: not to the app either
    assert_eq!(h.log(), ["app m", "own x"]);
    h.send(Event::Char('q'));
    assert_eq!(h.log().last().copied(), Some("char q"));
}

thread_local! {
    /// Nodes whose key handler ran (in order), for the single-delivery test.
    static KEY_LOG: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn side_effect_key_view(_: &Probe) -> Element<String> {
    root()
        .on_key_down(|_| {
            KEY_LOG.with(|l| l.borrow_mut().push("root"));
            None
        })
        .child(
            div()
                .w(px(100.0))
                .h(px(100.0))
                .name("field")
                .focusable()
                .on_char(|_| None)
                .on_key_down(|_| {
                    KEY_LOG.with(|l| l.borrow_mut().push("field"));
                    None
                }),
        )
}

/// Regression: a focused element with an `on_char` handler (so `typing()` is true) used to
/// receive every key twice when its `on_key_down` returned `None` after doing its own work:
/// once in the typing branch and again in the bubble pass. Menus and other self-contained
/// views advance their cursor by two rows per arrow press because of that.
#[test]
fn a_focused_typing_element_sees_an_unhandled_key_once() {
    let mut h = H::new(side_effect_key_view);
    h.ui.focus_named("field");
    KEY_LOG.with(|l| l.borrow_mut().clear());
    h.key(Key::Down);
    assert_eq!(
        KEY_LOG.with(|l| std::mem::take(&mut *l.borrow_mut())),
        ["field", "root"],
        "the focused handler runs once, and unhandled keys still bubble to ancestors once"
    );
}
