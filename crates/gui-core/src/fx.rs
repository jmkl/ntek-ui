//! Shader effects: a WGSL function that post-processes what has been drawn, Shadertoy style.
//!
//! This module is the whole CPU side and the only public surface of the feature:
//!
//! * [`register`] / [`unregister`] keep a name -> WGSL source table. Nothing is compiled here.
//! * [`Effect`] names a registered source and carries its four numeric parameters.
//! * An element (`Element::effect`) or the whole window ([`set_screen`]) asks for one; the UI
//!   turns that into a `DrawCmd::Effect`, which the renderer applies to everything drawn before it
//!   inside its rectangle.
//! * The renderer compiles the source on first use and reports the outcome through [`status`].
//!
//! Removing the feature means deleting this file, `DrawCmd::Effect`, `Element::effect` and
//! `gui-render/src/fx.rs`: no other code depends on it.
//!
//! ## The shader contract
//!
//! Write one function; the library adds the bindings, the vertex stage and `main`:
//!
//! ```wgsl
//! fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
//!     return scene(uv);               // the UI as it was drawn
//! }
//! ```
//!
//! `uv` is 0..1 over the window, `px` the pixel position in device pixels. Available:
//! `scene(uv) -> vec4<f32>` and the uniform `u` with `u.resolution`, `u.mouse` (device px),
//! `u.time` (seconds since start), `u.t` (seconds since this effect started), `u.progress`
//! (0..1 of a timed effect), `u.dt`, `u.frame`, `u.pressed` (0 or 1), `u.scale` (device px per
//! logical px), `u.region` (x, y, w, h of the effect's rectangle, device px), `u.params` (your four
//! numbers) and `u.color`.
//!
//! A source with `fn mainImage(fragColor: ptr<function, vec4<f32>>, fragCoord: vec2<f32>)` is a
//! Shadertoy-style shader instead: `iResolution`, `iTime` (= `u.t`), `iTimeDelta`, `iFrame`, `iMouse`,
//! `iChannel0` and `iChannel0_sampler` are provided, so it runs without changes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::Color;

/// A request to run a registered shader: its name and parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    /// The name given to [`register`].
    pub name: Arc<str>,
    /// Four numbers passed to the shader as `u.params`.
    pub params: [f32; 4],
    /// Whether the effect changes over time (`u.time`, `u.mouse`). A live effect asks for a frame
    /// every tick and is switched off by Reduce Motion; a still one is drawn once per change.
    pub live: bool,
    /// A color for the shader (`u.color`): a tint, the theme accent. Transparent by default.
    pub color: Color,
    /// `None`: runs for as long as it is asked for. `Some(ms)`: plays once for that long, then
    /// ends; `u.progress` runs 0 to 1 and `u.t` is the seconds since it started.
    pub duration_ms: Option<f32>,
}

impl Effect {
    /// An effect by name, live, with zero parameters.
    pub fn new(name: &str) -> Effect {
        Effect {
            name: name.into(),
            params: [0.0; 4],
            live: true,
            color: Color::TRANSPARENT,
            duration_ms: None,
        }
    }

    /// All four parameters.
    pub fn params(mut self, p: [f32; 4]) -> Effect {
        self.params = p;
        self
    }

    /// One parameter (0..4); an index outside that is ignored.
    pub fn param(mut self, i: usize, v: f32) -> Effect {
        if let Some(p) = self.params.get_mut(i) {
            *p = v;
        }
        self
    }

    /// The shader's color input, `u.color`.
    pub fn color(mut self, c: Color) -> Effect {
        self.color = c;
        self
    }

    /// Play once for `ms` milliseconds instead of running continuously. With `Element::effect` it
    /// plays when the element appears, with `Element::effect_on_click` after each click, with
    /// [`play`] right away. Skipped under Reduce Motion.
    pub fn duration_ms(mut self, ms: f32) -> Effect {
        self.duration_ms = Some(ms.max(1.0));
        self
    }

    /// The effect does not depend on time or the pointer: no continuous redraw, and it stays on
    /// under Reduce Motion.
    pub fn still(mut self) -> Effect {
        self.live = false;
        self
    }
}

impl From<&str> for Effect {
    fn from(name: &str) -> Effect {
        Effect::new(name)
    }
}

/// How a registered source fared on the GPU.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Not registered, or registered and not drawn yet.
    Unknown,
    /// Compiled; it runs.
    Ready,
    /// The compiler's message (with line numbers of your source). The effect is skipped.
    Failed(String),
}

struct Entry {
    version: u64,
    source: Arc<str>,
    status: Status,
}

#[derive(Default)]
struct Registry {
    entries: HashMap<String, Entry>,
    counter: u64,
    /// window name (`None`: a thread that has no window) -> its window-wide effect
    screen: HashMap<Option<String>, Effect>,
    /// (target window, effect); a `None` target belongs to whichever unnamed thread asks first
    played: Vec<(Option<String>, Effect)>,
    pointer: (f32, f32, bool),
}

static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);

fn reg() -> MutexGuard<'static, Option<Registry>> {
    // a panic elsewhere must not take effects down with it
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

fn with<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    f(reg().get_or_insert_with(Registry::default))
}

/// Add or replace the shader `name`. Registering the same name again recompiles it (hot reload).
/// Errors do not show up here: the source is compiled when first drawn, see [`status`].
pub fn register(name: &str, wgsl: &str) {
    with(|r| {
        r.counter += 1;
        let version = r.counter;
        r.entries.insert(
            name.to_string(),
            Entry {
                version,
                source: wgsl.into(),
                status: Status::Unknown,
            },
        );
    });
}

/// Remove the shader `name`; elements that still ask for it draw nothing extra.
pub fn unregister(name: &str) {
    with(|r| {
        r.entries.remove(name);
    });
}

/// What the renderer made of `name`.
pub fn status(name: &str) -> Status {
    with(|r| {
        r.entries
            .get(name)
            .map_or(Status::Unknown, |e| e.status.clone())
    })
}

thread_local! {
    static WINDOW: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Name the window that runs on this thread (the platform calls this when it creates the window).
/// [`play`], [`set_screen`], [`take_played`] and [`screen`] address this window.
pub fn set_window_name(name: &str) {
    WINDOW.with(|w| *w.borrow_mut() = Some(name.to_string()));
}

pub(crate) fn current() -> Option<String> {
    WINDOW.with(|w| w.borrow().clone())
}

/// Run `effect` over the whole window of the calling thread, on top of everything (overlays
/// included). `None` turns it off. Other windows are not touched; see [`set_screen_on`].
pub fn set_screen(effect: Option<Effect>) {
    set_screen_key(current(), effect);
}

/// [`set_screen`] for the window called `window` (see `WindowOptions::name`), from any thread.
pub fn set_screen_on(window: &str, effect: Option<Effect>) {
    set_screen_key(Some(window.to_string()), effect);
}

fn set_screen_key(key: Option<String>, effect: Option<Effect>) {
    with(|r| match effect {
        Some(e) => {
            r.screen.insert(key, e);
        }
        None => {
            r.screen.remove(&key);
        }
    });
}

/// Play `effect` once over the whole window of the calling thread, now: a flash, a transition, a
/// glitch on a click. Without a duration it plays for 300 ms. Several can overlap. Nothing happens
/// under Reduce Motion.
///
/// It plays on the window whose thread calls this, and only there. From another thread (a key
/// remapper, a worker) use [`play_on`].
pub fn play(effect: Effect) {
    push_played(current(), effect);
}

/// [`play`] on the window called `window` (see `WindowOptions::name`), from any thread.
pub fn play_on(window: &str, effect: Effect) {
    push_played(Some(window.to_string()), effect);
}

fn push_played(target: Option<String>, effect: Effect) {
    with(|r| {
        let e = if effect.duration_ms.is_some() {
            effect
        } else {
            effect.duration_ms(300.0)
        };
        r.played.push((target, e));
    });
}

/// The effects started for the calling thread's window since the last call (UI side).
pub fn take_played() -> Vec<Effect> {
    let me = current();
    with(|r| {
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut r.played)
            .into_iter()
            .partition(|(t, _)| *t == me);
        r.played = rest;
        mine.into_iter().map(|(_, e)| e).collect()
    })
}

/// The calling thread's window-wide effect, if any.
pub fn screen() -> Option<Effect> {
    let me = current();
    with(|r| r.screen.get(&me).cloned())
}

/// The registered source of `name` and its version (renderer side).
pub fn source(name: &str) -> Option<(u64, Arc<str>)> {
    with(|r| r.entries.get(name).map(|e| (e.version, e.source.clone())))
}

/// Record the outcome of compiling `version` of `name` (renderer side). Ignored when the source
/// was replaced meanwhile.
pub fn set_status(name: &str, version: u64, status: Status) {
    with(|r| {
        if let Some(e) = r.entries.get_mut(name)
            && e.version == version
        {
            e.status = status;
        }
    });
}

/// The pointer for `u.mouse` / `u.pressed`, logical px (UI side).
pub fn set_pointer(x: f32, y: f32, pressed: bool) {
    with(|r| r.pointer = (x, y, pressed));
}

/// The pointer the UI last reported: logical x, y and whether a button is down (renderer side).
pub fn pointer() -> (f32, f32, bool) {
    with(|r| r.pointer)
}

/// Ready-made shaders to start from. Register one under any name you like.
pub mod examples {
    /// A ripple spreading from the pointer. `params[0]`: strength (try 0.6), `params[1]`: wave length in px
    /// (try 60).
    pub const RIPPLE: &str = r#"
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let strength = select(u.params.x, 0.6, u.params.x == 0.0);
    let len = select(u.params.y, 60.0, u.params.y == 0.0);
    let d = distance(px, u.mouse);
    let wave = sin(d / len * 6.2831 - u.time * 5.0) * exp(-d / (len * 4.0));
    let dir = normalize(px - u.mouse + vec2<f32>(0.001, 0.0));
    return scene(uv + dir * wave * strength * 4.0 / u.resolution);
}
"#;

    /// A one-shot ring that grows from the pointer; for a timed effect (`effect_on_click`, `fx::play`).
    /// Uses `u.progress`, `u.color`.
    pub const PULSE: &str = r#"
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let r = u.progress * 160.0 * u.scale;
    let d = abs(distance(px, u.mouse) - r);
    let ring = smoothstep(10.0 * u.scale, 0.0, d) * (1.0 - u.progress);
    let base = scene(uv);
    return vec4<f32>(mix(base.rgb, u.color.rgb, ring * u.color.a), base.a);
}
"#;

    /// A jelly / water-balloon bounce of the element: it squashes, then springs back with a damped wobble.
    /// Meant for `effect_on_click` on a wrapper with a little padding (the shape moves up to ~12% of its
    /// size beyond its box). `params[0]`: strength (default 0.12), `params[1]`: wobble speed (default 1).
    pub const BOUNCE: &str = r#"
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let strength = select(u.params.x, 0.12, u.params.x <= 0.0);
    let speed = select(u.params.y, 1.0, u.params.y <= 0.0);
    let c = u.region.xy + u.region.zw * 0.5;
    let hsize = u.region.zw * 0.5;
    // a timed effect plays once; run continuously it repeats every 1.5 s so there is something to see
    let looping = u.progress <= 0.0 && u.t >= 1.5;
    let t = select(u.t, u.time - 1.5 * floor(u.time / 1.5), looping) * speed;
    // a damped spring: starts squashed (sin leads with a negative lobe), overshoots, settles
    let k = exp(-5.0 * t) * sin(t * 24.0 + 3.14159);
    // volume is kept: wider means shorter
    let s = vec2<f32>(1.0 + strength * k, 1.0 - strength * k);
    var p = (px - c) / s;
    // the skin ripples a little more at the edges than in the middle
    let q = (px - c) / hsize;
    let edge = clamp(length(q), 0.0, 1.5);
    let wob = exp(-6.0 * t) * sin(t * 30.0 + q.x * 4.0 + q.y * 3.0) * strength * 0.35;
    p = p + q * hsize * wob * edge;
    let src = c + p;
    let inside = step(vec2<f32>(0.0), src) * step(src, u.resolution);
    let base = scene(px / u.resolution);
    let moved = scene(src / u.resolution);
    return select(base, moved, inside.x * inside.y > 0.5);
}
"#;

    /// Darkens the corners. `params[0]`: strength (0..1, default 0.35).
    pub const VIGNETTE: &str = r#"
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let k = select(u.params.x, 0.35, u.params.x == 0.0);
    let c = scene(uv);
    let d = distance(uv, vec2<f32>(0.5, 0.5)) * 1.414;
    let v = 1.0 - k * d * d;
    return vec4<f32>(c.rgb * v, c.a);
}
"#;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_replace_and_remove() {
        register(
            "t-a",
            "fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> { return scene(uv); }",
        );
        let (v1, _) = source("t-a").unwrap();
        register("t-a", "// again");
        let (v2, src) = source("t-a").unwrap();
        assert!(v2 > v1);
        assert_eq!(&*src, "// again");
        // an outcome for the old version is ignored
        set_status("t-a", v1, Status::Ready);
        assert_eq!(status("t-a"), Status::Unknown);
        set_status("t-a", v2, Status::Failed("x".into()));
        assert_eq!(status("t-a"), Status::Failed("x".into()));
        unregister("t-a");
        assert!(source("t-a").is_none());
        assert_eq!(status("t-a"), Status::Unknown);
    }

    #[test]
    fn effect_builder() {
        let e = Effect::new("x").param(1, 5.0).param(9, 1.0).still();
        assert_eq!(e.params, [0.0, 5.0, 0.0, 0.0]);
        assert!(!e.live);
        assert!(Effect::from("y").live);
    }

    #[test]
    fn play_queues_timed_effects_with_a_default_duration() {
        play(Effect::new("p-a"));
        play(Effect::new("p-b").duration_ms(900.0));
        let q: Vec<_> = take_played()
            .into_iter()
            .filter(|e| e.name.starts_with("p-"))
            .collect();
        assert_eq!(q[0].duration_ms, Some(300.0));
        assert_eq!(q[1].duration_ms, Some(900.0));
        assert!(take_played().iter().all(|e| !e.name.starts_with("p-")));
    }

    #[test]
    fn screen_effect_round_trips() {
        set_screen(Some("s".into()));
        assert_eq!(screen().unwrap().name.as_ref(), "s");
        set_screen(None);
        assert!(screen().is_none());
    }

    #[test]
    fn effects_stay_on_their_window() {
        // this test thread is window "fx-a"; "fx-b" is another one
        set_window_name("fx-a");
        play(Effect::new("w-own"));
        play_on("fx-b", Effect::new("w-other"));
        set_screen_on("fx-b", Some("w-screen".into()));
        assert!(screen().is_none());
        let mine: Vec<_> = take_played()
            .into_iter()
            .map(|e| e.name.to_string())
            .collect();
        assert_eq!(mine, ["w-own"]);
        // the other window's effect is still waiting for it
        let h = std::thread::spawn(|| {
            set_window_name("fx-b");
            let q: Vec<_> = take_played()
                .into_iter()
                .map(|e| e.name.to_string())
                .collect();
            (q, screen().map(|e| e.name.to_string()))
        });
        let (q, scr) = h.join().unwrap();
        assert_eq!(q, ["w-other"]);
        assert_eq!(scr.as_deref(), Some("w-screen"));
        set_screen_on("fx-b", None);
    }
}
