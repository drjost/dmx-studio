//! Show state and frame computation (architecture: building block `engine`).
//!
//! One thread owns the engine (ADR-0012). Other blocks send commands through
//! an [`EngineHandle`] and watch the published [`State`].

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, watch};
use ts_rs::TS;

use crate::library;
use crate::output::{Output, Route, RouteSetting};

/// Number of channels in one DMX universe.
pub const CHANNELS: usize = 512;

/// Time between two frames: 40 frames per second.
pub const FRAME_PERIOD: Duration = Duration::from_millis(25);

/// A controllable property of a fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Attribute {
    Intensity,
    Red,
    Green,
    Blue,
    White,
    Zoom,
    Focus,
    Iris,
}

/// A level from 0 to 100 %.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Percent(pub f32);

impl Percent {
    /// The DMX value of this level, rounded to the nearest step.
    pub fn to_dmx(self) -> u8 {
        let clamped = self.0.clamp(0.0, 100.0);
        (clamped / 100.0 * 255.0).round() as u8
    }
}

/// One channel layout of a fixture type, one attribute per channel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Mode {
    pub name: String,
    pub channels: Vec<Attribute>,
}

/// A fixture description from the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FixtureType {
    pub name: String,
    pub modes: Vec<Mode>,
}

/// Identifies a fixture in the show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FixtureId(pub u32);

/// A fixture patched into the show.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Fixture {
    pub id: FixtureId,
    pub name: String,
    pub type_name: String,
    pub mode: String,
    /// Universe, counted from 1.
    pub universe: u16,
    /// Start address, 1 to 512.
    pub address: u16,
    /// The attribute of each channel, starting at `address`.
    pub channels: Vec<Attribute>,
}

/// Why the engine refused a change.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct EngineError(pub String);

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Channel values of every universe for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    universes: BTreeMap<u16, [u8; CHANNELS]>,
}

impl Frame {
    /// The 512 channel values of a universe (counted from 1); zeros if unused.
    pub fn universe(&self, universe: u16) -> [u8; CHANNELS] {
        self.universes
            .get(&universe)
            .copied()
            .unwrap_or([0; CHANNELS])
    }

    /// The universes that carry at least one fixture or set channel, ascending.
    pub fn universes(&self) -> Vec<u16> {
        self.universes.keys().copied().collect()
    }
}

/// The show and the values set by the operator.
#[derive(Debug, Default)]
pub struct Engine {
    fixtures: Vec<Fixture>,
    values: HashMap<(FixtureId, Attribute), Percent>,
    next_id: u32,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a fixture of the given type and mode to the show.
    // @req FR-001
    pub fn add_fixture(
        &mut self,
        name: &str,
        fixture_type: &FixtureType,
        mode: &str,
        universe: u16,
        address: u16,
    ) -> Result<FixtureId, EngineError> {
        let channels = fixture_type
            .modes
            .iter()
            .find(|m| m.name == mode)
            .map(|m| m.channels.clone())
            .ok_or_else(|| {
                EngineError(format!(
                    "fixture type '{}' has no mode '{mode}'",
                    fixture_type.name
                ))
            })?;
        if universe == 0 {
            return Err(EngineError("universes are counted from 1".into()));
        }
        let last = usize::from(address) + channels.len().max(1) - 1;
        if address == 0 || last > CHANNELS {
            return Err(EngineError(format!(
                "address {address} does not fit {} channel(s) into the universe",
                channels.len()
            )));
        }
        self.next_id += 1;
        let id = FixtureId(self.next_id);
        self.fixtures.push(Fixture {
            id,
            name: name.to_string(),
            type_name: fixture_type.name.clone(),
            mode: mode.to_string(),
            universe,
            address,
            channels,
        });
        Ok(id)
    }

    /// The fixtures of the show in the order they were added.
    pub fn fixtures(&self) -> &[Fixture] {
        &self.fixtures
    }

    /// Sets an attribute on every given fixture that has it.
    // @req FR-004
    pub fn set(&mut self, fixtures: &[FixtureId], attribute: Attribute, level: Percent) {
        for fixture in self.fixtures.iter().filter(|f| fixtures.contains(&f.id)) {
            if fixture.channels.contains(&attribute) {
                self.values.insert((fixture.id, attribute), level);
            }
        }
    }

    /// The level of an attribute of a fixture, if one was set.
    pub fn level(&self, fixture: FixtureId, attribute: Attribute) -> Option<Percent> {
        self.values.get(&(fixture, attribute)).copied()
    }

    /// Computes the channel values of the next frame.
    // @req FR-004
    pub fn frame(&self) -> Frame {
        let mut frame = Frame::default();
        for fixture in &self.fixtures {
            let data = frame
                .universes
                .entry(fixture.universe)
                .or_insert([0; CHANNELS]);
            for (offset, attribute) in fixture.channels.iter().enumerate() {
                let channel = fixture.address + offset as u16;
                if let Some(level) = self.values.get(&(fixture.id, *attribute)) {
                    data[usize::from(channel) - 1] = level.to_dmx();
                }
            }
        }
        frame
    }
}

/// A change sent to a running engine.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Set {
        fixtures: Vec<FixtureId>,
        attribute: Attribute,
        level: Percent,
    },
    AddFixture {
        name: String,
        type_name: String,
        mode: String,
        universe: u16,
        address: u16,
    },
    /// Sends a universe to a route, or stops sending it with `None`.
    Assign { universe: u16, route: Option<Route> },
}

/// A fixture with the levels set on it, as devices show it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct FixtureState {
    #[serde(flatten)]
    #[ts(flatten)]
    pub fixture: Fixture,
    /// Level in percent per attribute that was set.
    pub levels: BTreeMap<Attribute, f32>,
}

/// The output setting of a universe, as devices show it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct UniverseState {
    pub universe: u16,
    pub route: Option<RouteSetting>,
}

/// Everything a device shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct State {
    pub fixture_types: Vec<FixtureType>,
    pub fixtures: Vec<FixtureState>,
    /// Universes that carry fixtures or are assigned to an output.
    pub universes: Vec<UniverseState>,
}

enum Message {
    Command(Command, Option<oneshot::Sender<Result<(), EngineError>>>),
    Stop,
}

/// Sends commands to a running engine and watches its state.
#[derive(Clone, Debug)]
pub struct EngineHandle {
    messages: mpsc::Sender<Message>,
    state: watch::Receiver<Arc<State>>,
}

impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Message::Command(c, _) => write!(f, "Command({c:?})"),
            Message::Stop => f.write_str("Stop"),
        }
    }
}

impl EngineHandle {
    /// Queues a command for the next frame.
    pub fn send(&self, command: Command) {
        let _ = self.messages.send(Message::Command(command, None));
    }

    /// Queues a command and waits until the engine has applied or refused it.
    pub async fn execute(&self, command: Command) -> Result<(), EngineError> {
        let (reply, result) = oneshot::channel();
        self.messages
            .send(Message::Command(command, Some(reply)))
            .map_err(|_| EngineError("the engine has stopped".into()))?;
        result
            .await
            .unwrap_or_else(|_| Err(EngineError("the engine has stopped".into())))
    }

    /// The state that devices show; changes when the engine applies a command.
    pub fn state(&self) -> watch::Receiver<Arc<State>> {
        self.state.clone()
    }
}

/// An engine running on its own thread, sending 40 frames per second.
#[derive(Debug)]
pub struct Running {
    handle: EngineHandle,
    thread: JoinHandle<()>,
}

impl Running {
    /// Queues a command for the next frame.
    pub fn send(&self, command: Command) {
        self.handle.send(command);
    }

    /// A handle for other blocks.
    pub fn handle(&self) -> EngineHandle {
        self.handle.clone()
    }

    /// Stops the engine thread and waits for it.
    pub fn stop(self) {
        let _ = self.handle.messages.send(Message::Stop);
        let _ = self.thread.join();
    }
}

/// Starts the engine thread that sends every frame through `output`.
// @req NFR-001, NFR-002
pub fn spawn(engine: Engine, output: Output) -> Running {
    let (messages, inbox) = mpsc::channel();
    let mut worker = Worker {
        engine,
        output,
        types: library::builtin(),
        state: None,
    };
    let (publish, state) = watch::channel(Arc::new(worker.state()));
    worker.state = Some(publish);
    let thread = thread::Builder::new()
        .name("engine".into())
        .spawn(move || worker.run(&inbox))
        .expect("start the engine thread");
    Running {
        handle: EngineHandle { messages, state },
        thread,
    }
}

struct Worker {
    engine: Engine,
    output: Output,
    types: Vec<FixtureType>,
    state: Option<watch::Sender<Arc<State>>>,
}

impl Worker {
    /// Sends a frame every period, whether or not devices are connected.
    // @req FR-010
    fn run(&mut self, inbox: &mpsc::Receiver<Message>) {
        let mut next = Instant::now();
        loop {
            let mut changed = false;
            loop {
                match inbox.try_recv() {
                    Ok(Message::Command(command, reply)) => {
                        let result = self.apply(command);
                        changed |= result.is_ok();
                        if let Some(reply) = reply {
                            let _ = reply.send(result);
                        }
                    }
                    Ok(Message::Stop) | Err(mpsc::TryRecvError::Disconnected) => return,
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            let frame = self.engine.frame();
            // A failed send is repeated with the next frame; nothing to do here.
            let _ = self.output.send(&frame);
            if changed && let Some(publish) = &self.state {
                publish.send_replace(Arc::new(self.state()));
            }
            next += FRAME_PERIOD;
            let now = Instant::now();
            if next > now {
                thread::sleep(next - now);
            } else {
                next = now;
            }
        }
    }

    fn apply(&mut self, command: Command) -> Result<(), EngineError> {
        match command {
            Command::Set {
                fixtures,
                attribute,
                level,
            } => {
                self.engine.set(&fixtures, attribute, level);
                Ok(())
            }
            Command::AddFixture {
                name,
                type_name,
                mode,
                universe,
                address,
            } => {
                let fixture_type = self
                    .types
                    .iter()
                    .find(|t| t.name == type_name)
                    .ok_or_else(|| EngineError(format!("unknown fixture type '{type_name}'")))?;
                self.engine
                    .add_fixture(&name, fixture_type, &mode, universe, address)
                    .map(|_| ())
            }
            Command::Assign { universe, route } => {
                if universe == 0 {
                    return Err(EngineError("universes are counted from 1".into()));
                }
                match route {
                    Some(route) => self.output.assign(universe, route),
                    None => self.output.unassign(universe),
                }
                Ok(())
            }
        }
    }

    fn state(&self) -> State {
        let fixtures = self
            .engine
            .fixtures()
            .iter()
            .map(|f| FixtureState {
                fixture: f.clone(),
                levels: f
                    .channels
                    .iter()
                    .filter_map(|&a| self.engine.level(f.id, a).map(|l| (a, l.0)))
                    .collect(),
            })
            .collect();
        let mut numbers: Vec<u16> = self.engine.fixtures().iter().map(|f| f.universe).collect();
        numbers.extend(self.output.routes().keys());
        numbers.sort_unstable();
        numbers.dedup();
        let universes = numbers
            .into_iter()
            .map(|universe| UniverseState {
                universe,
                route: self.output.routes().get(&universe).map(RouteSetting::from),
            })
            .collect();
        State {
            fixture_types: self.types.clone(),
            fixtures,
            universes,
        }
    }
}
