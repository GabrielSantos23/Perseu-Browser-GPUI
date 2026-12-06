//! Tweens keyed by name, with the shell's eases (tokens.luau T.motion.ease) and springs.
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub enum Ease {
    Linear,
    Bezier(f32, f32, f32, f32),
    /// anime.js "in(2)": t².
    InQuad,
    OutQuad,
    OutCubic,
    /// SwiftUI/anime v4 spring { bounce, duration }: damping ratio 1 − bounce, ω = 2π / duration.
    Spring { bounce: f32 },
    /// A damped spring from stiffness/damping (mass 1), seconds = the tween's own duration.
    Physical { k: f32, c: f32 },
    Smooth,
}

pub const OUT: Ease = Ease::Bezier(0.2, 0.0, 0.0, 1.0);
pub const ENTER: Ease = Ease::Bezier(0.16, 1.0, 0.3, 1.0);
pub const EXIT: Ease = Ease::Bezier(0.4, 0.0, 1.0, 1.0);
pub const MOVE: Ease = Ease::Bezier(0.65, 0.0, 0.35, 1.0);
pub const SHAPE: Ease = Ease::Bezier(0.32, 0.72, 0.0, 1.0);

fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let f = |t: f32, a: f32, b: f32| 3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t;
    let df = |t: f32, a: f32, b: f32| 3.0 * (1.0 - t) * (1.0 - t) * a + 6.0 * (1.0 - t) * t * (b - a) + 3.0 * t * t * (1.0 - b);
    let mut t = x;
    for _ in 0..8 {
        let d = df(t, x1, x2);
        if d.abs() < 1e-6 {
            break;
        }
        t = (t - (f(t, x1, x2) - x) / d).clamp(0.0, 1.0);
    }
    f(t, y1, y2)
}

/// navbar/model.luau springEase(k, c, seconds), generalised.
pub fn spring_kc(k: f32, c: f32, t: f32) -> f32 {
    let w = k.sqrt();
    let z = (c / (2.0 * w)).min(0.999);
    let wd = w * (1.0 - z * z).sqrt();
    1.0 - (-z * w * t).exp() * ((wd * t).cos() + z * w / wd * (wd * t).sin())
}

impl Ease {
    pub fn at(self, p: f32, dur_s: f32) -> f32 {
        let p = p.clamp(0.0, 1.0);
        if p >= 1.0 {
            return 1.0;
        }
        match self {
            Ease::Linear => p,
            Ease::Bezier(a, b, c, d) => bezier(a, b, c, d, p),
            Ease::InQuad => p * p,
            Ease::OutQuad => 1.0 - (1.0 - p) * (1.0 - p),
            Ease::OutCubic => 1.0 - (1.0 - p).powi(3),
            Ease::Smooth => p * p * (3.0 - 2.0 * p),
            Ease::Spring { bounce } => {
                let z = 1.0 - bounce;
                let w = std::f32::consts::TAU / dur_s.max(0.01);
                let t = p * dur_s * 1.6; // the spring runs on past its perceived duration; settle within the tween
                if z >= 0.999 {
                    1.0 - (1.0 + w * t) * (-w * t).exp()
                } else {
                    let wd = w * (1.0 - z * z).sqrt();
                    1.0 - (-z * w * t).exp() * ((wd * t).cos() + z * w / wd * (wd * t).sin())
                }
            }
            Ease::Physical { k, c } => spring_kc(k, c, p * dur_s),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Tw {
    from: f32,
    to: f32,
    start: f64,
    dur: f32,
    ease: Ease,
}

impl Tw {
    fn value(&self, now: f64) -> f32 {
        if self.dur <= 0.0 {
            return self.to;
        }
        let p = ((now - self.start) as f32 * 1000.0 / self.dur).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * self.ease.at(p, self.dur / 1000.0)
    }
    fn done(&self, now: f64) -> bool { (now - self.start) as f32 * 1000.0 >= self.dur }
}

#[derive(Default)]
pub struct Anims {
    pub map: HashMap<String, Tw>,
    pub now: f64,
    pub busy: bool,
    /// Reduce motion: transitions take half as long.
    pub scale: f32,
}

impl Anims {
    /// The value easing toward `target`; a new target starts a tween from where it is.
    pub fn to(&mut self, key: &str, target: f32, ms: f32, ease: Ease) -> f32 {
        let now = self.now;
        let ms = ms * if self.scale > 0.0 { self.scale } else { 1.0 };
        let tw = self.map.entry(key.to_string()).or_insert(Tw { from: target, to: target, start: now, dur: 0.0, ease });
        if (tw.to - target).abs() > f32::EPSILON {
            let cur = tw.value(now);
            *tw = Tw { from: cur, to: target, start: now, dur: ms, ease };
        }
        if !tw.done(now) {
            self.busy = true;
        }
        tw.value(now)
    }
    /// Like `to`, but a different ease/duration for rising vs falling.
    pub fn to2(&mut self, key: &str, target: f32, up: (f32, Ease), down: (f32, Ease)) -> f32 {
        let going_up = self.map.get(key).map(|t| target > t.to).unwrap_or(true);
        let (ms, e) = if going_up { up } else { down };
        self.to(key, target, ms, e)
    }
    /// Jumps to a value without easing.
    pub fn set(&mut self, key: &str, v: f32) {
        self.map.insert(key.to_string(), Tw { from: v, to: v, start: self.now, dur: 0.0, ease: Ease::Linear });
    }
    /// Starts a tween from `from` to `to` now, whatever was there.
    pub fn kick(&mut self, key: &str, from: f32, to: f32, ms: f32, ease: Ease) {
        let ms = ms * if self.scale > 0.0 { self.scale } else { 1.0 };
        self.map.insert(key.to_string(), Tw { from, to, start: self.now, dur: ms, ease });
        self.busy = true;
    }
    pub fn peek(&self, key: &str) -> Option<f32> { self.map.get(key).map(|t| t.value(self.now)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eases_end_where_they_should() {
        for e in [OUT, ENTER, EXIT, MOVE, Ease::InQuad, Ease::Spring { bounce: 0.12 }, Ease::Physical { k: 900.0, c: 42.0 }] {
            assert!((e.at(1.0, 0.4) - 1.0).abs() < 1e-3);
            assert!(e.at(0.0, 0.4).abs() < 1e-3);
        }
        assert!((bezier(0.65, 0.0, 0.35, 1.0, 0.5) - 0.5).abs() < 1e-3);
    }
}
