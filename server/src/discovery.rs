//! Finds and watches the DMX nodes (architecture: building block `discovery`).
//!
//! Runs outside the engine thread (ADR-0031): it polls with ArtPoll, keeps
//! the node list, pings every listed node (ADR-0032) and warns about
//! universes whose route has no matching node.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use ts_rs::TS;

use crate::engine::EngineHandle;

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
pub struct IcmpPinger {
    _private: (),
}

impl IcmpPinger {
    pub fn new() -> io::Result<Self> {
        todo!("not implemented yet")
    }
}

impl Pinger for IcmpPinger {
    fn ping(&self, _address: Ipv4Addr, _timeout: Duration) -> Option<Duration> {
        todo!("not implemented yet")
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
    /// Polls the broadcast address of every connected IPv4 network.
    pub fn for_connected_networks() -> io::Result<Self> {
        todo!("not implemented yet")
    }
}

/// The broadcast address of the network of `address` with `netmask`.
pub fn broadcast_address(_address: Ipv4Addr, _netmask: Ipv4Addr) -> Ipv4Addr {
    todo!("not implemented yet")
}

/// Commands and the node list of a running discovery.
#[derive(Clone)]
pub struct DiscoveryHandle {
    _private: (),
}

impl DiscoveryHandle {
    /// The node list, updated on every change.
    pub fn nodes(&self) -> watch::Receiver<Arc<NodeList>> {
        todo!("not implemented yet")
    }

    /// Adds a node by its IPv4 address.
    pub fn add(&self, _address: &str) -> Result<(), DiscoveryError> {
        todo!("not implemented yet")
    }

    /// Confirms a node found by ArtPoll, so it is no longer shown as new.
    pub fn confirm(&self, _id: &NodeId) -> Result<(), DiscoveryError> {
        todo!("not implemented yet")
    }

    /// The nodes to keep with the show.
    pub fn saved(&self) -> SavedNodes {
        todo!("not implemented yet")
    }
}

/// A running discovery; stops when dropped.
pub struct Discovery {
    _private: (),
}

impl Discovery {
    pub fn handle(&self) -> DiscoveryHandle {
        todo!("not implemented yet")
    }
}

/// Starts the discovery with the nodes kept with the show.
pub fn spawn(
    _config: Config,
    _pinger: Arc<dyn Pinger>,
    _engine: EngineHandle,
    _saved: SavedNodes,
) -> io::Result<Discovery> {
    todo!("not implemented yet")
}
