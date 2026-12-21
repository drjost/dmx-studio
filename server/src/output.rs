//! Sending frames to the network (architecture: building block `output`).
//!
//! Interface stubs for US-001; the behaviour follows with the implementation.

use std::io;
use std::net::SocketAddr;

use crate::engine::{CHANNELS, Frame};

/// Art-Net 4 packets.
pub mod artnet {
    use super::CHANNELS;

    /// Encodes an ArtDmx packet with all 512 channels.
    pub fn art_dmx(_sequence: u8, _port_address: u16, _data: &[u8; CHANNELS]) -> Vec<u8> {
        todo!("FR-006")
    }
}

/// Where the values of a universe go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    ArtNet {
        target: SocketAddr,
        port_address: u16,
    },
}

/// Sends frames to the routes assigned to their universes.
#[derive(Debug)]
pub struct Output {}

impl Output {
    pub fn new() -> io::Result<Self> {
        todo!("FR-006")
    }

    /// Sends the given universe (counted from 1) to `route`.
    pub fn assign(&mut self, _universe: u16, _route: Route) {
        todo!("FR-006")
    }

    /// Sends every assigned universe of the frame once.
    pub fn send(&mut self, _frame: &Frame) -> io::Result<()> {
        todo!("FR-006")
    }
}
