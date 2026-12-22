//! Sending frames to the network (architecture: building block `output`).

use std::collections::BTreeMap;
use std::io;
use std::net::{SocketAddr, UdpSocket};

use crate::engine::{CHANNELS, Frame};

/// Art-Net 4 packets.
pub mod artnet {
    use super::CHANNELS;

    /// UDP port of Art-Net.
    pub const PORT: u16 = 6454;

    /// Encodes an ArtDmx packet with all 512 channels.
    // @req FR-006
    pub fn art_dmx(sequence: u8, port_address: u16, data: &[u8; CHANNELS]) -> Vec<u8> {
        let mut packet = Vec::with_capacity(18 + CHANNELS);
        packet.extend_from_slice(b"Art-Net\0");
        packet.extend_from_slice(&[0x00, 0x50]); // OpDmx, low byte first
        packet.extend_from_slice(&[0, 14]); // protocol version
        packet.push(sequence);
        packet.push(0); // physical
        packet.push((port_address & 0xff) as u8); // SubUni
        packet.push(((port_address >> 8) & 0x7f) as u8); // Net
        packet.extend_from_slice(&(CHANNELS as u16).to_be_bytes());
        packet.extend_from_slice(data);
        packet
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
pub struct Output {
    socket: UdpSocket,
    routes: BTreeMap<u16, Route>,
    sequence: u8,
}

impl Output {
    pub fn new() -> io::Result<Self> {
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.set_broadcast(true)?;
        Ok(Self {
            socket,
            routes: BTreeMap::new(),
            sequence: 0,
        })
    }

    /// Sends the given universe (counted from 1) to `route`.
    pub fn assign(&mut self, universe: u16, route: Route) {
        self.routes.insert(universe, route);
    }

    /// Sends every assigned universe of the frame once.
    // @req FR-006
    pub fn send(&mut self, frame: &Frame) -> io::Result<()> {
        // Sequence 0 means "not used" in Art-Net, so it runs from 1 to 255.
        self.sequence = self.sequence % 255 + 1;
        let mut result = Ok(());
        for (&universe, route) in &self.routes {
            let Route::ArtNet {
                target,
                port_address,
            } = route;
            let packet = artnet::art_dmx(self.sequence, *port_address, &frame.universe(universe));
            if let Err(error) = self.socket.send_to(&packet, target) {
                result = Err(error);
            }
        }
        result
    }
}
