//! The arithmetic of fades (architecture: building block `engine`).

use std::time::{Duration, Instant};

use crate::engine::Curve;

/// The share (0 to 1) of a fade `curve` reached after the share `progress`
/// of the fade time.
// @req FR-111
pub fn curve_share(curve: Curve, progress: f32) -> f32 {
    let p = progress.clamp(0.0, 1.0);
    match curve {
        Curve::Linear => p,
        Curve::SCurve => p * p * (3.0 - 2.0 * p),
    }
}

/// The value of a fade from `from` to `to` that waits `delay` and then
/// takes `duration`, `elapsed` after its start.
// @req FR-110, FR-111
pub fn fade_point(
    from: f32,
    to: f32,
    delay: Duration,
    duration: Duration,
    curve: Curve,
    elapsed: Duration,
) -> f32 {
    if elapsed < delay {
        return from;
    }
    let running = elapsed - delay;
    if duration.is_zero() || running >= duration {
        return to;
    }
    let share = curve_share(curve, running.as_secs_f32() / duration.as_secs_f32());
    from + (to - from) * share
}

/// A value that changes linearly from `from` to `to` over `duration` from
/// `start`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramp {
    pub from: f32,
    pub to: f32,
    pub start: Instant,
    pub duration: Duration,
}

impl Ramp {
    /// A value of `value` from `now` on.
    pub fn fixed(value: f32, now: Instant) -> Self {
        Ramp {
            from: value,
            to: value,
            start: now,
            duration: Duration::ZERO,
        }
    }

    /// From the value at `now` to `to` over `duration`.
    pub fn towards(&self, to: f32, now: Instant, duration: Duration) -> Self {
        Ramp {
            from: self.at(now),
            to,
            start: now,
            duration,
        }
    }

    /// The value at `now`.
    pub fn at(&self, now: Instant) -> f32 {
        if now <= self.start {
            return if self.duration.is_zero() && now == self.start {
                self.to
            } else {
                self.from
            };
        }
        let elapsed = now - self.start;
        if elapsed >= self.duration {
            return self.to;
        }
        let share = elapsed.as_secs_f32() / self.duration.as_secs_f32();
        self.from + (self.to - self.from) * share
    }

    /// Whether the value has reached its end at `now`.
    pub fn done(&self, now: Instant) -> bool {
        now >= self.start + self.duration
    }
}
