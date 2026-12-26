// Helpers shared by the integration tests.
#![allow(dead_code)]

pub mod effects;
pub mod output;

use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dmx_studio::engine::{Attribute, FixtureType, Mode};

/// A fixture type with one mode whose channels are `channels`.
pub fn fixture_type(name: &str, channels: &[Attribute]) -> FixtureType {
    FixtureType {
        name: name.to_string(),
        modes: vec![Mode {
            name: "Standard".to_string(),
            channels: channels.to_vec(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A UDP socket on localhost that stands in for an Art-Net node.
pub fn node() -> (UdpSocket, SocketAddr) {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("bind test node");
    socket
        .set_read_timeout(Some(Duration::from_millis(500)))
        .expect("set timeout");
    let addr = socket.local_addr().expect("node address");
    (socket, addr)
}

/// Port-Address and channel data of an ArtDmx packet, or `None` for other packets.
pub fn parse_art_dmx(packet: &[u8]) -> Option<(u16, Vec<u8>)> {
    if packet.len() < 18 || &packet[..8] != b"Art-Net\0" || packet[8..10] != [0x00, 0x50] {
        return None;
    }
    let port_address = u16::from(packet[14]) | (u16::from(packet[15]) << 8);
    let length = (usize::from(packet[16]) << 8) | usize::from(packet[17]);
    Some((port_address, packet[18..18 + length].to_vec()))
}

/// Receives the next ArtDmx packet, or `None` after the read timeout.
pub fn receive_art_dmx(socket: &UdpSocket) -> Option<(u16, Vec<u8>)> {
    let mut buffer = [0u8; 1024];
    loop {
        let (length, _) = socket.recv_from(&mut buffer).ok()?;
        if let Some(packet) = parse_art_dmx(&buffer[..length]) {
            return Some(packet);
        }
    }
}

/// Discards the packets that are already waiting in the socket's buffer.
pub fn drain(socket: &UdpSocket) {
    socket.set_nonblocking(true).expect("non-blocking");
    let mut buffer = [0u8; 1024];
    while socket.recv_from(&mut buffer).is_ok() {}
    socket.set_nonblocking(false).expect("blocking");
}

/// Universe, priority and channel data of an E1.31 data packet, or `None`.
pub fn parse_sacn(packet: &[u8]) -> Option<(u16, u8, Vec<u8>)> {
    // Root layer: ACN packet identifier at bytes 4..16, vector 4 at 18..22.
    if packet.len() < 126 || &packet[4..16] != b"ASC-E1.17\0\0\0" {
        return None;
    }
    if packet[18..22] != [0, 0, 0, 4] {
        return None;
    }
    let priority = packet[108];
    let universe = u16::from_be_bytes([packet[113], packet[114]]);
    // Property values start with the start code at byte 125.
    if packet[125] != 0 {
        return None;
    }
    Some((universe, priority, packet[126..].to_vec()))
}

/// Receives the next E1.31 data packet, or `None` after the read timeout.
pub fn receive_sacn(socket: &UdpSocket) -> Option<(u16, u8, Vec<u8>)> {
    let mut buffer = [0u8; 1024];
    loop {
        let (length, _) = socket.recv_from(&mut buffer).ok()?;
        if let Some(packet) = parse_sacn(&buffer[..length]) {
            return Some(packet);
        }
    }
}

/// A path in the temporary folder that no other test uses; nothing is created.
pub fn temp_path(label: &str) -> PathBuf {
    // The clock alone is not enough: on macOS it counts in microseconds, so
    // two tests that start together got the same path.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "dmx-studio-test-{label}-{}-{nanos}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// A new, empty folder in the temporary folder.
pub fn temp_dir(label: &str) -> PathBuf {
    let path = temp_path(label);
    std::fs::create_dir_all(&path).expect("create temporary folder");
    path
}
