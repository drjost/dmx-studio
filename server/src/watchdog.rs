//! Sends the fallback look when the engine stops computing frames
//! (architecture: building block `watchdog`, ADR-0024).
//!
//! The watchdog runs on its own thread with its own socket and shares no
//! lock with the engine: it only reads the engine's heartbeat counter and
//! receives copies of the frames and of the fallback look over a channel.

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::engine::{FRAME_PERIOD, Frame, HangOutput, next_frame_at};
use crate::output::{Output, Route, e131};

/// How long the heartbeat may stand still before the engine counts as hung:
/// 20 frames, so that a short stall does not flash the fallback look (R-13).
pub const HANG_THRESHOLD: Duration = Duration::from_millis(500);

/// What the engine tells the watchdog.
#[derive(Clone, Debug)]
pub enum Update {
    /// The routes and what to send on a hang; sent when they change.
    Setup {
        routes: BTreeMap<u16, Route>,
        fallback: Option<Frame>,
        hang_output: HangOutput,
        /// Whether the operator has the DMX output switched on (FR-136).
        enabled: bool,
        /// The time between two frames at the chosen rate (FR-1180).
        period: Duration,
    },
    /// The frame the engine has just computed.
    Frame(Arc<Frame>),
}

/// A running watchdog; stops when dropped.
#[derive(Debug)]
pub struct Watchdog {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watchdog {
    /// Starts watching `heartbeat`, with the frames and settings from `updates`.
    // @req FR-070, FR-071, FR-083, NFR-013
    pub fn start(heartbeat: Arc<AtomicU64>, updates: mpsc::Receiver<Update>) -> io::Result<Self> {
        let mut output = Output::new()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let thread = thread::Builder::new()
            .name("watchdog".into())
            .spawn(move || {
                let mut watched = Watched::default();
                let mut beat = heartbeat.load(Ordering::Acquire);
                let mut last_beat = Instant::now();
                let mut next = Instant::now();
                while !stopping.load(Ordering::Relaxed) {
                    // The same fixed schedule as the engine: a late wake-up is
                    // made up, so the fallback look keeps the frame rate.
                    let now = Instant::now();
                    next = next_frame_at(next, now, watched.period.unwrap_or(FRAME_PERIOD));
                    if next > now {
                        thread::sleep(next - now);
                    }
                    while let Ok(update) = updates.try_recv() {
                        watched.apply(update, &mut output);
                    }
                    let now = heartbeat.load(Ordering::Acquire);
                    if now != beat {
                        beat = now;
                        last_beat = Instant::now();
                    } else if last_beat.elapsed() >= HANG_THRESHOLD {
                        // A failed send is repeated with the next frame.
                        let _ = output.send(&watched.on_hang());
                    }
                }
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The watchdog's own copy of what the engine last told it.
#[derive(Default)]
struct Watched {
    routes: BTreeMap<u16, Route>,
    fallback: Option<Frame>,
    hang_output: HangOutput,
    last: Arc<Frame>,
    period: Option<Duration>,
}

impl Watched {
    fn apply(&mut self, update: Update, output: &mut Output) {
        match update {
            Update::Setup {
                routes,
                fallback,
                hang_output,
                enabled,
                period,
            } => {
                self.period = Some(period);
                // While the operator has the output off, a hang sends nothing either.
                output.set_enabled(enabled);
                let raise = fallback.is_some();
                if routes != self.routes || raise != self.fallback.is_some() {
                    for universe in self.routes.keys() {
                        if !routes.contains_key(universe) {
                            output.unassign(*universe);
                        }
                    }
                    for (universe, route) in &routes {
                        output.assign(*universe, hang_route(route, raise));
                    }
                    self.routes = routes;
                }
                self.fallback = fallback;
                self.hang_output = hang_output;
            }
            Update::Frame(frame) => self.last = frame,
        }
    }

    /// The frame to send while the engine hangs.
    fn on_hang(&self) -> Frame {
        match (&self.fallback, self.hang_output) {
            (Some(fallback), _) => fallback.clone(),
            (None, HangOutput::Hold) => self.last.as_ref().clone(),
            (None, HangOutput::Zero) => Frame::default(),
        }
    }
}

/// The route the watchdog sends on: with a fallback look, an sACN universe
/// goes out one priority higher, at most 200, so that a receiver that
/// merges by priority takes the fallback look at once.
// @req FR-093
fn hang_route(route: &Route, fallback: bool) -> Route {
    match route {
        Route::Sacn {
            universe,
            priority,
            target,
        } if fallback => Route::Sacn {
            universe: *universe,
            priority: priority.saturating_add(1).min(e131::MAX_PRIORITY),
            target: *target,
        },
        other => other.clone(),
    }
}
