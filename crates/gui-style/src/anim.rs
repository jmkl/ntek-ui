//! Keyframe animations: describe how a few visual properties change over time and attach it
//! to an element with `.animate(..)`. The UI layer drives it frame by frame (no `view()`
//! rebuilds) and keeps redrawing while it runs.
//!
//! ```
//! use gui_style::{Animation, Easing, Repeat};
//! let breathe = Animation::new(1200.0)
//!     .repeat(Repeat::PingPong)
//!     .easing(Easing::EaseInOut)
//!     .from(|k| k.opacity(1.0))
//!     .to(|k| k.opacity(0.35));
//! assert!(breathe.sample(0.0).0.opacity == Some(1.0));
//! ```
//!
//! Animatable: opacity, background, border color, text color (which also tints icons),
//! `translate` (px, the whole subtree; visual only) and `rotate` (degrees; icons only). An animated property replaces the style's own
//! value while the animation runs.

use gui_core::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Easing {
    Linear,
    EaseIn,
    EaseOut,
    #[default]
    EaseInOut,
    /// A damped spring that settles over the whole duration. `bounce` 0 is critically damped
    /// (no overshoot, a soft landing); about 0.2 is a gentle overshoot, 0.5 clearly springy,
    /// near 1 rings for a long time. The value passes 1.0 while it overshoots, so colors and
    /// opacity are clamped where they are applied.
    Spring {
        bounce: f32,
    },
}

impl Easing {
    /// `Easing::Spring` with this bounce (0 = none, ~0.3 = gentle, ~0.6 = springy).
    pub fn spring(bounce: f32) -> Easing {
        Easing::Spring {
            bounce: bounce.clamp(0.0, 0.95),
        }
    }

    /// Progress for `t` in 0..=1 (clamped). Springs can pass 1.0 on the way.
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Spring { bounce } => {
                if t >= 1.0 {
                    return 1.0;
                }
                // envelope e^(-zeta*w*t) = 0.002 at t = 1: it has settled when the time is up
                let decay = 6.2;
                let zeta = (1.0 - bounce).clamp(0.05, 1.0);
                if zeta >= 0.999 {
                    // critically damped: x = 1 - (1 + w t) e^(-w t)
                    let w = decay + 1.5;
                    return 1.0 - (1.0 + w * t) * (-w * t).exp();
                }
                let wn = decay / zeta;
                let wd = wn * (1.0 - zeta * zeta).sqrt();
                1.0 - (-decay * t).exp()
                    * ((wd * t).cos() + zeta / (1.0 - zeta * zeta).sqrt() * (wd * t).sin())
            }
            Easing::Linear => t,
            Easing::EaseIn => t * t * t,
            Easing::EaseOut => 1.0 - (1.0 - t).powi(3),
            Easing::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    /// Play once, then hold the last frame.
    #[default]
    Once,
    /// Start over every time it ends.
    Loop,
    /// Alternate forward and backward forever.
    PingPong,
}

/// The values at one point of an animation; leave a property unset to not animate it.
/// What a removed element's place in the layout does while its `exit` animation plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExitSpace {
    /// Siblings close the gap at once (the default)
    #[default]
    Release,
    /// The space stays until the exit animation ends, then siblings jump into it
    Hold,
    /// The space shrinks away along the parent's main axis while the exit plays: a removed
    /// list item fades out and its neighbours slide together
    Collapse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Keyframe {
    pub opacity: Option<f32>,
    pub bg: Option<Color>,
    pub border_color: Option<Color>,
    pub text_color: Option<Color>,
    pub rotate: Option<f32>,
    /// shift in px (visual only: hit-testing and layout stay where they were)
    pub dx: Option<f32>,
    pub dy: Option<f32>,
    /// 1.0 = natural size; scales about the element's center (visual only, like `translate`)
    pub scale: Option<f32>,
}

impl Keyframe {
    pub fn opacity(mut self, v: f32) -> Self {
        self.opacity = Some(v);
        self
    }
    pub fn bg(mut self, c: Color) -> Self {
        self.bg = Some(c);
        self
    }
    pub fn border_color(mut self, c: Color) -> Self {
        self.border_color = Some(c);
        self
    }
    pub fn text_color(mut self, c: Color) -> Self {
        self.text_color = Some(c);
        self
    }
    /// Move the element (and everything inside it) by this many px.
    pub fn translate(mut self, dx: f32, dy: f32) -> Self {
        self.dx = Some(dx);
        self.dy = Some(dy);
        self
    }
    /// Scale about the center: the element, its text and everything inside it.
    pub fn scale(mut self, k: f32) -> Self {
        self.scale = Some(k.max(0.0));
        self
    }
    /// Degrees, clockwise.
    pub fn rotate(mut self, deg: f32) -> Self {
        self.rotate = Some(deg);
        self
    }
}

/// What an animation says about the element at one moment (`None`: use the style).
pub type Sample = Keyframe;

#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    pub duration_ms: f32,
    pub delay_ms: f32,
    pub repeat: Repeat,
    /// applied between each pair of keyframes
    pub easing: Easing,
    /// sorted by position (0..=1)
    frames: Vec<(f32, Keyframe)>,
}

impl Animation {
    pub fn new(duration_ms: f32) -> Self {
        Animation {
            duration_ms: duration_ms.max(1.0),
            delay_ms: 0.0,
            repeat: Repeat::Once,
            easing: Easing::EaseInOut,
            frames: Vec::new(),
        }
    }
    pub fn delay(mut self, ms: f32) -> Self {
        self.delay_ms = ms.max(0.0);
        self
    }
    pub fn repeat(mut self, r: Repeat) -> Self {
        self.repeat = r;
        self
    }
    pub fn easing(mut self, e: Easing) -> Self {
        self.easing = e;
        self
    }
    /// A keyframe at `at` (0.0 start .. 1.0 end).
    pub fn frame(mut self, at: f32, f: impl FnOnce(Keyframe) -> Keyframe) -> Self {
        let at = at.clamp(0.0, 1.0);
        self.frames.push((at, f(Keyframe::default())));
        self.frames.sort_by(|a, b| a.0.total_cmp(&b.0)); // stable: same `at` keeps order
        self
    }
    pub fn from(self, f: impl FnOnce(Keyframe) -> Keyframe) -> Self {
        self.frame(0.0, f)
    }
    pub fn to(self, f: impl FnOnce(Keyframe) -> Keyframe) -> Self {
        self.frame(1.0, f)
    }

    // ---- presets
    /// Endless clockwise rotation (spinners). Rotates icons and images.
    pub fn spin(ms: f32) -> Self {
        Animation::new(ms)
            .repeat(Repeat::Loop)
            .easing(Easing::Linear)
            .from(|k| k.rotate(0.0))
            .to(|k| k.rotate(360.0))
    }
    /// Fade between full and 40% opacity forever.
    pub fn pulse(ms: f32) -> Self {
        Animation::new(ms)
            .repeat(Repeat::PingPong)
            .from(|k| k.opacity(1.0))
            .to(|k| k.opacity(0.4))
    }
    pub fn fade_in(ms: f32) -> Self {
        Animation::new(ms)
            .easing(Easing::EaseOut)
            .from(|k| k.opacity(0.0))
            .to(|k| k.opacity(1.0))
    }
    pub fn fade_out(ms: f32) -> Self {
        Animation::new(ms)
            .easing(Easing::EaseIn)
            .from(|k| k.opacity(1.0))
            .to(|k| k.opacity(0.0))
    }
    /// Fade in while sliding from `(dx, dy)` px away into place.
    pub fn slide_in(dx: f32, dy: f32, ms: f32) -> Self {
        Animation::new(ms)
            .easing(Easing::EaseOut)
            .from(|k| k.translate(dx, dy).opacity(0.0))
            .to(|k| k.translate(0.0, 0.0).opacity(1.0))
    }
    /// Fade out while sliding `(dx, dy)` px away (use with `Element::exit`).
    pub fn slide_out(dx: f32, dy: f32, ms: f32) -> Self {
        Animation::new(ms)
            .easing(Easing::EaseIn)
            .from(|k| k.translate(0.0, 0.0).opacity(1.0))
            .to(|k| k.translate(dx, dy).opacity(0.0))
    }
    /// Fade in while growing from `from` (e.g. 0.92) to full size: popovers, menus, dialogs.
    pub fn pop_in(from: f32, ms: f32) -> Self {
        Animation::new(ms)
            .easing(Easing::EaseOut)
            .from(|k| k.scale(from).opacity(0.0))
            .to(|k| k.scale(1.0).opacity(1.0))
    }
    /// Fade out while shrinking to `to` (use with `Element::exit`).
    pub fn pop_out(to: f32, ms: f32) -> Self {
        Animation::new(ms)
            .easing(Easing::EaseIn)
            .from(|k| k.scale(1.0).opacity(1.0))
            .to(|k| k.scale(to).opacity(0.0))
    }
    /// Grow in from nothing, no fade.
    pub fn grow(ms: f32) -> Self {
        Animation::new(ms)
            .easing(Easing::EaseOut)
            .from(|k| k.scale(0.0))
            .to(|k| k.scale(1.0))
    }
    /// Endless hard on/off (a caret).
    pub fn blink(ms: f32) -> Self {
        Animation::new(ms)
            .repeat(Repeat::Loop)
            .easing(Easing::Linear)
            .frame(0.0, |k| k.opacity(1.0))
            .frame(0.5, |k| k.opacity(1.0))
            .frame(0.5001, |k| k.opacity(0.0))
            .frame(1.0, |k| k.opacity(0.0))
    }

    /// Values `elapsed_ms` after the animation started, and whether it has ended (only
    /// `Repeat::Once` ends).
    pub fn sample(&self, elapsed_ms: f32) -> (Sample, bool) {
        let t = elapsed_ms - self.delay_ms;
        let cycles = (t.max(0.0)) / self.duration_ms;
        let (p, done) = match self.repeat {
            Repeat::Once => (cycles.min(1.0), cycles >= 1.0),
            Repeat::Loop => (cycles.fract(), false),
            Repeat::PingPong => {
                let f = cycles % 2.0;
                (if f > 1.0 { 2.0 - f } else { f }, false)
            }
        };
        (self.at(p), done)
    }

    fn at(&self, p: f32) -> Sample {
        let ease = self.easing;
        // per property: the keyframes that set it, then interpolate around `p`
        fn pick<T: Copy>(
            frames: &[(f32, Keyframe)],
            get: impl Fn(&Keyframe) -> Option<T>,
            p: f32,
            ease: Easing,
            lerp: impl Fn(T, T, f32) -> T,
        ) -> Option<T> {
            let set: Vec<(f32, T)> = frames
                .iter()
                .filter_map(|(at, k)| get(k).map(|v| (*at, v)))
                .collect();
            let (first, last) = (set.first()?, set.last()?);
            if p <= first.0 {
                return Some(first.1);
            }
            if p >= last.0 {
                return Some(last.1);
            }
            let i = set.iter().position(|(at, _)| *at > p)?;
            let (a, b) = (set[i - 1], set[i]);
            let local = (p - a.0) / (b.0 - a.0);
            Some(lerp(a.1, b.1, ease.apply(local)))
        }
        let f = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let c = |a: Color, b: Color, t: f32| a.lerp(b, t);
        Keyframe {
            opacity: pick(&self.frames, |k| k.opacity, p, ease, f),
            rotate: pick(&self.frames, |k| k.rotate, p, ease, f),
            dx: pick(&self.frames, |k| k.dx, p, ease, f),
            dy: pick(&self.frames, |k| k.dy, p, ease, f),
            scale: pick(&self.frames, |k| k.scale, p, ease, f),
            bg: pick(&self.frames, |k| k.bg, p, ease, c),
            border_color: pick(&self.frames, |k| k.border_color, p, ease, c),
            text_color: pick(&self.frames, |k| k.text_color, p, ease, c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_between_keyframes_with_easing() {
        let a = Animation::new(1000.0)
            .easing(Easing::Linear)
            .from(|k| k.opacity(0.0))
            .to(|k| k.opacity(1.0));
        assert_eq!(a.sample(0.0).0.opacity, Some(0.0));
        assert_eq!(a.sample(250.0).0.opacity, Some(0.25));
        let (s, done) = a.sample(1500.0);
        assert_eq!((s.opacity, done), (Some(1.0), true), "holds the last frame");
        assert_eq!(
            a.sample(10.0).0.rotate,
            None,
            "unset properties stay with the style"
        );
    }

    #[test]
    fn scale_interpolates_and_presets_exist() {
        let a = Animation::pop_in(0.9, 100.0);
        let (s0, _) = a.sample(0.0);
        assert_eq!((s0.scale, s0.opacity), (Some(0.9), Some(0.0)));
        let (s1, done) = a.sample(100.0);
        assert_eq!((s1.scale, s1.opacity, done), (Some(1.0), Some(1.0), true));
        assert_eq!(
            Animation::pop_out(0.5, 50.0).sample(50.0).0.scale,
            Some(0.5)
        );
    }

    #[test]
    fn delay_holds_the_first_frame() {
        let a = Animation::new(100.0)
            .delay(500.0)
            .easing(Easing::Linear)
            .from(|k| k.opacity(0.0))
            .to(|k| k.opacity(1.0));
        assert_eq!(a.sample(300.0), a.sample(0.0));
        assert_eq!(a.sample(550.0).0.opacity, Some(0.5));
    }

    #[test]
    fn loops_and_ping_pongs_never_finish() {
        let l = Animation::spin(1000.0);
        assert_eq!(l.sample(1250.0), (Keyframe::default().rotate(90.0), false));
        let p = Animation::new(1000.0)
            .repeat(Repeat::PingPong)
            .easing(Easing::Linear)
            .from(|k| k.opacity(0.0))
            .to(|k| k.opacity(1.0));
        assert_eq!(p.sample(750.0).0.opacity, Some(0.75));
        assert_eq!(p.sample(1250.0).0.opacity, Some(0.75), "coming back");
        assert!(!p.sample(1e6).1);
    }

    #[test]
    fn properties_interpolate_independently() {
        let a = Animation::new(100.0)
            .easing(Easing::Linear)
            .frame(0.0, |k| k.opacity(0.0))
            .frame(0.5, |k| k.rotate(90.0))
            .frame(1.0, |k| k.opacity(1.0).rotate(180.0));
        let (s, _) = a.sample(50.0);
        assert_eq!(s.opacity, Some(0.5));
        assert_eq!(s.rotate, Some(90.0));
        let red = Color {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let b = Animation::new(100.0)
            .easing(Easing::Linear)
            .from(|k| k.bg(Color::TRANSPARENT))
            .to(|k| k.bg(red));
        assert_eq!(b.sample(100.0).0.bg, Some(red));
    }

    #[test]
    fn slide_presets_move_and_fade() {
        let a = Animation::slide_in(0.0, 20.0, 100.0);
        let (s0, _) = a.sample(0.0);
        assert_eq!((s0.dy, s0.opacity), (Some(20.0), Some(0.0)));
        let (s1, done) = a.sample(100.0);
        assert_eq!((s1.dy, s1.opacity, done), (Some(0.0), Some(1.0), true));
        let o = Animation::slide_out(-30.0, 0.0, 100.0).sample(100.0).0;
        assert_eq!((o.dx, o.opacity), (Some(-30.0), Some(0.0)));
    }

    #[test]
    fn springs_overshoot_by_their_bounce_and_land_on_one() {
        let peak = |b: f32| {
            let e = Easing::spring(b);
            assert_eq!((e.apply(0.0), e.apply(1.0)), (0.0, 1.0));
            (0..=200)
                .map(|i| e.apply(i as f32 / 200.0))
                .fold(0.0f32, f32::max)
        };
        assert!(peak(0.0) <= 1.0001, "critical damping never overshoots");
        let (a, b) = (peak(0.2), peak(0.6));
        assert!(a > 1.0 && b > a, "{a} {b}");
        // settled before the end: the last stretch stays within 1%
        let e = Easing::spring(0.5);
        assert!((e.apply(0.9) - 1.0).abs() < 0.01);
    }

    #[test]
    fn easing_curves_are_monotonic_and_pinned() {
        for e in [
            Easing::Linear,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
        ] {
            assert_eq!((e.apply(0.0), e.apply(1.0)), (0.0, 1.0));
            let mut prev = 0.0;
            for i in 1..=20 {
                let v = e.apply(i as f32 / 20.0);
                assert!(v >= prev);
                prev = v;
            }
        }
    }
}
