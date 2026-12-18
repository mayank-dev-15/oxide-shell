//! Easing curves and time-based animations.
//!
//! Values are plain `f32`; callers decide what they mean (opacity, offset,
//! width). An animation runs from `from` to `to` over `duration_ms` using an
//! easing curve, and can be retargeted mid-flight without a jump.

use std::sync::OnceLock;
use std::time::Instant;

/// Monotonic milliseconds since process start.
pub fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Easing {
    Linear,
    OutCubic,
    InOutCubic,
    OutQuint,
    OutBack,
    OutElastic,
}

impl Easing {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::OutCubic => 1.0 - (1.0 - t).powi(3),
            Easing::InOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Easing::OutQuint => 1.0 - (1.0 - t).powi(5),
            Easing::OutBack => {
                const C1: f32 = 1.701_58;
                const C3: f32 = C1 + 1.0;
                let p = t - 1.0;
                1.0 + C3 * p * p * p + C1 * p * p
            }
            Easing::OutElastic => {
                if t == 0.0 || t == 1.0 {
                    t
                } else {
                    let c4 = (2.0 * std::f32::consts::PI) / 3.0;
                    (2.0f32).powf(-10.0 * t) * ((t * 10.0 - 0.75) * c4).sin() + 1.0
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Anim {
    from: f32,
    to: f32,
    start_ms: u64,
    duration_ms: u64,
    easing: Easing,
}

impl Anim {
    pub fn new(from: f32, to: f32, duration_ms: u64, easing: Easing) -> Self {
        Self {
            from,
            to,
            start_ms: now_ms(),
            duration_ms: duration_ms.max(1),
            easing,
        }
    }

    /// Jump straight to a settled value.
    pub fn settled(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start_ms: 0,
            duration_ms: 1,
            easing: Easing::Linear,
        }
    }

    pub fn retarget(&mut self, to: f32, duration_ms: u64) {
        let now = now_ms();
        self.from = self.value_at(now);
        self.to = to;
        self.start_ms = now;
        self.duration_ms = duration_ms.max(1);
    }

    pub fn set_easing(&mut self, easing: Easing) {
        self.easing = easing;
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn value_at(&self, now_ms: u64) -> f32 {
        let elapsed = now_ms.saturating_sub(self.start_ms);
        if elapsed >= self.duration_ms {
            return self.to;
        }
        let t = elapsed as f32 / self.duration_ms as f32;
        self.from + (self.to - self.from) * self.easing.apply(t)
    }

    pub fn value(&self) -> f32 {
        self.value_at(now_ms())
    }

    pub fn done_at(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.start_ms) >= self.duration_ms
    }

    pub fn done(&self) -> bool {
        self.done_at(now_ms())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_endpoints_and_monotonicity() {
        for easing in [
            Easing::Linear,
            Easing::OutCubic,
            Easing::InOutCubic,
            Easing::OutQuint,
            Easing::OutBack,
            Easing::OutElastic,
        ] {
            assert!((easing.apply(0.0) - 0.0).abs() < 1e-5, "{:?} at 0", easing);
            assert!((easing.apply(1.0) - 1.0).abs() < 1e-5, "{:?} at 1", easing);
            let mut prev = easing.apply(0.0);
            for step in 1..=20 {
                let v = easing.apply(step as f32 / 20.0);
                if matches!(easing, Easing::OutBack | Easing::OutElastic) {
                    // Overshooting curves may dip; only check the value is sane.
                    assert!(v > -0.5 && v < 1.5, "{:?} out of range", easing);
                } else {
                    assert!(v >= prev - 1e-5, "{:?} not monotonic at {}", easing, step);
                }
                prev = v;
            }
        }
    }

    #[test]
    fn anim_interpolates_and_finishes() {
        let anim = Anim {
            from: 0.0,
            to: 100.0,
            start_ms: 1000,
            duration_ms: 200,
            easing: Easing::Linear,
        };
        assert_eq!(anim.value_at(1000), 0.0);
        assert_eq!(anim.value_at(1100), 50.0);
        assert_eq!(anim.value_at(1200), 100.0);
        assert_eq!(anim.value_at(5000), 100.0);
        assert!(!anim.done_at(1199));
        assert!(anim.done_at(1200));
    }

    #[test]
    fn retarget_continues_from_current_value() {
        let mut anim = Anim {
            from: 0.0,
            to: 100.0,
            start_ms: 0,
            duration_ms: 100,
            easing: Easing::Linear,
        };
        // Pretend now is 50ms by testing the math directly.
        let mid = anim.value_at(50);
        assert_eq!(mid, 50.0);
        anim.start_ms = 0;
        anim.from = mid;
        anim.to = 0.0;
        assert_eq!(anim.value_at(0), 50.0, "continuous at the retarget instant");
        assert_eq!(anim.value_at(50), 25.0);
        assert_eq!(anim.value_at(100), 0.0);
    }
}
