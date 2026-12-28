//! What each device is sent of the state, and how much (ADR-0170): one
//! numbered snapshot per published state shared by all devices, per device
//! the changes since what it got last, and the bytes that went to it.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde_json::Value;
use tokio::sync::watch;
use tokio::time::Instant;
use ts_rs::TS;

use crate::changes::{Change, changes};
use crate::engine::State;
use crate::web::ServerMessage;

/// At most one state update per device in this time (FR-1504).
const UPDATE_EVERY: Duration = Duration::from_millis(50);

/// After this time without a full state a device gets one (FR-1503).
const FULL_EVERY: Duration = Duration::from_secs(10);

/// The span of the bytes per second of [`Traffic`] (FR-1507).
const RATE_OVER: Duration = Duration::from_secs(10);

/// One published state with its number.
pub(crate) struct Snapshot {
    seq: u64,
    pub(crate) state: Arc<State>,
    value: Value,
    /// The message with the full state.
    full: Arc<str>,
    /// The message with the changes from an earlier number to this one, built
    /// once for all devices in step; `None` where the full state is shorter.
    from: Mutex<HashMap<u64, Update>>,
}

/// What takes a device from one snapshot to another.
#[derive(Clone)]
enum Update {
    Nothing,
    Changes(Arc<str>),
    Full,
}

/// Numbers the published states of one run of the server.
pub(crate) struct Publisher {
    /// Different for every run, so that no change of an earlier one applies.
    run: u32,
    last: Mutex<Option<Arc<Snapshot>>>,
}

impl Default for Publisher {
    fn default() -> Self {
        // Keyed at random per process, so that runs do not repeat a number.
        let run = RandomState::new().hash_one(SystemTime::now());
        Publisher {
            run: run as u32,
            last: Mutex::new(None),
        }
    }
}

impl Publisher {
    /// The snapshot of the state the engine published last.
    // @req FR-1500, FR-1501
    fn latest(&self, states: &watch::Receiver<Arc<State>>) -> Arc<Snapshot> {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let state = states.borrow().clone();
        if let Some(snapshot) = last.as_ref()
            && Arc::ptr_eq(&snapshot.state, &state)
        {
            return snapshot.clone();
        }
        let seq = last.as_ref().map_or(0, |s| s.seq) + 1;
        // Parsed from the text, so that numbers read as in the full state.
        let text = serde_json::to_string(state.as_ref()).expect("states serialise");
        let value = serde_json::from_str(&text).expect("states parse");
        let full = format!(
            r#"{{"type":"State","run":{},"seq":{seq},"state":{text}}}"#,
            self.run
        );
        let snapshot = Arc::new(Snapshot {
            seq,
            state,
            value,
            full: full.into(),
            from: Mutex::default(),
        });
        *last = Some(snapshot.clone());
        snapshot
    }

    fn update(&self, from: &Snapshot, to: &Snapshot) -> Update {
        let mut built = to.from.lock().unwrap_or_else(PoisonError::into_inner);
        built
            .entry(from.seq)
            .or_insert_with(|| match changes(&from.value, &to.value) {
                None => Update::Full,
                Some(list) if list.is_empty() => Update::Nothing,
                Some(list) => Update::Changes(self.message(from.seq, to.seq, list)),
            })
            .clone()
    }

    fn message(&self, from: u64, to: u64, changes: Vec<Change>) -> Arc<str> {
        let message = ServerMessage::StateChanges {
            run: self.run,
            from,
            to,
            changes,
        };
        serde_json::to_string(&message)
            .expect("messages serialise")
            .into()
    }
}

/// What one device has of the state.
pub(crate) struct Feed {
    publisher: Arc<Publisher>,
    /// Whether the device applies changes; others get full states only.
    applies: bool,
    sent: Arc<Snapshot>,
    sent_at: Instant,
    full_at: Instant,
    pending: bool,
    full_wanted: bool,
}

impl Feed {
    /// The feed of a new device and the full state it gets first.
    // @req FR-1501
    pub(crate) fn new(
        publisher: Arc<Publisher>,
        states: &watch::Receiver<Arc<State>>,
        applies: bool,
    ) -> (Self, Arc<str>) {
        let sent = publisher.latest(states);
        let text = sent.full.clone();
        let now = Instant::now();
        let feed = Feed {
            publisher,
            applies,
            sent,
            sent_at: now,
            full_at: now,
            pending: false,
            full_wanted: false,
        };
        (feed, text)
    }

    /// The state changed.
    pub(crate) fn changed(&mut self) {
        self.pending = true;
    }

    /// The device asks for the full state.
    // @req FR-1501, FR-1502
    pub(crate) fn want_full(&mut self) {
        self.full_wanted = true;
        self.pending = true;
    }

    /// When the next update is due.
    // @req FR-1503, FR-1504
    pub(crate) fn due(&self) -> Instant {
        let earliest = self.sent_at + UPDATE_EVERY;
        if self.pending {
            earliest
        } else {
            earliest.max(self.full_at + FULL_EVERY)
        }
    }

    /// What to send now, if anything, with whether it is a full state.
    // @req FR-1500, FR-1503
    pub(crate) fn take(
        &mut self,
        states: &watch::Receiver<Arc<State>>,
    ) -> Option<(Arc<str>, bool)> {
        let now = Instant::now();
        let next = self.publisher.latest(states);
        let full = self.full_wanted || now >= self.full_at + FULL_EVERY;
        let update = if full || (!self.applies && next.seq != self.sent.seq) {
            Update::Full
        } else if next.seq == self.sent.seq {
            Update::Nothing
        } else {
            self.publisher.update(&self.sent, &next)
        };
        self.pending = false;
        self.full_wanted = false;
        let message = match update {
            // The device stays at what it got last.
            Update::Nothing => None,
            Update::Changes(text) => {
                self.sent = next;
                Some((text, false))
            }
            Update::Full => {
                self.full_at = now;
                self.sent = next;
                Some((self.sent.full.clone(), true))
            }
        };
        if message.is_some() {
            self.sent_at = now;
        }
        message
    }
}

/// What the server sent to one device (FR-1507).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DeviceTraffic {
    /// The device ID, or a number for a device that did not name itself.
    pub name: String,
    /// Whether this is the device that asks.
    pub own: bool,
    /// Bytes per second over the last 10 s.
    pub bytes_per_s: u32,
    /// The full states sent since it connected.
    pub full_states: u32,
}

struct Meter {
    name: Option<String>,
    since: Instant,
    sent: VecDeque<(Instant, usize)>,
    full_states: u32,
}

impl Meter {
    fn forget_old(&mut self, now: Instant) {
        while self
            .sent
            .front()
            .is_some_and(|&(at, _)| now.duration_since(at) > RATE_OVER)
        {
            self.sent.pop_front();
        }
    }
}

/// The bytes sent to the connected devices.
#[derive(Default)]
pub(crate) struct Traffic {
    devices: Mutex<BTreeMap<u64, Meter>>,
}

impl Traffic {
    fn with(&self, change: impl FnOnce(&mut BTreeMap<u64, Meter>)) {
        change(&mut self.devices.lock().unwrap_or_else(PoisonError::into_inner));
    }

    pub(crate) fn join(&self, device: u64) {
        self.with(|devices| {
            devices.insert(
                device,
                Meter {
                    name: None,
                    since: Instant::now(),
                    sent: VecDeque::new(),
                    full_states: 0,
                },
            );
        });
    }

    pub(crate) fn leave(&self, device: u64) {
        self.with(|devices| drop(devices.remove(&device)));
    }

    pub(crate) fn name(&self, device: u64, name: &str) {
        self.with(|devices| {
            if let Some(meter) = devices.get_mut(&device) {
                meter.name = Some(name.to_string());
            }
        });
    }

    // @req FR-1507
    pub(crate) fn sent(&self, device: u64, bytes: usize, full_state: bool) {
        self.with(|devices| {
            if let Some(meter) = devices.get_mut(&device) {
                let now = Instant::now();
                meter.forget_old(now);
                meter.sent.push_back((now, bytes));
                meter.full_states += u32::from(full_state);
            }
        });
    }

    // @req FR-1507
    pub(crate) fn report(&self, own: u64) -> Vec<DeviceTraffic> {
        let mut report = Vec::new();
        self.with(|devices| {
            let now = Instant::now();
            for (&device, meter) in devices.iter_mut() {
                meter.forget_old(now);
                let bytes: usize = meter.sent.iter().map(|&(_, bytes)| bytes).sum();
                let span = now
                    .duration_since(meter.since)
                    .clamp(Duration::from_secs(1), RATE_OVER);
                report.push(DeviceTraffic {
                    name: meter
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("Device {device}")),
                    own: device == own,
                    bytes_per_s: (bytes as f64 / span.as_secs_f64()) as u32,
                    full_states: meter.full_states,
                });
            }
        });
        report
    }
}
