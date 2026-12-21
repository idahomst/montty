//! Three-finger tap on a trackpad (macOS, see `macos_tap.rs`): AppKit reports the touches, not
//! the gesture, so montty recognizes it here (pure; fed the touching fingers' positions).
//!
//! A tap is: fingers land, exactly three are down at most, they barely move, no button is
//! pressed meanwhile, and the last one lifts within `MAX_DURATION` of the first landing.

use std::time::{Duration, Instant};

/// Longest a tap may take from the first finger down to the last one up.
const MAX_DURATION: Duration = Duration::from_millis(350);
/// How far the fingers' centre may drift, in trackpad widths / heights (positions are 0..1).
const MAX_DRIFT: f64 = 0.03;

#[derive(Default)]
pub struct TapTracker {
    gesture: Option<Gesture>,
}

struct Gesture {
    began: Instant,
    /// Most fingers down at once so far.
    most: usize,
    /// Where the three fingers' centre was when the third one landed.
    centre: Option<(f64, f64)>,
    /// Moved, pressed or too many fingers: this gesture is not a tap.
    spoiled: bool,
}

impl TapTracker {
    /// The fingers on the pad are now at `touching` (normalized positions); `pressed` is
    /// whether a mouse button is down (a physical click). True when this ended a tap.
    pub fn update(&mut self, touching: &[(f64, f64)], pressed: bool, now: Instant) -> bool {
        let n = touching.len();
        if n == 0 {
            let tap = self.gesture.take().is_some_and(|g| {
                !g.spoiled && g.most == 3 && now.duration_since(g.began) <= MAX_DURATION
            });
            return tap;
        }
        let g = self.gesture.get_or_insert(Gesture {
            began: now,
            most: 0,
            centre: None,
            spoiled: false,
        });
        g.most = g.most.max(n);
        g.spoiled |= pressed || n > 3;
        if n == 3 {
            let c = centre(touching);
            match g.centre {
                None => g.centre = Some(c),
                Some(c0) => g.spoiled |= (c.0 - c0.0).abs().max((c.1 - c0.1).abs()) > MAX_DRIFT,
            }
        }
        false
    }

    /// The touches were cancelled (the system took them): no tap.
    pub fn cancel(&mut self) {
        self.gesture = None;
    }
}

fn centre(points: &[(f64, f64)]) -> (f64, f64) {
    let n = points.len() as f64;
    let (x, y) = points
        .iter()
        .fold((0.0, 0.0), |(x, y), p| (x + p.0, y + p.1));
    (x / n, y / n)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: [(f64, f64); 1] = [(0.3, 0.5)];
    const TWO: [(f64, f64); 2] = [(0.3, 0.5), (0.4, 0.5)];
    const THREE: [(f64, f64); 3] = [(0.3, 0.5), (0.4, 0.5), (0.5, 0.5)];

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    #[test]
    fn three_fingers_down_and_up_is_a_tap() {
        let t0 = Instant::now();
        let mut t = TapTracker::default();
        // Fingers land a few ms apart and lift a few ms apart.
        assert!(!t.update(&ONE, false, t0));
        assert!(!t.update(&TWO, false, ms(t0, 5)));
        assert!(!t.update(&THREE, false, ms(t0, 10)));
        assert!(!t.update(&THREE, false, ms(t0, 60)));
        assert!(!t.update(&TWO, false, ms(t0, 120)));
        assert!(t.update(&[], false, ms(t0, 130)));
        // The next gesture starts fresh.
        assert!(!t.update(&[], false, ms(t0, 140)));
    }

    #[test]
    fn fewer_or_more_fingers_is_not() {
        let t0 = Instant::now();
        let mut t = TapTracker::default();
        t.update(&TWO, false, t0);
        assert!(!t.update(&[], false, ms(t0, 50)));
        let four = [(0.1, 0.1), (0.2, 0.1), (0.3, 0.1), (0.4, 0.1)];
        t.update(&THREE, false, t0);
        t.update(&four, false, ms(t0, 10));
        t.update(&THREE, false, ms(t0, 20));
        assert!(!t.update(&[], false, ms(t0, 50)));
    }

    #[test]
    fn slow_moved_or_clicked_is_not() {
        let t0 = Instant::now();
        let mut t = TapTracker::default();
        t.update(&THREE, false, t0);
        assert!(!t.update(&[], false, ms(t0, 351)));

        t.update(&THREE, false, t0);
        let moved: Vec<_> = THREE.iter().map(|&(x, y)| (x, y + 0.05)).collect();
        t.update(&moved, false, ms(t0, 30));
        assert!(!t.update(&[], false, ms(t0, 60)));

        t.update(&THREE, false, t0);
        t.update(&THREE, true, ms(t0, 30));
        assert!(!t.update(&[], false, ms(t0, 60)));
    }

    #[test]
    fn small_jitter_still_taps() {
        let t0 = Instant::now();
        let mut t = TapTracker::default();
        t.update(&THREE, false, t0);
        let jitter: Vec<_> = THREE.iter().map(|&(x, y)| (x + 0.01, y - 0.01)).collect();
        t.update(&jitter, false, ms(t0, 30));
        assert!(t.update(&[], false, ms(t0, 60)));
    }

    #[test]
    fn cancelled_is_not() {
        let t0 = Instant::now();
        let mut t = TapTracker::default();
        t.update(&THREE, false, t0);
        t.cancel();
        assert!(!t.update(&[], false, ms(t0, 60)));
    }
}
