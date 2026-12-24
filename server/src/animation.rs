//! The arithmetic of animations: shapes, steps, spread and fades
//! (architecture: building block `engine`, ADR-0030, ADR-0048).

use std::time::{Duration, Instant};

use crate::engine::{Curve, Rgb, Shape, Spread};

/// The value of `shape` at `phase` (0 to 1) of its cycle, from 0 to 1.
// @req FR-016
pub fn shape_value(shape: Shape, phase: f32) -> f32 {
    let p = phase.rem_euclid(1.0);
    match shape {
        Shape::Sine => 0.5 - 0.5 * (p * std::f32::consts::TAU).cos(),
        Shape::Sawtooth => p,
        Shape::Triangle => 1.0 - (2.0 * p - 1.0).abs(),
        Shape::Square => {
            if p < 0.5 {
                1.0
            } else {
                0.0
            }
        }
        // Four held random levels per cycle; device chains take a new value
        // each cycle from their own seed (Q-258).
        // @req FR-462
        Shape::Random => {
            let step = (p * 4.0).floor() as u32;
            let mut x = u64::from(step).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5DEE_CE66;
            x ^= x >> 31;
            x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x ^= x >> 27;
            (x >> 40) as f32 / (1u64 << 24) as f32
        }
    }
}

/// The colour of a step animation through `colours` at `phase` (0 to 1):
/// each step holds its colour, then spends the share `transition` of the
/// step changing to the next one.
// @req FR-100
pub fn step_colour(colours: &[Rgb], transition: f32, phase: f32) -> Option<Rgb> {
    let count = colours.len();
    if count == 0 {
        return None;
    }
    let position = phase.rem_euclid(1.0) * count as f32;
    let index = (position.floor() as usize).min(count - 1);
    let within = position - index as f32;
    let transition = transition.clamp(0.0, 1.0);
    let hold = 1.0 - transition;
    let from = colours[index];
    if within < hold || transition <= 0.0 {
        return Some(from);
    }
    let to = colours[(index + 1) % count];
    let t = (within - hold) / transition;
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Some(Rgb {
        red: mix(from.red, to.red),
        green: mix(from.green, to.green),
        blue: mix(from.blue, to.blue),
    })
}

/// By which share of the cycle each of `count` fixtures follows the leading
/// one, in the order `spread` with `offset` between neighbours. "Mirrored"
/// lets the second half mirror the first (Q-197); `seed` fixes the random
/// order while the animation runs.
// @req FR-018
pub fn lags(spread: Spread, count: usize, offset: f32, seed: u64) -> Vec<f32> {
    let last = count.saturating_sub(1);
    let distance = |i: usize| i.min(last - i);
    let furthest = (0..count).map(distance).max().unwrap_or(0);
    let steps: Vec<usize> = match spread {
        Spread::Forward => (0..count).collect(),
        Spread::Reverse => (0..count).map(|i| last - i).collect(),
        Spread::CentreOut => (0..count).map(|i| furthest - distance(i)).collect(),
        Spread::OutsideIn | Spread::Mirrored => (0..count).map(distance).collect(),
        Spread::Random => shuffled(count, seed),
    };
    steps.into_iter().map(|s| s as f32 * offset).collect()
}

/// The positions 0 to `count - 1` in an order that depends only on `seed`.
fn shuffled(count: usize, seed: u64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    let mut state = seed | 1;
    for i in (1..count).rev() {
        // xorshift64
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    order
}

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
