//! The steps that pick and spread fixtures (FR-829, FR-830) and the steps
//! that act over time (FR-831). A memory value that was never set is not a
//! number. Nothing allocates (NFR-070).
//!
//! @req FR-829, FR-830, FR-831

use super::StepKind;
use super::plan::Moment;

/// The beats of a bar.
const BAR: f64 = 4.0;
/// The values a Delay step remembers.
const SAMPLES: usize = 128;

/// The memory values that a step of this kind keeps per fixture.
pub(super) fn memories(kind: StepKind) -> usize {
    match kind {
        StepKind::Clock | StepKind::Random | StepKind::Smooth => 1,
        StepKind::Hold | StepKind::Trigger | StepKind::Envelope => 3,
        // The place of the next sample, their number, and time and value of
        // each.
        StepKind::Delay => 2 + 2 * SAMPLES,
        _ => 0,
    }
}

// @req FR-829
pub(super) fn pattern(kind: u8, size: f32, invert: bool, at: &Moment) -> f32 {
    let size = (size.round() as usize).max(1);
    let picked = match kind {
        0 => at.i.is_multiple_of(2),
        1 => at.i % 2 == 1,
        2 => at.i.is_multiple_of(size),
        3 => at.i < at.n.div_ceil(2),
        _ => (at.i / size).is_multiple_of(2),
    };
    f32::from(u8::from(picked != invert))
}

/// The phase of the fixture: `phase` offset by its share of `amount` along
/// the order, which repeats in each wing.
// @req FR-830
pub(super) fn spread(
    phase: f32,
    mirrored: bool,
    along: usize,
    amount: f32,
    wings: f32,
    at: &Moment,
) -> f32 {
    let rank = at.ranks.map_or(at.i, |r| r[along.min(2)]);
    let n = at.n.max(1);
    let size = n.div_ceil((wings.round() as usize).clamp(1, n));
    let place = rank % size;
    let (place, parts) = if mirrored {
        (place.min(size - 1 - place), size.div_ceil(2))
    } else {
        (place, size)
    };
    (phase + amount * place as f32 / parts as f32).rem_euclid(1.0)
}

/// The beat on which beats and bars fall.
fn grid(at: &Moment) -> f64 {
    at.grid.unwrap_or(at.beat)
}

/// Keeps a value until the next beat, bar or trigger.
// @req FR-831
pub(super) fn hold(memory: &mut [f64], value: f32, when: u8, trigger: bool, at: &Moment) -> f32 {
    let [held, boundary, before, ..] = memory else {
        return value;
    };
    let take = if when >= 2 {
        let edge = trigger && *before != 1.0;
        *before = f64::from(u8::from(trigger));
        edge
    } else {
        let length = if when == 0 { 1.0 } else { BAR };
        let now = (grid(at) / length + 1e-9).floor();
        let passed = *boundary != now;
        *boundary = now;
        passed
    };
    if take || held.is_nan() {
        *held = f64::from(value);
    }
    *held as f32
}

/// The value of `time` beats or seconds earlier. A long delay keeps fewer
/// values per second.
// @req FR-831
pub(super) fn delay(memory: &mut [f64], value: f32, time: f64, beats: bool, at: &Moment) -> f32 {
    let [next, count, samples @ ..] = memory else {
        return value;
    };
    let now = if beats { at.beat } else { at.t };
    let (mut head, mut kept) = if count.is_nan() {
        (0, 0)
    } else {
        (*next as usize, *count as usize)
    };
    let newest = (head + SAMPLES - 1) % SAMPLES;
    if kept > 0 && now <= samples[2 * newest] {
        // The same frame again with another value.
        samples[2 * newest + 1] = f64::from(value);
    } else if kept == 0 || now - samples[2 * newest] >= time / (SAMPLES - 2) as f64 - 1e-9 {
        samples[2 * head] = now;
        samples[2 * head + 1] = f64::from(value);
        head = (head + 1) % SAMPLES;
        kept = (kept + 1).min(SAMPLES);
        *next = head as f64;
        *count = kept as f64;
    }
    if time <= 0.0 {
        return value;
    }
    let target = now - time + 1e-9;
    let mut found = value;
    for back in 1..=kept {
        let place = (head + SAMPLES - back) % SAMPLES;
        found = samples[2 * place + 1] as f32;
        if samples[2 * place] <= target {
            break;
        }
    }
    found
}

/// On for one frame on each beat or bar, or when `value` passes `level`.
// @req FR-831
pub(super) fn trigger(memory: &mut [f64], value: f32, every: u8, level: f32, at: &Moment) -> f32 {
    let [pulse, boundary, before, ..] = memory else {
        return 0.0;
    };
    let (now, fires) = if every >= 2 {
        let fires = *before < f64::from(level) && value >= level;
        *before = f64::from(value);
        (at.t, fires)
    } else {
        let length = if every == 0 { 1.0 } else { BAR };
        let beats = grid(at) / length + 1e-9;
        let now = beats.floor();
        // At the start only if the start falls on the beat.
        let fires = if boundary.is_nan() {
            beats - now <= at.dbeat / length + 1e-9
        } else {
            *boundary != now
        };
        *boundary = now;
        (grid(at), fires)
    };
    // The pulse holds while the same frame is run again.
    if fires {
        *pulse = now;
    }
    f32::from(u8::from(*pulse == now))
}

/// A rise, hold and fall, in seconds, each time the switch turns on.
// @req FR-831
pub(super) fn envelope(memory: &mut [f64], on: bool, times: [f32; 3], at: &Moment) -> f32 {
    let [before, start, level, ..] = memory else {
        return 0.0;
    };
    let [attack, hold, release] = times.map(f64::from);
    if on && *before != 1.0 {
        // A hit during the last one rises from where that one is.
        let from = if level.is_nan() { 0.0 } else { *level };
        *start = at.t - from * attack;
    }
    *before = f64::from(u8::from(on));
    if start.is_nan() {
        return 0.0;
    }
    let passed = at.t - *start + 1e-9;
    let value = if passed < attack {
        passed / attack
    } else if passed <= attack + hold + 2e-9 {
        1.0
    } else if passed < attack + hold + release {
        1.0 - (passed - attack - hold) / release
    } else {
        0.0
    };
    *level = value;
    value as f32
}
