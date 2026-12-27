//! Announces the user interface as `<host name>.local` with a small multicast
//! DNS responder (FR-050, ADR-0083).
//!
//! It answers questions for the A record of its name only; the port is shared
//! with the responder of the system through `socket2`.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Host name of a server that was never named otherwise.
pub const DEFAULT_HOST_NAME: &str = "dmx-studio";

/// UDP port of multicast DNS.
pub const MDNS_PORT: u16 = 5353;

/// IPv4 group of multicast DNS.
pub const MDNS_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);

/// Time to live of an answer to a multicast DNS question (RFC 6762: 120 s
/// for host records).
const TTL: u32 = 120;

/// Time to live of an answer to a plain DNS question (RFC 6762: at most 10 s).
const LEGACY_TTL: u32 = 10;

const TYPE_A: u16 = 1;
const TYPE_ANY: u16 = 255;
const CLASS_IN: u16 = 1;

/// Checks a host name: 1 to 63 letters, digits and hyphens, not starting or
/// ending with a hyphen; `.local` at the end is left out. Returns it in
/// lower case.
// @req FR-050
pub fn check_host_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    let label = trimmed
        .strip_suffix(".local")
        .unwrap_or(trimmed)
        .to_ascii_lowercase();
    let valid = (1..=63).contains(&label.len())
        && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !label.starts_with('-')
        && !label.ends_with('-');
    if valid {
        Ok(label)
    } else {
        Err(format!(
            "'{trimmed}' is not a valid host name: use 1 to 63 letters, digits and hyphens"
        ))
    }
}

/// The host name the responder answers to; changes take effect at once.
#[derive(Clone, Debug)]
pub struct HostName(Arc<RwLock<String>>);

impl HostName {
    pub fn new(name: &str) -> Self {
        Self(Arc::new(RwLock::new(name.to_string())))
    }

    pub fn get(&self) -> String {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn set(&self, name: &str) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = name.to_string();
    }
}

/// The addresses a responder gives for its name.
pub type Addresses = Arc<dyn Fn() -> Vec<Ipv4Addr> + Send + Sync>;

/// Where and as what the responder answers.
pub struct Config {
    /// Local address to listen on.
    pub listen: SocketAddr,
    /// Join the multicast DNS group (the real network); tests leave it off
    /// and ask by unicast.
    pub multicast: bool,
    pub name: HostName,
    pub addresses: Addresses,
}

impl Config {
    /// The multicast DNS port of every interface, with the addresses of
    /// `addresses`.
    pub fn for_network(name: HostName, addresses: Addresses) -> Self {
        Self {
            listen: SocketAddr::from((Ipv4Addr::UNSPECIFIED, MDNS_PORT)),
            multicast: true,
            name,
            addresses,
        }
    }
}

/// A running responder; stops when dropped.
pub struct Responder {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Responder {
    /// The local address the responder listens on.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }
}

impl Drop for Responder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Opens the socket, shared with other responders on the same port.
fn open(config: &Config) -> io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
    socket.set_reuse_port(true)?;
    socket.bind(&config.listen.into())?;
    if config.multicast {
        socket.join_multicast_v4(&MDNS_GROUP, &Ipv4Addr::UNSPECIFIED)?;
        socket.set_multicast_ttl_v4(255)?;
    }
    let socket: UdpSocket = socket.into();
    socket.set_read_timeout(Some(Duration::from_millis(50)))?;
    Ok(socket)
}

/// Starts answering questions for the name of `config`.
// @req FR-050
pub fn spawn(config: Config) -> io::Result<Responder> {
    let socket = open(&config)?;
    let addr = socket.local_addr()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let thread = thread::Builder::new().name("mdns".into()).spawn(move || {
        // @req NFR-106
        crate::threads::lower_priority();
        let mut buffer = [0u8; 1500];
        while !stopping.load(Ordering::Relaxed) {
            let Ok((length, from)) = socket.recv_from(&mut buffer) else {
                continue;
            };
            // A question from another port than 5353 comes from a plain
            // DNS resolver and gets a plain unicast answer (RFC 6762, 6.7).
            let legacy = from.port() != MDNS_PORT;
            let name = config.name.get();
            let addresses = (config.addresses)();
            let Some((reply, unicast)) = answer(&buffer[..length], &name, &addresses, legacy)
            else {
                continue;
            };
            let target = if unicast || !config.multicast {
                from
            } else {
                SocketAddr::V4(SocketAddrV4::new(MDNS_GROUP, MDNS_PORT))
            };
            let _ = socket.send_to(&reply, target);
        }
    })?;
    Ok(Responder {
        addr,
        stop,
        thread: Some(thread),
    })
}

/// Reads a name at `offset`, following compression pointers; returns the
/// labels and the offset after the name.
fn read_name(packet: &[u8], mut offset: usize) -> Option<(Vec<String>, usize)> {
    let mut labels = Vec::new();
    let mut end = None;
    for _ in 0..64 {
        let length = usize::from(*packet.get(offset)?);
        if length == 0 {
            return Some((labels, end.unwrap_or(offset + 1)));
        }
        if length & 0xc0 == 0xc0 {
            let low = usize::from(*packet.get(offset + 1)?);
            end.get_or_insert(offset + 2);
            offset = ((length & 0x3f) << 8) | low;
            continue;
        }
        let label = packet.get(offset + 1..offset + 1 + length)?;
        labels.push(String::from_utf8_lossy(label).to_ascii_lowercase());
        offset += 1 + length;
    }
    None
}

fn write_name(out: &mut Vec<u8>, labels: &[&str]) {
    for label in labels {
        out.push(u8::try_from(label.len()).unwrap_or(63));
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
}

fn u16_at(packet: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes([
        *packet.get(offset)?,
        *packet.get(offset + 1)?,
    ]))
}

/// The answer to a DNS question for the A record of `<name>.local`, and
/// whether it goes back by unicast; `None` if the packet asks for something
/// else. `legacy` marks a question from a plain DNS resolver.
// @req FR-050
pub fn answer(
    packet: &[u8],
    name: &str,
    addresses: &[Ipv4Addr],
    legacy: bool,
) -> Option<(Vec<u8>, bool)> {
    if addresses.is_empty() {
        return None;
    }
    let id = u16_at(packet, 0)?;
    let flags = u16_at(packet, 2)?;
    // Only standard queries (QR = 0, opcode 0).
    if flags & 0xf800 != 0 {
        return None;
    }
    let questions = u16_at(packet, 4)?;
    let wanted = [name.to_ascii_lowercase(), "local".to_string()];
    let mut offset = 12;
    let mut asked = false;
    let mut unicast = legacy;
    for _ in 0..questions {
        let (labels, next) = read_name(packet, offset)?;
        let kind = u16_at(packet, next)?;
        let class = u16_at(packet, next + 2)?;
        offset = next + 4;
        if labels == wanted && (kind == TYPE_A || kind == TYPE_ANY) && class & 0x7fff == CLASS_IN {
            asked = true;
            // The top bit of the class asks for a unicast answer (QU).
            unicast |= class & 0x8000 != 0;
        }
    }
    if !asked {
        return None;
    }
    let labels = [name, "local"];
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&(if legacy { id } else { 0 }).to_be_bytes());
    out.extend_from_slice(&0x8400u16.to_be_bytes()); // response, authoritative
    out.extend_from_slice(&u16::from(legacy).to_be_bytes());
    let count = u16::try_from(addresses.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    if legacy {
        write_name(&mut out, &labels);
        out.extend_from_slice(&TYPE_A.to_be_bytes());
        out.extend_from_slice(&CLASS_IN.to_be_bytes());
    }
    for address in addresses.iter().take(usize::from(count)) {
        write_name(&mut out, &labels);
        out.extend_from_slice(&TYPE_A.to_be_bytes());
        // The cache-flush bit: this host alone owns the name (RFC 6762, 10.2).
        let class = if legacy { CLASS_IN } else { CLASS_IN | 0x8000 };
        out.extend_from_slice(&class.to_be_bytes());
        out.extend_from_slice(&(if legacy { LEGACY_TTL } else { TTL }).to_be_bytes());
        out.extend_from_slice(&4u16.to_be_bytes());
        out.extend_from_slice(&address.octets());
    }
    Some((out, unicast))
}
