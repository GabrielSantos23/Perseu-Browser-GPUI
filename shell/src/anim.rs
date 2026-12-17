//! The shell's ease out (tokens.luau T.motion.ease.out, a cubic Bézier), for what Rust draws itself: the new tab's mark.

/// How far along `p` (0 to 1) of the way is, eased out.
pub fn out(p: f32) -> f32 { bezier(0.2, 0.0, 0.0, 1.0, p.clamp(0.0, 1.0)) }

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

#[cfg(test)]
mod tests {
    #[test]
    fn the_ease_ends_where_it_should() {
        assert!(super::out(0.0).abs() < 1e-3 && (super::out(1.0) - 1.0).abs() < 1e-3);
        assert!((super::bezier(0.65, 0.0, 0.35, 1.0, 0.5) - 0.5).abs() < 1e-3);
    }
}
