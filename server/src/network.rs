//! The network settings of the server: web port and the network interface
//! for DMX output (FR-045), tried before they are kept (FR-046).
//!
//! Nothing here changes the network configuration of the computer: the
//! server only listens on another port and sends DMX from another of its own
//! addresses.

use std::net::{Ipv4Addr, UdpSocket};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Web port of a server that was never set otherwise.
pub const DEFAULT_WEB_PORT: u16 = 8080;

/// How long new settings wait for a device that connects through the new
/// web port before the previous ones return (FR-046).
pub const TRIAL: Duration = Duration::from_secs(60);

/// What the operator sets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NetworkSettings {
    /// TCP port of the user interface.
    pub web_port: u16,
    /// Local IPv4 address of the network interface for DMX output; `null`
    /// sends from every interface.
    pub output_address: Option<String>,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            web_port: DEFAULT_WEB_PORT,
            output_address: None,
        }
    }
}

impl NetworkSettings {
    /// The output address as an IPv4 address; refuses one that is not valid.
    // @req FR-045
    pub fn output_ip(&self) -> Result<Option<Ipv4Addr>, String> {
        match self.output_address.as_deref().map(str::trim) {
            None | Some("") => Ok(None),
            Some(text) => text
                .parse::<Ipv4Addr>()
                .map(Some)
                .map_err(|_| format!("'{text}' is not a valid network address")),
        }
    }

    /// Checks the settings before they are tried.
    // @req FR-045
    pub fn check(&self) -> Result<Option<Ipv4Addr>, String> {
        if self.web_port == 0 {
            return Err("the web port has to be between 1 and 65535".into());
        }
        self.output_ip()
    }
}

/// New settings while they wait for a device on the new web port.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NetworkTrial {
    /// Counts the changes, so that a device follows each one only once.
    pub id: u32,
    /// The settings that return if no device connects in time.
    pub previous: NetworkSettings,
    /// Time left until the previous settings return.
    pub revert_in_ms: u32,
}

/// What every device shows about the network settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NetworkStatus {
    pub settings: NetworkSettings,
    pub trial: Option<NetworkTrial>,
    /// The IPv4 addresses of this computer to choose for DMX output.
    pub addresses: Vec<String>,
    /// The name the server announces itself under as `<name>.local`;
    /// `null` where it does not announce itself (FR-050).
    pub host_name: Option<String>,
    /// Set after the previous settings returned because no device
    /// connected through the new web port (FR-046).
    pub reverted: bool,
}

/// The part of the system the network settings ask; tests replace it.
pub trait System: Send + Sync + 'static {
    /// The IPv4 addresses of this computer.
    fn local_addresses(&self) -> Vec<Ipv4Addr>;
}

/// This computer, asked without a library (ADR-0079): the loopback address
/// and the address of the interface towards the default route.
pub struct HostSystem;

impl System for HostSystem {
    fn local_addresses(&self) -> Vec<Ipv4Addr> {
        let mut addresses = vec![Ipv4Addr::LOCALHOST];
        // Connecting a UDP socket sends nothing; it only picks the route.
        let primary = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
            .and_then(|s| s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).map(|()| s))
            .and_then(|s| s.local_addr());
        if let Ok(std::net::SocketAddr::V4(primary)) = primary
            && !primary.ip().is_unspecified()
            && !addresses.contains(primary.ip())
        {
            addresses.push(*primary.ip());
        }
        addresses
    }
}
