//! Sending frames to the network (architecture: building block `output`).

use std::collections::BTreeMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use sacn::source::SacnSource;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::engine::{CHANNELS, EngineError, Frame};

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

/// sACN (ANSI E1.31).
pub mod e131 {
    /// UDP port of sACN.
    pub const PORT: u16 = 5568;
    /// Highest universe number.
    pub const MAX_UNIVERSE: u16 = 63999;
    /// Highest priority.
    pub const MAX_PRIORITY: u8 = 200;
}

/// Highest Art-Net Port-Address (15 bits).
pub const MAX_PORT_ADDRESS: u16 = 0x7fff;

/// Where the values of a universe go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    ArtNet {
        target: SocketAddr,
        port_address: u16,
    },
    Sacn {
        universe: u16,
        priority: u8,
        /// Unicast target; `None` sends to the multicast address of the universe.
        target: Option<SocketAddr>,
    },
    /// Art-Net by unicast to every listed node that listens to the
    /// Port-Address, by broadcast while none does.
    ArtNetAuto { port_address: u16 },
    /// Art-Net to several targets at once.
    ArtNetMany {
        targets: Vec<SocketAddr>,
        port_address: u16,
    },
}

/// A node of the node list and the Art-Net Port-Addresses it listens to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListeningNode {
    pub address: SocketAddr,
    pub port_addresses: Vec<u16>,
}

/// A route as devices show and enter it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "protocol")]
#[ts(export)]
pub enum RouteSetting {
    ArtNet {
        /// IPv4 address, optionally with `:port`.
        target: String,
        port_address: u16,
    },
    Sacn {
        universe: u16,
        priority: u8,
        /// IPv4 address, optionally with `:port`; `null` for multicast.
        target: Option<String>,
    },
    /// Art-Net to the listed nodes that listen to the Port-Address.
    ArtNetAuto { port_address: u16 },
    /// Art-Net to every one of several targets.
    ArtNetMany {
        /// IPv4 addresses, each optionally with `:port`.
        targets: Vec<String>,
        port_address: u16,
    },
}

fn check_port_address(port_address: u16) -> Result<(), EngineError> {
    if port_address > MAX_PORT_ADDRESS {
        return Err(EngineError(format!(
            "Art-Net universe {port_address} is outside 0 to {MAX_PORT_ADDRESS}"
        )));
    }
    Ok(())
}

/// A socket that sends from `local`, with broadcast and without blocking.
pub(crate) fn bind(local: Ipv4Addr) -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind((local, 0)).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("{local} is not an address of this computer: {e}"),
        )
    })?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}

/// Reads an IPv4 address with an optional port.
fn parse_target(text: &str, default_port: u16) -> Result<SocketAddr, EngineError> {
    let text = text.trim();
    if let Ok(addr) = text.parse::<SocketAddrV4>() {
        return Ok(addr.into());
    }
    text.parse::<Ipv4Addr>()
        .map(|ip| SocketAddr::from((ip, default_port)))
        .map_err(|_| EngineError(format!("'{text}' is not a valid network address")))
}

fn show_target(target: SocketAddr, default_port: u16) -> String {
    if target.port() == default_port {
        target.ip().to_string()
    } else {
        target.to_string()
    }
}

impl TryFrom<RouteSetting> for Route {
    type Error = EngineError;

    // @req FR-047
    fn try_from(setting: RouteSetting) -> Result<Self, EngineError> {
        match setting {
            RouteSetting::ArtNet {
                target,
                port_address,
            } => {
                check_port_address(port_address)?;
                Ok(Route::ArtNet {
                    target: parse_target(&target, artnet::PORT)?,
                    port_address,
                })
            }
            RouteSetting::Sacn {
                universe,
                priority,
                target,
            } => {
                if !(1..=e131::MAX_UNIVERSE).contains(&universe) {
                    return Err(EngineError(format!(
                        "sACN universe {universe} is outside 1 to {}",
                        e131::MAX_UNIVERSE
                    )));
                }
                if priority > e131::MAX_PRIORITY {
                    return Err(EngineError(format!(
                        "sACN priority {priority} is outside 0 to {}",
                        e131::MAX_PRIORITY
                    )));
                }
                let target = match target.as_deref().map(str::trim) {
                    None | Some("") => None,
                    Some(text) => Some(parse_target(text, e131::PORT)?),
                };
                Ok(Route::Sacn {
                    universe,
                    priority,
                    target,
                })
            }
            RouteSetting::ArtNetAuto { port_address } => {
                check_port_address(port_address)?;
                Ok(Route::ArtNetAuto { port_address })
            }
            RouteSetting::ArtNetMany {
                targets,
                port_address,
            } => {
                check_port_address(port_address)?;
                if targets.is_empty() {
                    return Err(EngineError("a universe needs at least one target".into()));
                }
                let targets = targets
                    .iter()
                    .map(|t| parse_target(t, artnet::PORT))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Route::ArtNetMany {
                    targets,
                    port_address,
                })
            }
        }
    }
}

impl From<&Route> for RouteSetting {
    fn from(route: &Route) -> Self {
        match route {
            Route::ArtNet {
                target,
                port_address,
            } => RouteSetting::ArtNet {
                target: show_target(*target, artnet::PORT),
                port_address: *port_address,
            },
            Route::Sacn {
                universe,
                priority,
                target,
            } => RouteSetting::Sacn {
                universe: *universe,
                priority: *priority,
                target: target.map(|t| show_target(t, e131::PORT)),
            },
            Route::ArtNetAuto { port_address } => RouteSetting::ArtNetAuto {
                port_address: *port_address,
            },
            Route::ArtNetMany {
                targets,
                port_address,
            } => RouteSetting::ArtNetMany {
                targets: targets
                    .iter()
                    .map(|&t| show_target(t, artnet::PORT))
                    .collect(),
                port_address: *port_address,
            },
        }
    }
}

/// The frame rates the operator can choose, in frames per second (FR-1180).
pub const FRAME_RATES: [u16; 4] = [25, 30, 40, 44];

/// After how many sends of the same values Sparse send pauses, and after how
/// long it sends them again (FR-1182, E1.31).
const SAME_SENDS: u8 = 3;
const KEEP_ALIVE: Duration = Duration::from_millis(900);

/// How the frames are sent; a setting of the server.
// @req FR-1180, FR-1182
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputSettings {
    /// Frames per second, one of [`FRAME_RATES`].
    pub frame_rate: u16,
    /// Whether unchanged universes are sent less often.
    pub sparse_send: bool,
}

impl Default for OutputSettings {
    fn default() -> Self {
        OutputSettings {
            frame_rate: 40,
            sparse_send: false,
        }
    }
}

impl OutputSettings {
    /// The time between two frames.
    pub fn frame_period(&self) -> Duration {
        Duration::from_secs(1) / u32::from(self.frame_rate.max(1))
    }
}

/// What a universe was sent last, for Sparse send.
#[derive(Debug)]
struct Sent {
    data: [u8; CHANNELS],
    /// How often in a row, at most [`SAME_SENDS`].
    times: u8,
    at: Instant,
}

/// Which universes Sparse send has to send.
#[derive(Debug, Default)]
struct Sparse {
    sent: BTreeMap<u16, Sent>,
}

impl Sparse {
    /// Whether `universe` with `data` is to be sent at `now`; if so, it
    /// counts as sent.
    // @req FR-1182
    fn due(&mut self, universe: u16, data: &[u8; CHANNELS], now: Instant) -> bool {
        match self.sent.get_mut(&universe) {
            Some(sent) if sent.data == *data => {
                if sent.times >= SAME_SENDS && now.saturating_duration_since(sent.at) < KEEP_ALIVE {
                    return false;
                }
                sent.times = (sent.times + 1).min(SAME_SENDS);
                sent.at = now;
                true
            }
            _ => {
                let sent = Sent {
                    data: *data,
                    times: 1,
                    at: now,
                };
                self.sent.insert(universe, sent);
                true
            }
        }
    }
}

/// Sends frames to the routes assigned to their universes.
pub struct Output {
    socket: UdpSocket,
    routes: BTreeMap<u16, Route>,
    listening: Vec<ListeningNode>,
    enabled: bool,
    sequence: u8,
    sacn: Option<SacnSource>,
    local: Ipv4Addr,
    frame_rate: u16,
    /// What was sent last, while Sparse send is on.
    sparse: Option<Sparse>,
    /// The packets the network refused, shared with the engine.
    refused: Arc<AtomicU64>,
}

impl std::fmt::Debug for Output {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Output")
            .field("routes", &self.routes)
            .finish()
    }
}

impl Output {
    pub fn new() -> io::Result<Self> {
        let socket = bind(Ipv4Addr::UNSPECIFIED)?;
        Ok(Self {
            socket,
            routes: BTreeMap::new(),
            listening: Vec::new(),
            enabled: true,
            sequence: 0,
            sacn: None,
            local: Ipv4Addr::UNSPECIFIED,
            frame_rate: OutputSettings::default().frame_rate,
            sparse: None,
            refused: Arc::default(),
        })
    }

    /// Sets the frame rate and Sparse send; a rate that is not offered
    /// keeps the previous one.
    // @req FR-1180, FR-1182
    pub fn set_settings(&mut self, settings: OutputSettings) {
        if FRAME_RATES.contains(&settings.frame_rate) {
            self.frame_rate = settings.frame_rate;
        }
        self.set_sparse_send(settings.sparse_send);
    }

    /// The frame rate and Sparse send.
    pub fn settings(&self) -> OutputSettings {
        OutputSettings {
            frame_rate: self.frame_rate,
            sparse_send: self.sparse.is_some(),
        }
    }

    pub(crate) fn set_sparse_send(&mut self, on: bool) {
        if on != self.sparse.is_some() {
            self.sparse = on.then(Sparse::default);
        }
    }

    /// The count of refused packets, which stays valid while this output
    /// sends on another thread.
    pub(crate) fn refused(&self) -> Arc<AtomicU64> {
        self.refused.clone()
    }

    /// Sends every universe afresh with the next frame, whatever Sparse send
    /// sent before.
    fn forget_sent(&mut self) {
        if let Some(sparse) = &mut self.sparse {
            sparse.sent.clear();
        }
    }

    /// Sends the given universe (counted from 1) to `route`.
    // @req FR-044
    pub fn assign(&mut self, universe: u16, route: Route) {
        self.forget_sent();
        if let Some(old) = self.routes.insert(universe, route) {
            self.end_sacn(&old);
        }
    }

    /// Stops sending the given universe.
    pub fn unassign(&mut self, universe: u16) {
        self.forget_sent();
        if let Some(old) = self.routes.remove(&universe) {
            self.end_sacn(&old);
        }
    }

    /// The route of every assigned universe.
    pub fn routes(&self) -> &BTreeMap<u16, Route> {
        &self.routes
    }

    /// Sends from the network interface with the local address `address`,
    /// or from every interface with `None`; refuses an address that is not
    /// one of this computer and keeps the previous one.
    // @req FR-045
    pub fn set_local_address(&mut self, address: Option<Ipv4Addr>) -> io::Result<()> {
        let local = address.unwrap_or(Ipv4Addr::UNSPECIFIED);
        let socket = bind(local)?;
        self.use_socket(socket, local);
        Ok(())
    }

    /// Sends from `socket`, which [`bind`] bound to `local`.
    pub(crate) fn use_socket(&mut self, socket: UdpSocket, local: Ipv4Addr) {
        self.socket = socket;
        self.local = local;
        // The sACN source starts again from the new address with its next frame.
        self.sacn = None;
        self.forget_sent();
    }

    /// The local address DMX is sent from; unspecified for every interface.
    pub fn local_address(&self) -> Ipv4Addr {
        self.local
    }

    /// The nodes of the node list with the Port-Addresses they listen to.
    // @req FR-133
    pub fn set_listening_nodes(&mut self, nodes: Vec<ListeningNode>) {
        if nodes != self.listening {
            self.listening = nodes;
            self.forget_sent();
        }
    }

    /// The Art-Net addresses the given universe is sent to: the listed nodes
    /// that listen to an automatic universe, or broadcast while none does.
    // @req FR-133, FR-137
    pub fn targets(&self, universe: u16) -> Vec<SocketAddr> {
        match self.routes.get(&universe) {
            Some(Route::ArtNet { target, .. }) => vec![*target],
            Some(Route::ArtNetMany { targets, .. }) => targets.clone(),
            Some(Route::ArtNetAuto { port_address }) => {
                let listening: Vec<SocketAddr> = self
                    .listening
                    .iter()
                    .filter(|n| n.port_addresses.contains(port_address))
                    .map(|n| n.address)
                    .collect();
                if listening.is_empty() {
                    vec![SocketAddr::from(([255, 255, 255, 255], artnet::PORT))]
                } else {
                    listening
                }
            }
            Some(Route::Sacn { target, .. }) => target.iter().copied().collect(),
            None => Vec::new(),
        }
    }

    /// Stops (`false`) or resumes (`true`) sending every universe; the
    /// values keep changing, the next frame after switching on carries them.
    // @req FR-136
    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled != self.enabled {
            self.enabled = enabled;
            self.forget_sent();
        }
    }

    /// Whether universes are sent.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Ends an sACN stream that no route uses any more, so receivers let go at once.
    fn end_sacn(&mut self, old: &Route) {
        let Route::Sacn { universe, .. } = *old else {
            return;
        };
        let still_used = self
            .routes
            .values()
            .any(|r| matches!(r, Route::Sacn { universe: u, .. } if *u == universe));
        if let (false, Some(source)) = (still_used, self.sacn.as_mut()) {
            let _ = source.terminate_stream(universe, 0);
        }
    }

    fn sacn_source(&mut self) -> io::Result<&mut SacnSource> {
        if self.sacn.is_none() {
            let source = SacnSource::with_ip("dmx-studio", SocketAddr::from((self.local, 0)))
                .map_err(io::Error::other)?;
            self.sacn = Some(source);
        }
        Ok(self.sacn.as_mut().expect("created above"))
    }

    /// Sends every assigned universe of the frame once.
    // @req FR-006, FR-007
    pub fn send(&mut self, frame: &Frame) -> io::Result<()> {
        self.send_at(frame, Instant::now())
    }

    /// Sends the frame at `now`: every assigned universe, or with Sparse
    /// send those that are due. The socket does not block: a packet the
    /// network refuses is counted and dropped.
    // @req FR-1182, FR-1183
    pub(crate) fn send_at(&mut self, frame: &Frame, now: Instant) -> io::Result<()> {
        if !self.enabled {
            return Ok(());
        }
        // Sequence 0 means "not used" in Art-Net, so it runs from 1 to 255.
        self.sequence = self.sequence % 255 + 1;
        let mut result = Ok(());
        let routes: Vec<(u16, Route)> = self.routes.iter().map(|(&u, r)| (u, r.clone())).collect();
        for (universe, route) in routes {
            let data = frame.universe(universe);
            if let Some(sparse) = &mut self.sparse
                && !sparse.due(universe, &data, now)
            {
                continue;
            }
            let sent = match route {
                Route::ArtNet {
                    target,
                    port_address,
                } => {
                    let packet = artnet::art_dmx(self.sequence, port_address, &data);
                    self.socket.send_to(&packet, target).map(|_| ())
                }
                Route::Sacn {
                    universe: sacn_universe,
                    priority,
                    target,
                } => self.send_sacn(sacn_universe, priority, target, &data),
                Route::ArtNetAuto { port_address } | Route::ArtNetMany { port_address, .. } => {
                    let packet = artnet::art_dmx(self.sequence, port_address, &data);
                    let mut sent = Ok(());
                    for target in self.targets(universe) {
                        if let Err(error) = self.socket.send_to(&packet, target) {
                            sent = Err(error);
                        }
                    }
                    sent
                }
            };
            if let Err(error) = sent {
                self.refused.fetch_add(1, Ordering::Relaxed);
                // Not sent, so it is due again with the next frame.
                if let Some(sparse) = &mut self.sparse {
                    sparse.sent.remove(&universe);
                }
                result = Err(error);
            }
        }
        result
    }

    fn send_sacn(
        &mut self,
        universe: u16,
        priority: u8,
        target: Option<SocketAddr>,
        data: &[u8; CHANNELS],
    ) -> io::Result<()> {
        let source = self.sacn_source()?;
        // Registering an already registered universe is refused; that is fine.
        let _ = source.register_universe(universe);
        let mut packet = [0u8; CHANNELS + 1];
        packet[1..].copy_from_slice(data);
        source
            .send(&[universe], &packet, Some(priority), target, None)
            .map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // @req FR-1182
    #[test]
    fn sparse_send_sends_the_same_values_three_times_and_then_about_once_a_second() {
        let mut sparse = Sparse::default();
        let start = Instant::now();
        let data = [7; CHANNELS];
        let sent: Vec<u64> = (0..120)
            .map(|frame| frame * 25)
            .filter(|&ms| sparse.due(1, &data, start + Duration::from_millis(ms)))
            .collect();
        assert_eq!(sent, [0, 25, 50, 950, 1850, 2750]);

        let changed = [8; CHANNELS];
        assert!(sparse.due(1, &changed, start + Duration::from_millis(3000)));
        assert!(sparse.due(1, &changed, start + Duration::from_millis(3025)));
    }
}
