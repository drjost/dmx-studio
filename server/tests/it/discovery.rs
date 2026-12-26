// Finding and watching the DMX nodes of the rig (US-034 to US-037).

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dmx_studio::discovery::{
    self, ART_NET_PORT, Config, Discovery, IcmpPinger, Node, NodeId, NodeList, Pinger,
    RouteWarning, SavedNodes,
};
use dmx_studio::engine::{self, Command, Engine, Running};
use dmx_studio::output::{Output, Route};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

/// Short interval so that the tests run fast; the real one is 3 seconds.
const TEST_INTERVAL: Duration = Duration::from_millis(100);

// ---------------------------------------------------------------- helpers

/// An ArtPollReply (Art-Net 4) of a node whose output ports have the
/// Port-Addresses `ports` (Net 0, Sub-Net 0).
fn art_poll_reply(name: &str, ip: [u8; 4], mac: [u8; 6], bind_index: u8, ports: &[u8]) -> Vec<u8> {
    let mut p = vec![0u8; 239];
    p[..8].copy_from_slice(b"Art-Net\0");
    p[8..10].copy_from_slice(&[0x00, 0x21]); // OpPollReply, little-endian
    p[10..14].copy_from_slice(&ip);
    p[14..16].copy_from_slice(&[0x36, 0x19]); // port 6454, little-endian
    let short = name.as_bytes();
    p[26..26 + short.len().min(17)].copy_from_slice(&short[..short.len().min(17)]);
    p[44..44 + short.len().min(63)].copy_from_slice(&short[..short.len().min(63)]);
    p[173] = ports.len() as u8; // NumPorts (lo)
    for (i, &port) in ports.iter().enumerate() {
        p[174 + i] = 0x80; // can output DMX512
        p[182 + i] = 0x80; // data is being output
        p[190 + i] = port; // SwOut
    }
    p[201..207].copy_from_slice(&mac);
    p[207..211].copy_from_slice(&ip);
    p[211] = bind_index;
    p
}

/// Whether `packet` is an ArtPoll.
fn is_art_poll(packet: &[u8]) -> bool {
    packet.len() >= 14 && &packet[..8] == b"Art-Net\0" && packet[8..10] == [0x00, 0x20]
}

/// A node on localhost that answers every ArtPoll with its reply.
struct SimNode {
    addr: SocketAddr,
    reply: Arc<Mutex<Vec<u8>>>,
    answering: Arc<AtomicBool>,
    polls: Arc<Mutex<u32>>,
    stop: Arc<AtomicBool>,
}

impl SimNode {
    fn start(reply: Vec<u8>) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let node = SimNode {
            addr: socket.local_addr().unwrap(),
            reply: Arc::new(Mutex::new(reply)),
            answering: Arc::new(AtomicBool::new(true)),
            polls: Arc::new(Mutex::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let (reply, answering, polls, stop) = (
            node.reply.clone(),
            node.answering.clone(),
            node.polls.clone(),
            node.stop.clone(),
        );
        thread::spawn(move || {
            let mut buffer = [0u8; 1024];
            while !stop.load(Ordering::Relaxed) {
                let Ok((length, from)) = socket.recv_from(&mut buffer) else {
                    continue;
                };
                if is_art_poll(&buffer[..length]) {
                    *polls.lock().unwrap() += 1;
                    if answering.load(Ordering::Relaxed) {
                        let _ = socket.send_to(&reply.lock().unwrap(), from);
                    }
                }
            }
        });
        node
    }

    fn set_answering(&self, answering: bool) {
        self.answering.store(answering, Ordering::Relaxed);
    }
}

impl Drop for SimNode {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// A pinger whose answers the test decides; counts unanswered pings.
#[derive(Default)]
struct FakePinger {
    answers: Mutex<HashMap<Ipv4Addr, Duration>>,
    unanswered: Mutex<HashMap<Ipv4Addr, u32>>,
    unavailable: bool,
}

impl FakePinger {
    fn answering(address: &str, round_trip: Duration) -> Arc<Self> {
        let pinger = Arc::new(Self::default());
        pinger.answer(address, Some(round_trip));
        pinger
    }

    fn answer(&self, address: &str, round_trip: Option<Duration>) {
        let address: Ipv4Addr = address.parse().unwrap();
        let mut answers = self.answers.lock().unwrap();
        match round_trip {
            Some(time) => answers.insert(address, time),
            None => answers.remove(&address),
        };
        self.unanswered.lock().unwrap().insert(address, 0);
    }

    fn unanswered(&self, address: &str) -> u32 {
        let address: Ipv4Addr = address.parse().unwrap();
        *self.unanswered.lock().unwrap().get(&address).unwrap_or(&0)
    }
}

impl Pinger for FakePinger {
    fn ping(&self, address: Ipv4Addr, _timeout: Duration) -> Option<Duration> {
        let answer = self.answers.lock().unwrap().get(&address).copied();
        let mut unanswered = self.unanswered.lock().unwrap();
        let count = unanswered.entry(address).or_insert(0);
        match answer {
            Some(_) => *count = 0,
            None => *count += 1,
        }
        answer
    }

    fn available(&self) -> bool {
        !self.unavailable
    }
}

fn config(targets: &[&SimNode]) -> Config {
    Config {
        poll_targets: targets.iter().map(|n| n.addr).collect(),
        listen: "127.0.0.1:0".parse().unwrap(),
        interval: TEST_INTERVAL,
    }
}

fn start(targets: &[&SimNode], pinger: Arc<dyn Pinger>, saved: SavedNodes) -> (Discovery, Running) {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let discovery = discovery::spawn(config(targets), pinger, running.handle(), saved).unwrap();
    (discovery, running)
}

/// Waits up to `timeout` for a node list that fulfils `check`.
fn list_where(
    discovery: &Discovery,
    timeout: Duration,
    check: impl Fn(&NodeList) -> bool,
) -> NodeList {
    let nodes = discovery.handle().nodes();
    let end = Instant::now() + timeout;
    loop {
        let list = nodes.borrow().as_ref().clone();
        if check(&list) {
            return list;
        }
        assert!(Instant::now() < end, "no such node list in time: {list:?}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn node_at<'a>(list: &'a NodeList, address: &str) -> Option<&'a Node> {
    list.nodes.iter().find(|n| n.address == address)
}

fn art_net_id(mac: [u8; 6], bind_index: u8) -> NodeId {
    let mac = mac
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":");
    NodeId::ArtNet { mac, bind_index }
}

const STAGE_LEFT_MAC: [u8; 6] = [0x02, 0x00, 0x00, 0x00, 0x00, 0x50];

fn stage_left(ports: &[u8]) -> SimNode {
    SimNode::start(art_poll_reply(
        "Stage left",
        [192, 168, 1, 50],
        STAGE_LEFT_MAC,
        1,
        ports,
    ))
}

fn assign_art_net(running: &Running, universe: u16, target: &str, port_address: u16) {
    running.send(Command::Assign {
        universe,
        route: Some(Route::ArtNet {
            target: SocketAddr::new(target.parse().unwrap(), ART_NET_PORT),
            port_address,
        }),
    });
}

fn warning_of(list: &NodeList, universe: u16) -> Option<RouteWarning> {
    list.warnings
        .iter()
        .find(|w| w.universe == universe)
        .map(|w| w.warning)
}

// ------------------------------------------------- US-034: find the nodes

// @req US-034, FR-085
#[test]
fn a_node_that_answers_artpoll_is_listed_with_name_address_and_port_addresses() {
    let node = stage_left(&[0, 1]);
    let pinger = FakePinger::answering("192.168.1.50", Duration::from_millis(2));
    let (discovery, _running) = start(&[&node], pinger, SavedNodes::default());
    let list = list_where(&discovery, Duration::from_secs(3), |l| {
        node_at(l, "192.168.1.50").is_some()
    });
    let found = node_at(&list, "192.168.1.50").unwrap();
    assert_eq!(found.name, "Stage left");
    assert_eq!(found.port_addresses, vec![0, 1]);
    assert_eq!(found.id, art_net_id(STAGE_LEFT_MAC, 1));
}

// @req US-034, FR-085
#[test]
fn artpoll_is_sent_to_every_poll_target_again_and_again() {
    let left = stage_left(&[0]);
    let right = SimNode::start(art_poll_reply(
        "Stage right",
        [192, 168, 1, 51],
        [0x02, 0, 0, 0, 0, 0x51],
        1,
        &[1],
    ));
    let (discovery, _running) = start(
        &[&left, &right],
        Arc::new(FakePinger::default()),
        SavedNodes::default(),
    );
    list_where(&discovery, Duration::from_secs(3), |l| {
        node_at(l, "192.168.1.50").is_some() && node_at(l, "192.168.1.51").is_some()
    });
    thread::sleep(TEST_INTERVAL * 3);
    assert!(*left.polls.lock().unwrap() >= 3);
    assert!(*right.polls.lock().unwrap() >= 3);
}

// @req FR-085
#[test]
fn the_broadcast_address_of_a_network_is_computed_from_address_and_netmask() {
    let cases = [
        ("192.168.1.20", "255.255.255.0", "192.168.1.255"),
        ("10.1.2.3", "255.0.0.0", "10.255.255.255"),
        ("2.0.0.5", "255.0.0.0", "2.255.255.255"),
        ("172.16.5.9", "255.255.240.0", "172.16.15.255"),
    ];
    for (address, netmask, broadcast) in cases {
        assert_eq!(
            discovery::broadcast_address(address.parse().unwrap(), netmask.parse().unwrap()),
            broadcast.parse::<Ipv4Addr>().unwrap(),
            "{address}/{netmask}"
        );
    }
}

// @req FR-085, FR-087
#[test]
fn the_connected_networks_are_polled_every_3_seconds_on_the_art_net_port() {
    let config = Config::for_connected_networks().unwrap();
    assert_eq!(config.interval, Duration::from_secs(3));
    assert_eq!(config.listen.port(), ART_NET_PORT);
    assert!(
        config.poll_targets.iter().all(|t| t.port() == ART_NET_PORT),
        "{:?}",
        config.poll_targets
    );
}

// @req US-034, FR-088
#[test]
fn a_node_found_for_the_first_time_is_shown_as_new() {
    let node = stage_left(&[0]);
    let (discovery, _running) = start(
        &[&node],
        Arc::new(FakePinger::default()),
        SavedNodes::default(),
    );
    let list = list_where(&discovery, Duration::from_secs(3), |l| {
        node_at(l, "192.168.1.50").is_some()
    });
    assert!(node_at(&list, "192.168.1.50").unwrap().new);
}

// @req US-034, FR-088
#[test]
fn a_confirmed_node_is_no_longer_new() {
    let node = stage_left(&[0]);
    let (discovery, _running) = start(
        &[&node],
        Arc::new(FakePinger::default()),
        SavedNodes::default(),
    );
    list_where(&discovery, Duration::from_secs(3), |l| {
        node_at(l, "192.168.1.50").is_some()
    });
    discovery
        .handle()
        .confirm(&art_net_id(STAGE_LEFT_MAC, 1))
        .unwrap();
    list_where(&discovery, Duration::from_secs(1), |l| {
        node_at(l, "192.168.1.50").is_some_and(|n| !n.new)
    });
}

// @req US-034, FR-085
#[test]
fn a_node_without_output_ports_is_listed_without_port_addresses() {
    let node = stage_left(&[]);
    let (discovery, _running) = start(
        &[&node],
        Arc::new(FakePinger::default()),
        SavedNodes::default(),
    );
    let list = list_where(&discovery, Duration::from_secs(3), |l| {
        node_at(l, "192.168.1.50").is_some()
    });
    assert!(
        node_at(&list, "192.168.1.50")
            .unwrap()
            .port_addresses
            .is_empty()
    );
}

// ------------------------------------- US-035: see whether nodes are reachable

// @req US-035, FR-086
#[test]
fn a_node_added_by_address_is_listed() {
    let (discovery, _running) = start(&[], Arc::new(FakePinger::default()), SavedNodes::default());
    discovery.handle().add("192.168.1.60").unwrap();
    let list = list_where(&discovery, Duration::from_secs(1), |l| {
        node_at(l, "192.168.1.60").is_some()
    });
    assert_eq!(
        node_at(&list, "192.168.1.60").unwrap().id,
        NodeId::Address {
            address: "192.168.1.60".into()
        }
    );
}

// @req US-035, FR-086
#[test]
fn an_invalid_address_is_rejected_and_the_list_is_unchanged() {
    let (discovery, _running) = start(&[], Arc::new(FakePinger::default()), SavedNodes::default());
    let error = discovery.handle().add("192.168.1.300").unwrap_err();
    assert!(error.0.contains("192.168.1.300"), "{error}");
    thread::sleep(TEST_INTERVAL * 2);
    assert!(discovery.handle().nodes().borrow().nodes.is_empty());
}

// @req US-035, FR-087
#[test]
fn a_reachable_node_shows_its_round_trip_time() {
    let pinger = FakePinger::answering("192.168.1.60", Duration::from_millis(4));
    let (discovery, _running) = start(&[], pinger, SavedNodes::default());
    discovery.handle().add("192.168.1.60").unwrap();
    let list = list_where(&discovery, Duration::from_secs(2), |l| {
        node_at(l, "192.168.1.60").is_some_and(|n| n.reachable)
    });
    let rtt = node_at(&list, "192.168.1.60")
        .unwrap()
        .round_trip_ms
        .unwrap();
    assert!((rtt - 4.0).abs() < 0.5, "{rtt} ms");
}

// @req US-035, FR-087, NFR-014
#[test]
fn a_silent_node_is_unreachable_after_three_missed_pings() {
    let pinger = FakePinger::answering("192.168.1.60", Duration::from_millis(2));
    let (discovery, _running) = start(&[], pinger.clone(), SavedNodes::default());
    discovery.handle().add("192.168.1.60").unwrap();
    list_where(&discovery, Duration::from_secs(2), |l| {
        node_at(l, "192.168.1.60").is_some_and(|n| n.reachable)
    });

    pinger.answer("192.168.1.60", None);
    let nodes = discovery.handle().nodes();
    let end = Instant::now() + TEST_INTERVAL * 10;
    loop {
        let reachable = node_at(&nodes.borrow(), "192.168.1.60").unwrap().reachable;
        let missed = pinger.unanswered("192.168.1.60");
        if !reachable {
            assert!(missed >= 3, "unreachable after {missed} missed pings");
            break;
        }
        assert!(missed <= 3, "still reachable after {missed} missed pings");
        assert!(Instant::now() < end, "never shown as unreachable");
        thread::sleep(Duration::from_millis(5));
    }
}

// @req US-035, FR-087, NFR-014
#[test]
fn an_unreachable_node_that_answers_again_is_reachable() {
    let pinger = Arc::new(FakePinger::default());
    let (discovery, _running) = start(&[], pinger.clone(), SavedNodes::default());
    discovery.handle().add("192.168.1.60").unwrap();
    list_where(&discovery, TEST_INTERVAL * 10, |l| {
        node_at(l, "192.168.1.60").is_some_and(|n| !n.reachable)
    });
    pinger.answer("192.168.1.60", Some(Duration::from_millis(3)));
    list_where(&discovery, TEST_INTERVAL * 3, |l| {
        node_at(l, "192.168.1.60").is_some_and(|n| n.reachable)
    });
}

// @req FR-087
#[test]
fn without_ping_an_art_net_node_counts_as_reachable_while_it_answers_artpoll() {
    let node = stage_left(&[0]);
    let pinger = Arc::new(FakePinger {
        unavailable: true,
        ..FakePinger::default()
    });
    let (discovery, _running) = start(&[&node], pinger, SavedNodes::default());
    let list = list_where(&discovery, Duration::from_secs(3), |l| {
        node_at(l, "192.168.1.50").is_some_and(|n| n.reachable)
    });
    assert!(!list.ping_available);
    node.set_answering(false);
    list_where(&discovery, TEST_INTERVAL * 10, |l| {
        node_at(l, "192.168.1.50").is_some_and(|n| !n.reachable)
    });
}

// @req FR-087
#[test]
#[ignore = "Q-332 (drjost 2026-12-24): no ICMP library; reachability by ArtPoll replies"]
fn pinging_the_local_computer_gets_an_answer() {
    let pinger = IcmpPinger::new().unwrap();
    let rtt = pinger.ping(Ipv4Addr::LOCALHOST, Duration::from_secs(1));
    assert!(rtt.is_some(), "no answer from 127.0.0.1");
}

// ------------------------------------------ US-036: route a universe to a node

// @req US-036, FR-090
#[test]
fn a_universe_sent_to_an_address_without_a_reachable_node_gets_a_warning() {
    let (discovery, running) = start(&[], Arc::new(FakePinger::default()), SavedNodes::default());
    assign_art_net(&running, 1, "192.168.1.70", 0);
    list_where(&discovery, Duration::from_secs(2), |l| {
        warning_of(l, 1) == Some(RouteWarning::NoReachableNode)
    });
}

// @req US-036, FR-090
#[test]
fn a_universe_sent_to_a_port_address_the_node_does_not_output_gets_a_warning() {
    let node = stage_left(&[0, 1]);
    let pinger = FakePinger::answering("192.168.1.50", Duration::from_millis(2));
    let (discovery, running) = start(&[&node], pinger, SavedNodes::default());
    assign_art_net(&running, 2, "192.168.1.50", 1);
    assign_art_net(&running, 3, "192.168.1.50", 5);
    let list = list_where(&discovery, Duration::from_secs(3), |l| {
        warning_of(l, 3) == Some(RouteWarning::PortAddressNotOutput)
    });
    assert_eq!(warning_of(&list, 2), None);
}

// @req US-036, FR-090
#[test]
fn the_warning_disappears_when_the_node_becomes_reachable() {
    let pinger = Arc::new(FakePinger::default());
    let (discovery, running) = start(&[], pinger.clone(), SavedNodes::default());
    discovery.handle().add("192.168.1.70").unwrap();
    assign_art_net(&running, 1, "192.168.1.70", 0);
    list_where(&discovery, TEST_INTERVAL * 10, |l| {
        warning_of(l, 1) == Some(RouteWarning::NoReachableNode)
    });
    pinger.answer("192.168.1.70", Some(Duration::from_millis(2)));
    list_where(&discovery, TEST_INTERVAL * 5, |l| {
        warning_of(l, 1).is_none()
    });
}

// @req US-036, FR-090
#[test]
fn the_warning_disappears_when_the_universe_is_routed_to_a_matching_output() {
    let node = stage_left(&[0, 1]);
    let pinger = FakePinger::answering("192.168.1.50", Duration::from_millis(2));
    let (discovery, running) = start(&[&node], pinger, SavedNodes::default());
    assign_art_net(&running, 3, "192.168.1.50", 5);
    list_where(&discovery, Duration::from_secs(3), |l| {
        warning_of(l, 3) == Some(RouteWarning::PortAddressNotOutput)
    });
    assign_art_net(&running, 3, "192.168.1.50", 1);
    list_where(&discovery, Duration::from_secs(2), |l| {
        warning_of(l, 3).is_none()
    });
}

// ------------------------------------------- US-037: keep the nodes with the show

// @req US-037, FR-091
#[test]
fn added_and_confirmed_nodes_are_kept_and_listed_as_unreachable_after_loading() {
    let saved = {
        let node = stage_left(&[0, 1]);
        let pinger = FakePinger::answering("192.168.1.50", Duration::from_millis(2));
        let (discovery, _running) = start(&[&node], pinger, SavedNodes::default());
        list_where(&discovery, Duration::from_secs(3), |l| {
            node_at(l, "192.168.1.50").is_some()
        });
        let handle = discovery.handle();
        handle.confirm(&art_net_id(STAGE_LEFT_MAC, 1)).unwrap();
        handle.add("192.168.1.60").unwrap();
        list_where(&discovery, Duration::from_secs(1), |l| {
            node_at(l, "192.168.1.60").is_some()
        });
        handle.saved()
    };

    let (discovery, _running) = start(&[], Arc::new(FakePinger::default()), saved);
    let list = list_where(&discovery, Duration::from_secs(1), |l| l.nodes.len() == 2);
    let left = node_at(&list, "192.168.1.50").expect("confirmed node kept");
    assert_eq!(left.name, "Stage left");
    assert_eq!(left.port_addresses, vec![0, 1]);
    assert!(!left.reachable);
    assert!(!left.new);
    assert!(
        !node_at(&list, "192.168.1.60")
            .expect("added node kept")
            .reachable
    );
}

// @req US-037, FR-091
#[test]
fn a_kept_node_that_answers_is_reachable_and_not_new() {
    let saved = SavedNodes {
        nodes: vec![discovery::SavedNode {
            id: art_net_id(STAGE_LEFT_MAC, 1),
            name: "Stage left".into(),
            address: "192.168.1.50".into(),
            port_addresses: vec![0, 1],
        }],
    };
    let node = stage_left(&[0, 1]);
    let pinger = FakePinger::answering("192.168.1.50", Duration::from_millis(2));
    let (discovery, _running) = start(&[&node], pinger, saved);
    let list = list_where(&discovery, Duration::from_secs(3), |l| {
        node_at(l, "192.168.1.50").is_some_and(|n| n.reachable)
    });
    assert_eq!(list.nodes.len(), 1, "{list:?}");
    assert!(!node_at(&list, "192.168.1.50").unwrap().new);
}

// @req US-037, FR-091
#[test]
fn an_unconfirmed_new_node_is_not_kept() {
    let node = stage_left(&[0]);
    let (discovery, _running) = start(
        &[&node],
        Arc::new(FakePinger::default()),
        SavedNodes::default(),
    );
    list_where(&discovery, Duration::from_secs(3), |l| {
        node_at(l, "192.168.1.50").is_some()
    });
    assert!(discovery.handle().saved().nodes.is_empty());
}

// ------------------------------------------------ every connected device

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn start_web(discovery: &Discovery, running: &Running) -> WebServer {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    WebServer::start_with_nodes(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
        discovery.handle(),
    )
    .unwrap()
}

async fn connect(server: &WebServer) -> Socket {
    let url = format!("ws://{}/ws", server.local_addr());
    tokio_tungstenite::connect_async(url).await.unwrap().0
}

async fn next_message(socket: &mut Socket) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                return serde_json::from_str(&text).unwrap();
            }
        }
    })
    .await
    .expect("message in time")
}

/// Waits for a node list that fulfils `check`.
async fn nodes_where(socket: &mut Socket, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let message = next_message(socket).await;
        if message["type"] == "Nodes" && check(&message["nodes"]) {
            return message["nodes"].clone();
        }
    }
}

fn web_node<'a>(nodes: &'a Value, address: &str) -> Option<&'a Value> {
    nodes["nodes"]
        .as_array()?
        .iter()
        .find(|n| n["address"] == address)
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

// @req US-034, FR-085, FR-088
#[tokio::test]
async fn every_device_sees_a_found_node_and_a_confirmation_from_one_device() {
    let node = stage_left(&[0, 1]);
    let (discovery, running) = start(
        &[&node],
        Arc::new(FakePinger::default()),
        SavedNodes::default(),
    );
    let server = start_web(&discovery, &running);
    let mut phone = connect(&server).await;
    let mut tablet = connect(&server).await;
    for device in [&mut phone, &mut tablet] {
        let nodes = nodes_where(device, |n| web_node(n, "192.168.1.50").is_some()).await;
        let found = web_node(&nodes, "192.168.1.50").unwrap();
        assert_eq!(found["name"], "Stage left");
        assert_eq!(found["port_addresses"], json!([0, 1]));
        assert_eq!(found["new"], true);
    }
    let id = serde_json::to_value(art_net_id(STAGE_LEFT_MAC, 1)).unwrap();
    send(&mut phone, json!({"type": "ConfirmNode", "id": id})).await;
    for device in [&mut phone, &mut tablet] {
        nodes_where(device, |n| {
            web_node(n, "192.168.1.50").is_some_and(|f| f["new"] == false)
        })
        .await;
    }
}

// @req US-035, FR-086
#[tokio::test]
async fn a_node_added_on_one_device_appears_on_the_other() {
    let (discovery, running) = start(&[], Arc::new(FakePinger::default()), SavedNodes::default());
    let server = start_web(&discovery, &running);
    let mut phone = connect(&server).await;
    let mut tablet = connect(&server).await;
    send(
        &mut phone,
        json!({"type": "AddNode", "address": "192.168.1.60"}),
    )
    .await;
    nodes_where(&mut tablet, |n| web_node(n, "192.168.1.60").is_some()).await;
}

// @req US-035, FR-086
#[tokio::test]
async fn a_device_that_adds_an_invalid_address_gets_the_reason() {
    let (discovery, running) = start(&[], Arc::new(FakePinger::default()), SavedNodes::default());
    let server = start_web(&discovery, &running);
    let mut phone = connect(&server).await;
    send(
        &mut phone,
        json!({"type": "AddNode", "address": "192.168.1.300"}),
    )
    .await;
    loop {
        let message = next_message(&mut phone).await;
        if message["type"] == "Error" {
            let text = message["message"].as_str().unwrap();
            assert!(text.contains("192.168.1.300"), "{text}");
            break;
        }
    }
    assert!(discovery.handle().nodes().borrow().nodes.is_empty());
}
