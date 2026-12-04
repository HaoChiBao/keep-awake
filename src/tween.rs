/// CSS cubic-bezier. `t` is the x (time) input; the result is y.
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let x = |s: f32| ((ax * s + bx) * s + cx) * s;
    let y = |s: f32| ((ay * s + by) * s + cy) * s;
    let dx = |s: f32| (3.0 * ax * s + 2.0 * bx) * s + cx;
    let mut s = t;
    for _ in 0..8 {
        let e = x(s) - t;
        if e.abs() < 1e-6 {
            return y(s);
        }
        let d = dx(s);
        if d.abs() < 1e-6 {
            break;
        }
        s -= e / d;
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    s = t;
    for _ in 0..24 {
        let e = x(s) - t;
        if e.abs() < 1e-6 {
            break;
        }
        if e > 0.0 {
            hi = s;
        } else {
            lo = s;
        }
        s = (lo + hi) / 2.0;
    }
    y(s)
}

pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

#[cfg(test)]
mod tests {
    use super::bezier;

    #[test]
    fn endpoints_and_linear() {
        assert_eq!(bezier(0.0, 0.0, 1.0, 1.0, 0.0), 0.0);
        assert_eq!(bezier(0.0, 0.0, 1.0, 1.0, 1.0), 1.0);
        let mid = bezier(0.0, 0.0, 1.0, 1.0, 0.5);
        assert!((mid - 0.5).abs() < 1e-4);
    }

    #[test]
    fn ease_out_lifts_the_middle() {
        let y = bezier(0.23, 1.0, 0.32, 1.0, 0.5);
        assert!(y > 0.5);
    }
}
