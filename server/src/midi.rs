//! Links from the buttons and faders of MIDI controllers to functions
//! (FR-031 to FR-033, ADR-0078). The browser reads the controller with Web
//! MIDI and sends the linked function as the normal command; the server keeps
//! the links in the show, so that every device and a reconnected controller
//! use the same links.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::engine::EngineError;
use crate::layouts::Link;

/// The kind of MIDI message a button or fader sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum MidiKind {
    /// Note on and note off, sent by most buttons and pads.
    Note,
    /// Control change, sent by faders, knobs and some buttons.
    ControlChange,
}

/// One button or fader of a MIDI controller: the controller by its name, so
/// that it is known again when it is connected again (FR-033), the MIDI
/// channel from 1 to 16 and the note or controller number from 0 to 127.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MidiInput {
    pub device: String,
    pub kind: MidiKind,
    pub channel: u8,
    pub number: u8,
}

/// A button or fader linked to a function, which is what a control can link
/// to (FR-031).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MidiLink {
    pub input: MidiInput,
    pub link: Link,
}

/// Checks that the input names its controller and has a channel from 1 to 16
/// and a number from 0 to 127.
// @req FR-031
pub fn check(input: &MidiInput) -> Result<(), EngineError> {
    if input.device.trim().is_empty() {
        return Err(EngineError(
            "a MIDI link needs the name of its controller".into(),
        ));
    }
    if !(1..=16).contains(&input.channel) {
        return Err(EngineError(format!(
            "MIDI channel {} does not exist; channels are 1 to 16",
            input.channel
        )));
    }
    if input.number > 127 {
        return Err(EngineError(format!(
            "MIDI number {} does not exist; numbers are 0 to 127",
            input.number
        )));
    }
    Ok(())
}
