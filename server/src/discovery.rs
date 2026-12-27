//! Finds and watches the DMX nodes (architecture: building block `discovery`).
//!
//! Runs outside the engine thread (ADR-0031): it polls with ArtPoll, keeps
//! the node list, pings every listed node (ADR-0032) and warns about
//! universes whose route has no matching node.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use ts_rs::TS;

use crate::engine::{Command, EngineHandle, State};
use crate::output::{ListeningNode, RouteSetting};

/// Time between two polls, and between two pings of a node (Q-042).
pub const INTERVAL: Duration = Duration::from_secs(3);

/// Pings in a row without an answer after which a node is unreachable.
pub const MISSED_PINGS: u32 = 3;

/// UDP port on which Art-Net nodes answer ArtPoll.
pub const ART_NET_PORT: u16 = 6454;

/// How a node is recognised again (ADR-0031).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(export)]
pub enum NodeId {
    /// An Art-Net node: MAC address as `aa:bb:cc:dd:ee:ff` and bind index.
    ArtNet { mac: String, bind_index: u8 },
    /// A node added by its address.
    Address { address: String },
}

/// One node in the node list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Node {
    pub id: NodeId,
    pub name: String,
    /// IPv4 address of the node.
    pub address: String,
    /// Art-Net Port-Addresses the node outputs.
    pub port_addresses: Vec<u16>,
    pub reachable: bool,
    /// Round-trip time of the last answered ping in milliseconds.
    pub round_trip_ms: Option<f32>,
    /// Found by ArtPoll and not yet confirmed by the operator.
    pub new: bool,
}

/// Why the route of a universe has no matching node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum RouteWarning {
    /// No listed node at the target address is reachable.
    NoReachableNode,
    /// The node at the target address does not output the Port-Address.
    PortAddressNotOutput,
}

/// A warning shown at a universe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UniverseWarning {
    pub universe: u16,
    pub warning: RouteWarning,
}

/// Everything devices show about the nodes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NodeList {
    pub nodes: Vec<Node>,
    pub warnings: Vec<UniverseWarning>,
    /// `false` where the system refuses unprivileged ICMP (ADR-0032).
    pub ping_available: bool,
}

/// A node kept with the show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SavedNode {
    pub id: NodeId,
    pub name: String,
    pub address: String,
    pub port_addresses: Vec<u16>,
}

/// The nodes kept with the show: added by address or confirmed (FR-091).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SavedNodes {
    pub nodes: Vec<SavedNode>,
}

/// A refused request, with its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveryError(pub String);

impl std::fmt::Display for DiscoveryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Sends ICMP echo requests.
pub trait Pinger: Send + Sync + 'static {
    /// Round-trip time to `address`, or `None` without an answer in `timeout`.
    fn ping(&self, address: Ipv4Addr, timeout: Duration) -> Option<Duration>;

    /// Whether this system allows pinging at all.
    fn available(&self) -> bool {
        true
    }
}

/// Pings through the unprivileged ICMP interface of the system (ADR-0032).
///
/// The library for it is not approved yet, so this server cannot ping: the
/// constructor fails and the server uses [`NoPinger`] instead (ADR-0079).
pub struct IcmpPinger {
    _private: (),
}

impl IcmpPinger {
    /// Fails until an ICMP library is approved (ADR-0032, ADR-0079).
    pub fn new() -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "pinging needs an ICMP library that is not approved yet (ADR-0032)",
        ))
    }
}

impl Pinger for IcmpPinger {
    fn ping(&self, _address: Ipv4Addr, _timeout: Duration) -> Option<Duration> {
        None
    }
}

/// Used where the system cannot ping: an Art-Net node counts as reachable
/// while it answers ArtPoll, and the node list says that ping is not
/// available (ADR-0032).
pub struct NoPinger;

impl Pinger for NoPinger {
    fn ping(&self, _address: Ipv4Addr, _timeout: Duration) -> Option<Duration> {
        None
    }

    fn available(&self) -> bool {
        false
    }
}

/// Where and how often the discovery polls.
#[derive(Clone, Debug)]
pub struct Config {
    /// Where ArtPoll is sent: the broadcast address of each network.
    pub poll_targets: Vec<SocketAddr>,
    /// Local address for ArtPoll and ArtPollReply.
    pub listen: SocketAddr,
    pub interval: Duration,
}

impl Config {
    /// Polls the broadcast address of every connected IPv4 network that the
    /// system names without a library (ADR-0079), and the limited broadcast
    /// address, which reaches the network of the default route everywhere.
    // @req FR-085
    pub fn for_connected_networks() -> io::Result<Self> {
        let mut targets = vec![SocketAddr::from((Ipv4Addr::BROADCAST, ART_NET_PORT))];
        for (network, netmask) in connected_networks() {
            let target = SocketAddr::from((broadcast_address(network, netmask), ART_NET_PORT));
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
        Ok(Self {
            poll_targets: targets,
            listen: SocketAddr::from((Ipv4Addr::UNSPECIFIED, ART_NET_PORT)),
            interval: INTERVAL,
        })
    }
}

/// The connected IPv4 networks with their netmask, read from the routing
/// table on Linux; empty where the system offers no such file.
fn connected_networks() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    std::fs::read_to_string("/proc/net/route")
        .map(|table| parse_route_table(&table))
        .unwrap_or_default()
}

/// The networks of a Linux routing table (`/proc/net/route`): every route
/// without a gateway, except the default route and loopback.
fn parse_route_table(table: &str) -> Vec<(Ipv4Addr, Ipv4Addr)> {
    let hex = |text: &str| u32::from_str_radix(text, 16).ok();
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let (destination, gateway, mask) = (
                hex(fields.get(1)?)?,
                hex(fields.get(2)?)?,
                hex(fields.get(7)?)?,
            );
            // The file prints the address bytes in network order read as a
            // number of this computer.
            let destination = Ipv4Addr::from(destination.to_ne_bytes());
            let mask = Ipv4Addr::from(mask.to_ne_bytes());
            (gateway == 0 && !mask.is_unspecified() && !destination.is_loopback())
                .then_some((destination, mask))
        })
        .collect()
}

/// The broadcast address of the network of `address` with `netmask`.
// @req FR-085
pub fn broadcast_address(address: Ipv4Addr, netmask: Ipv4Addr) -> Ipv4Addr {
    Ipv4Addr::from(u32::from(address) | !u32::from(netmask))
}

/// What an ArtPollReply says about a node.
#[derive(Clone, Debug, PartialEq)]
struct Reply {
    id: NodeId,
    name: String,
    address: Ipv4Addr,
    port_addresses: Vec<u16>,
}

/// The ArtPoll packet (Art-Net 4): ask every node to answer, no diagnostics.
fn art_poll() -> Vec<u8> {
    let mut packet = Vec::with_capacity(14);
    packet.extend_from_slice(b"Art-Net\0");
    packet.extend_from_slice(&[0x00, 0x20]); // OpPoll, little-endian
    packet.extend_from_slice(&[0, 14]); // protocol version 14
    packet.extend_from_slice(&[0, 0]); // flags, diagnostics priority
    packet
}

fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

/// Reads an ArtPollReply; `None` for every other packet.
// @req FR-085
fn parse_reply(packet: &[u8]) -> Option<Reply> {
    if packet.len() < 207 || &packet[..8] != b"Art-Net\0" || packet[8..10] != [0x00, 0x21] {
        return None;
    }
    let address = Ipv4Addr::new(packet[10], packet[11], packet[12], packet[13]);
    let short = text(&packet[26..44]);
    let long = text(&packet[44..108]);
    let name = if short.is_empty() { long } else { short };
    let net = u16::from(packet[18] & 0x7f);
    let sub_net = u16::from(packet[19] & 0x0f);
    let ports = usize::from(packet[173]).min(4);
    let port_addresses = (0..ports)
        .filter(|&i| packet[174 + i] & 0x80 != 0)
        .map(|i| (net << 8) | (sub_net << 4) | u16::from(packet[190 + i] & 0x0f))
        .collect();
    let mac = packet[201..207]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":");
    let bind_index = packet.get(211).copied().filter(|&b| b != 0).unwrap_or(1);
    Some(Reply {
        id: NodeId::ArtNet { mac, bind_index },
        name,
        address,
        port_addresses,
    })
}

/// One node with what the discovery knows about its answers.
#[derive(Clone, Debug)]
struct Entry {
    node: Node,
    /// Whether the node has answered a ping since it was listed.
    pinged: bool,
    /// Pings in a row without an answer since the last answer.
    missed_pings: u32,
    /// Whether the node has answered ArtPoll since it was listed.
    replied: bool,
    /// Polls in a row without a reply since the last reply.
    missed_polls: u32,
}

impl Entry {
    fn new(node: Node) -> Self {
        Self {
            node,
            pinged: false,
            missed_pings: 0,
            replied: false,
            missed_polls: 0,
        }
    }

    /// Reachable while it answers pings or, where ping is not available or
    /// not answered, ArtPoll (ADR-0032).
    // @req FR-087
    fn update_reachable(&mut self) {
        let by_ping = self.pinged && self.missed_pings < MISSED_PINGS;
        let by_poll = self.replied && self.missed_polls < MISSED_PINGS;
        self.node.reachable = by_ping || by_poll;
        if !by_ping {
            self.node.round_trip_ms = None;
        }
    }
}

/// The node list and the routes it is compared with.
struct Inner {
    entries: Vec<Entry>,
    routes: Vec<(u16, RouteSetting)>,
    ping_available: bool,
}

impl Inner {
    fn position(&self, id: &NodeId) -> Option<usize> {
        self.entries.iter().position(|e| &e.node.id == id)
    }

    // @req FR-085, FR-088
    fn on_reply(&mut self, reply: Reply) {
        let address = reply.address.to_string();
        let index = self.position(&reply.id).or_else(|| {
            // A node added by its address that turns out to be an Art-Net
            // node keeps its entry (ADR-0031).
            self.entries.iter().position(|e| {
                matches!(e.node.id, NodeId::Address { .. }) && e.node.address == address
            })
        });
        let index = match index {
            Some(index) => index,
            None => {
                self.entries.push(Entry::new(Node {
                    id: reply.id.clone(),
                    name: String::new(),
                    address: address.clone(),
                    port_addresses: Vec::new(),
                    reachable: false,
                    round_trip_ms: None,
                    new: true,
                }));
                self.entries.len() - 1
            }
        };
        let entry = &mut self.entries[index];
        entry.node.id = reply.id;
        entry.node.name = reply.name;
        entry.node.address = address;
        entry.node.port_addresses = reply.port_addresses;
        entry.replied = true;
        entry.missed_polls = 0;
        entry.update_reachable();
    }

    /// The warnings of every routed universe (FR-090, Q-330).
    // @req FR-090
    fn warnings(&self) -> Vec<UniverseWarning> {
        self.routes
            .iter()
            .filter_map(|(universe, route)| {
                self.warning(route).map(|warning| UniverseWarning {
                    universe: *universe,
                    warning,
                })
            })
            .collect()
    }

    fn warning(&self, route: &RouteSetting) -> Option<RouteWarning> {
        match route {
            RouteSetting::ArtNet {
                target,
                port_address,
            } => self.target_warning(target, *port_address),
            RouteSetting::ArtNetMany {
                targets,
                port_address,
            } => targets
                .iter()
                .find_map(|t| self.target_warning(t, *port_address)),
            RouteSetting::ArtNetAuto { port_address } => self.listening_warning(*port_address),
            RouteSetting::Sacn {
                target: Some(target),
                ..
            } => {
                let ip = ip_of(target)?;
                (!self.reachable_at(ip).any(|_| true)).then_some(RouteWarning::NoReachableNode)
            }
            RouteSetting::Sacn { target: None, .. } => None,
        }
    }

    fn reachable_at(&self, ip: Ipv4Addr) -> impl Iterator<Item = &Node> {
        let address = ip.to_string();
        self.entries
            .iter()
            .map(|e| &e.node)
            .filter(move |n| n.reachable && n.address == address)
    }

    /// For a broadcast target: whether a reachable node outputs the
    /// Port-Address at all.
    fn listening_warning(&self, port_address: u16) -> Option<RouteWarning> {
        let listening = self
            .entries
            .iter()
            .any(|e| e.node.reachable && e.node.port_addresses.contains(&port_address));
        (!listening).then_some(RouteWarning::NoReachableNode)
    }

    fn target_warning(&self, target: &str, port_address: u16) -> Option<RouteWarning> {
        let ip = ip_of(target)?;
        if ip.is_broadcast() || ip.octets()[3] == 255 {
            return self.listening_warning(port_address);
        }
        let reachable: Vec<&Node> = self.reachable_at(ip).collect();
        if reachable.is_empty() {
            return Some(RouteWarning::NoReachableNode);
        }
        // A node added by its address does not say what it outputs.
        let known: Vec<&&Node> = reachable
            .iter()
            .filter(|n| matches!(n.id, NodeId::ArtNet { .. }))
            .collect();
        let outputs = known.is_empty()
            || known
                .iter()
                .any(|n| n.port_addresses.contains(&port_address));
        (!outputs).then_some(RouteWarning::PortAddressNotOutput)
    }

    fn list(&self) -> NodeList {
        NodeList {
            nodes: self.entries.iter().map(|e| e.node.clone()).collect(),
            warnings: self.warnings(),
            ping_available: self.ping_available,
        }
    }

    /// The reachable nodes with the Port-Addresses they output, for the
    /// automatic Art-Net targets (FR-133).
    fn listening(&self) -> Vec<ListeningNode> {
        self.entries
            .iter()
            .filter(|e| e.node.reachable && !e.node.port_addresses.is_empty())
            .filter_map(|e| {
                let ip: Ipv4Addr = e.node.address.parse().ok()?;
                Some(ListeningNode {
                    address: SocketAddr::from((ip, ART_NET_PORT)),
                    port_addresses: e.node.port_addresses.clone(),
                })
            })
            .collect()
    }
}

/// The IPv4 address of a target as devices enter it, with or without port.
fn ip_of(target: &str) -> Option<Ipv4Addr> {
    let target = target.trim();
    target
        .parse::<std::net::SocketAddrV4>()
        .map(|a| *a.ip())
        .or_else(|_| target.parse::<Ipv4Addr>())
        .ok()
}

/// Reads an address that the operator entered.
fn parse_address(address: &str) -> Result<Ipv4Addr, DiscoveryError> {
    address.trim().parse::<Ipv4Addr>().map_err(|_| {
        DiscoveryError(format!(
            "'{}' is not a valid network address",
            address.trim()
        ))
    })
}

/// State shared by the threads of a running discovery and its handles.
struct Shared {
    inner: Mutex<Inner>,
    list: watch::Sender<Arc<NodeList>>,
    engine: EngineHandle,
    listening: Mutex<Vec<ListeningNode>>,
}

impl Shared {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends the node list to every device if it changed, and the listening
    /// nodes to the output.
    // @req FR-087, NFR-014, FR-133
    fn publish(&self, inner: &Inner) {
        let list = inner.list();
        self.list.send_if_modified(|current| {
            if **current == list {
                false
            } else {
                *current = Arc::new(list);
                true
            }
        });
        let listening = inner.listening();
        let mut sent = self
            .listening
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *sent != listening {
            sent.clone_from(&listening);
            self.engine
                .send(Command::SetListeningNodes { nodes: listening });
        }
    }
}

/// Commands and the node list of a running discovery.
#[derive(Clone)]
pub struct DiscoveryHandle {
    shared: Arc<Shared>,
}

impl DiscoveryHandle {
    /// The node list, updated on every change.
    pub fn nodes(&self) -> watch::Receiver<Arc<NodeList>> {
        self.shared.list.subscribe()
    }

    /// Adds a node by its IPv4 address.
    // @req FR-086
    pub fn add(&self, address: &str) -> Result<(), DiscoveryError> {
        let ip = parse_address(address)?;
        let address = ip.to_string();
        let mut inner = self.shared.inner();
        if let Some(entry) = inner.entries.iter_mut().find(|e| e.node.address == address) {
            entry.node.new = false;
        } else {
            inner.entries.push(Entry::new(Node {
                id: NodeId::Address {
                    address: address.clone(),
                },
                name: address.clone(),
                address,
                port_addresses: Vec::new(),
                reachable: false,
                round_trip_ms: None,
                new: false,
            }));
        }
        self.shared.publish(&inner);
        Ok(())
    }

    /// Confirms a node found by ArtPoll, so it is no longer shown as new.
    // @req FR-088
    pub fn confirm(&self, id: &NodeId) -> Result<(), DiscoveryError> {
        let mut inner = self.shared.inner();
        let index = inner
            .position(id)
            .ok_or_else(|| DiscoveryError("the node list has no such node".into()))?;
        inner.entries[index].node.new = false;
        self.shared.publish(&inner);
        Ok(())
    }

    /// The nodes to keep with the show.
    // @req FR-091
    pub fn saved(&self) -> SavedNodes {
        SavedNodes {
            nodes: self
                .shared
                .inner()
                .entries
                .iter()
                .filter(|e| !e.node.new)
                .map(|e| SavedNode {
                    id: e.node.id.clone(),
                    name: e.node.name.clone(),
                    address: e.node.address.clone(),
                    port_addresses: e.node.port_addresses.clone(),
                })
                .collect(),
        }
    }
}

/// A running discovery; stops when dropped.
pub struct Discovery {
    handle: DiscoveryHandle,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Discovery {
    pub fn handle(&self) -> DiscoveryHandle {
        self.handle.clone()
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// How long the threads wait at most before they look at `stop` again.
const SLICE: Duration = Duration::from_millis(20);

/// The routes of the published state, by universe.
fn routes_of(state: &State) -> Vec<(u16, RouteSetting)> {
    state
        .universes
        .iter()
        .filter_map(|u| u.route.clone().map(|r| (u.universe, r)))
        .collect()
}

/// Starts the discovery with the nodes kept with the show.
// @req FR-085, FR-087, FR-090, FR-091
pub fn spawn(
    config: Config,
    pinger: Arc<dyn Pinger>,
    engine: EngineHandle,
    saved: SavedNodes,
) -> io::Result<Discovery> {
    let socket = UdpSocket::bind(config.listen)?;
    socket.set_broadcast(true)?;
    socket.set_read_timeout(Some(SLICE))?;
    let receiver = socket.try_clone()?;

    let entries = saved
        .nodes
        .into_iter()
        .map(|n| {
            Entry::new(Node {
                id: n.id,
                name: n.name,
                address: n.address,
                port_addresses: n.port_addresses,
                reachable: false,
                round_trip_ms: None,
                new: false,
            })
        })
        .collect();
    let mut state = engine.state();
    let inner = Inner {
        entries,
        routes: routes_of(&state.borrow_and_update()),
        ping_available: pinger.available(),
    };
    let (list, _) = watch::channel(Arc::new(inner.list()));
    let shared = Arc::new(Shared {
        inner: Mutex::new(inner),
        list,
        engine,
        listening: Mutex::new(Vec::new()),
    });
    let stop = Arc::new(AtomicBool::new(false));

    let receiving = {
        let (shared, stop) = (shared.clone(), stop.clone());
        thread::Builder::new()
            .name("discovery-receive".into())
            .spawn(move || {
                // @req NFR-106
                crate::threads::lower_priority();
                let mut buffer = [0u8; 1024];
                while !stop.load(Ordering::Relaxed) {
                    let Ok((length, _)) = receiver.recv_from(&mut buffer) else {
                        continue;
                    };
                    if let Some(reply) = parse_reply(&buffer[..length]) {
                        let mut inner = shared.inner();
                        inner.on_reply(reply);
                        shared.publish(&inner);
                    }
                }
            })?
    };

    let ticking = {
        let (shared, stop) = (shared.clone(), stop.clone());
        thread::Builder::new()
            .name("discovery-poll".into())
            .spawn(move || {
                crate::threads::lower_priority();
                let poll = art_poll();
                let timeout = config.interval.min(Duration::from_secs(1));
                let mut next = Instant::now();
                while !stop.load(Ordering::Relaxed) {
                    // @req FR-090
                    if state.has_changed().unwrap_or(false) {
                        let routes = routes_of(&state.borrow_and_update());
                        let mut inner = shared.inner();
                        inner.routes = routes;
                        shared.publish(&inner);
                    }
                    let now = Instant::now();
                    if now < next {
                        thread::sleep(SLICE.min(next - now));
                        continue;
                    }
                    // Polls keep their rhythm; a late round does not push
                    // the following ones back.
                    next = (next + config.interval).max(now);
                    tick(
                        &shared,
                        &socket,
                        &poll,
                        &config.poll_targets,
                        &*pinger,
                        timeout,
                    );
                }
            })?
    };

    Ok(Discovery {
        handle: DiscoveryHandle { shared },
        stop,
        threads: vec![receiving, ticking],
    })
}

/// One round: count the polls without a reply, poll again and ping every
/// listed node.
// @req FR-085, FR-087
fn tick(
    shared: &Shared,
    socket: &UdpSocket,
    poll: &[u8],
    targets: &[SocketAddr],
    pinger: &dyn Pinger,
    timeout: Duration,
) {
    let addresses: Vec<Option<Ipv4Addr>> = {
        let mut inner = shared.inner();
        for entry in &mut inner.entries {
            if entry.replied {
                entry.missed_polls += 1;
            }
        }
        inner
            .entries
            .iter()
            .map(|e| e.node.address.parse().ok())
            .collect()
    };
    for target in targets {
        if let Err(error) = socket.send_to(poll, target) {
            // A network that went away is no reason to stop polling others.
            let _ = error;
        }
    }
    let answers: Vec<(Ipv4Addr, Option<Duration>)> = if pinger.available() {
        addresses
            .into_iter()
            .flatten()
            .map(|ip| (ip, pinger.ping(ip, timeout)))
            .collect()
    } else {
        Vec::new()
    };
    let mut inner = shared.inner();
    for (ip, answer) in answers {
        let address = ip.to_string();
        for entry in inner
            .entries
            .iter_mut()
            .filter(|e| e.node.address == address)
        {
            match answer {
                Some(rtt) => {
                    entry.pinged = true;
                    entry.missed_pings = 0;
                    entry.node.round_trip_ms = Some(rtt.as_secs_f32() * 1000.0);
                }
                None => entry.missed_pings = entry.missed_pings.saturating_add(1),
            }
        }
    }
    for entry in &mut inner.entries {
        entry.update_reachable();
    }
    shared.publish(&inner);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linux_routing_table_names_the_connected_networks() {
        let table = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
                     eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
                     eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n";
        assert_eq!(
            parse_route_table(table),
            vec![(
                Ipv4Addr::new(192, 168, 1, 0),
                Ipv4Addr::new(255, 255, 255, 0)
            )]
        );
    }
}
