//! Whether an output flashes more than 3 times per second between low and
//! high (US-606): a flash is a rise of at least half the range.
//!
//! @req FR-838

/// The swing, in percent of the full range, that counts as a change between
/// low and high.
const SWING: f32 = 50.0;
/// More than 3 per second: this many rises within [`SPAN`].
const RISES: usize = 4;
/// In seconds; below 1 so that exactly 3 per second stays quiet although the
/// frames do not fall on the exact times.
const SPAN: f64 = 0.95;
/// The warning goes this long after the last rise, in seconds.
const HOLD: f64 = 1.0;

/// Watches the value of one output on one fixture.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FlashWatch {
    seen: bool,
    high: bool,
    /// The lowest value since the last fall, or the highest since the last rise.
    extreme: f32,
    /// The times of the last rises, the newest last.
    rises: [f64; RISES],
    count: usize,
}

impl FlashWatch {
    /// Takes the value in percent at the time `t` in seconds.
    pub(crate) fn see(&mut self, t: f64, value: f32) {
        if !self.seen {
            self.seen = true;
            self.high = value >= SWING;
            self.extreme = value;
        } else if self.high {
            self.extreme = self.extreme.max(value);
            if self.extreme - value >= SWING {
                self.high = false;
                self.extreme = value;
            }
        } else {
            self.extreme = self.extreme.min(value);
            if value - self.extreme >= SWING {
                self.high = true;
                self.extreme = value;
                self.rises.rotate_left(1);
                self.rises[RISES - 1] = t;
                self.count = RISES.min(self.count + 1);
            }
        }
    }

    pub(crate) fn flashing(&self, t: f64) -> bool {
        let newest = self.rises[RISES - 1];
        self.count == RISES && newest - self.rises[0] < SPAN && t - newest < HOLD
    }
}
