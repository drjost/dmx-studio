//! Show state and frame computation (architecture: building block `engine`).
//!
//! Interface stubs for US-001; the behaviour follows with the implementation.

use crate::output::Output;

/// Number of channels in one DMX universe.
pub const CHANNELS: usize = 512;

/// A controllable property of a fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Attribute {
    Intensity,
    Zoom,
    Focus,
    Iris,
}

/// A level from 0 to 100 %.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Percent(pub f32);

/// One channel layout of a fixture type, one attribute per channel.
#[derive(Clone, Debug, PartialEq)]
pub struct Mode {
    pub name: String,
    pub channels: Vec<Attribute>,
}

/// A fixture description from the library.
#[derive(Clone, Debug, PartialEq)]
pub struct FixtureType {
    pub name: String,
    pub modes: Vec<Mode>,
}

/// Identifies a fixture in the show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FixtureId(pub u32);

/// A fixture patched into the show.
#[derive(Clone, Debug, PartialEq)]
pub struct Fixture {
    pub id: FixtureId,
    pub name: String,
    pub type_name: String,
    pub mode: String,
    /// Universe, counted from 1.
    pub universe: u16,
    /// Start address, 1 to 512.
    pub address: u16,
}

/// Why the engine refused a change.
#[derive(Debug, PartialEq)]
pub struct EngineError(pub String);

/// Channel values of every universe for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {}

impl Frame {
    /// The 512 channel values of a universe (counted from 1); zeros if unused.
    pub fn universe(&self, _universe: u16) -> [u8; CHANNELS] {
        todo!("US-001")
    }

    /// The universes that carry at least one fixture, in ascending order.
    pub fn universes(&self) -> Vec<u16> {
        todo!("US-001")
    }
}

/// The show and the values set by the operator.
#[derive(Debug, Default)]
pub struct Engine {}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a fixture of the given type and mode to the show.
    pub fn add_fixture(
        &mut self,
        _name: &str,
        _fixture_type: &FixtureType,
        _mode: &str,
        _universe: u16,
        _address: u16,
    ) -> Result<FixtureId, EngineError> {
        todo!("FR-001")
    }

    /// The fixtures of the show in the order they were added.
    pub fn fixtures(&self) -> &[Fixture] {
        todo!("FR-001")
    }

    /// Sets an attribute on every given fixture that has it.
    pub fn set(&mut self, _fixtures: &[FixtureId], _attribute: Attribute, _level: Percent) {
        todo!("FR-004")
    }

    /// Computes the channel values of the next frame.
    pub fn frame(&self) -> Frame {
        todo!("FR-004")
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
}

/// An engine running on its own thread, sending 40 frames per second.
#[derive(Debug)]
pub struct Running {}

impl Running {
    /// Queues a command for the next frame.
    pub fn send(&self, _command: Command) {
        todo!("US-001")
    }

    /// Stops the engine thread and waits for it.
    pub fn stop(self) {
        todo!("US-001")
    }
}

/// Starts the engine thread that sends every frame through `output`.
pub fn spawn(_engine: Engine, _output: Output) -> Running {
    todo!("NFR-001")
}
