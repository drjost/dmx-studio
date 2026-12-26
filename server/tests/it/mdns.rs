// The server announces itself as <host name>.local (US-023). The responder
// is asked by unicast on the loopback interface; no test joins the multicast
// group of the real network.

use std::net::{Ipv4Addr, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

use dmx_studio::mdns::{self, Config, HostName, check_host_name};

/// A DNS question for `name` with record type `kind`, class IN, `qu` asking
/// for a unicast answer.
fn question(id: u16, name: &str, kind: u16, qu: bool) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&id.to_be_bytes());
    p.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.split('.') {
        p.push(label.len() as u8);
        p.extend_from_slice(label.as_bytes());
    }
    p.push(0);
    p.extend_from_slice(&kind.to_be_bytes());
    p.extend_from_slice(&(if qu { 0x8001u16 } else { 1 }).to_be_bytes());
    p
}

/// The IPv4 addresses in the answer records of a response.
fn answered_addresses(packet: &[u8]) -> Vec<Ipv4Addr> {
    let questions = u16::from_be_bytes([packet[4], packet[5]]);
    let answers = u16::from_be_bytes([packet[6], packet[7]]);
    let mut offset = 12;
    let skip_name = |mut offset: usize| {
        while packet[offset] != 0 {
            offset += 1 + usize::from(packet[offset]);
        }
        offset + 1
    };
    for _ in 0..questions {
        offset = skip_name(offset) + 4;
    }
    let mut found = Vec::new();
    for _ in 0..answers {
        offset = skip_name(offset);
        let kind = u16::from_be_bytes([packet[offset], packet[offset + 1]]);
        let length = usize::from(u16::from_be_bytes([packet[offset + 8], packet[offset + 9]]));
        let data = &packet[offset + 10..offset + 10 + length];
        if kind == 1 && length == 4 {
            found.push(Ipv4Addr::new(data[0], data[1], data[2], data[3]));
        }
        offset += 10 + length;
    }
    found
}

const STAGE: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 10);

// @req US-023, FR-050
#[test]
fn a_question_for_the_host_name_gets_its_address() {
    let (reply, unicast) = mdns::answer(
        &question(0, "dmx-studio.local", 1, false),
        "dmx-studio",
        &[STAGE],
        false,
    )
    .expect("answered");
    assert!(!unicast, "a multicast question gets a multicast answer");
    assert_eq!(&reply[2..4], &[0x84, 0x00], "authoritative response");
    assert_eq!(answered_addresses(&reply), vec![STAGE]);
}

// @req FR-050
#[test]
fn the_name_is_matched_without_regard_to_case_and_any_type_counts() {
    assert!(
        mdns::answer(
            &question(0, "DMX-Studio.LOCAL", 255, false),
            "dmx-studio",
            &[STAGE],
            false
        )
        .is_some()
    );
}

// @req FR-050
#[test]
fn other_names_types_and_responses_are_not_answered() {
    let addresses = [STAGE];
    assert!(
        mdns::answer(
            &question(0, "printer.local", 1, false),
            "dmx-studio",
            &addresses,
            false
        )
        .is_none()
    );
    assert!(
        mdns::answer(
            &question(0, "dmx-studio.local", 28, false),
            "dmx-studio",
            &addresses,
            false
        )
        .is_none()
    );
    let mut response = question(0, "dmx-studio.local", 1, false);
    response[2] = 0x84;
    assert!(mdns::answer(&response, "dmx-studio", &addresses, false).is_none());
    assert!(mdns::answer(&[1, 2, 3], "dmx-studio", &addresses, false).is_none());
}

// @req FR-050
#[test]
fn a_question_that_asks_for_unicast_or_comes_from_a_plain_resolver_is_answered_by_unicast() {
    let (_, unicast) = mdns::answer(
        &question(0, "dmx-studio.local", 1, true),
        "dmx-studio",
        &[STAGE],
        false,
    )
    .unwrap();
    assert!(unicast);
    let (reply, unicast) = mdns::answer(
        &question(0x1234, "dmx-studio.local", 1, false),
        "dmx-studio",
        &[STAGE],
        true,
    )
    .unwrap();
    assert!(unicast);
    assert_eq!(
        &reply[..2],
        &[0x12, 0x34],
        "a plain resolver gets its id back"
    );
    assert_eq!(answered_addresses(&reply), vec![STAGE]);
}

// @req US-023, FR-050
#[test]
fn host_names_are_checked() {
    assert_eq!(check_host_name("dmx-studio"), Ok("dmx-studio".into()));
    assert_eq!(
        check_host_name(" Stage-Left.local "),
        Ok("stage-left".into())
    );
    for bad in [
        "",
        "stage left",
        "-stage",
        "stage-",
        "über",
        &"a".repeat(64),
    ] {
        assert!(check_host_name(bad).is_err(), "{bad}");
    }
}

fn ask(responder: &mdns::Responder, name: &str) -> Option<Vec<Ipv4Addr>> {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    let port = responder.local_addr().port();
    socket
        .send_to(&question(7, name, 1, false), ("127.0.0.1", port))
        .unwrap();
    let mut buffer = [0u8; 1500];
    let (length, _) = socket.recv_from(&mut buffer).ok()?;
    Some(answered_addresses(&buffer[..length]))
}

// @req US-023, FR-050
#[test]
fn the_running_responder_answers_under_the_default_name_and_a_changed_one() {
    let name = HostName::new(mdns::DEFAULT_HOST_NAME);
    let responder = mdns::spawn(Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        multicast: false,
        name: name.clone(),
        addresses: Arc::new(|| vec![STAGE]),
    })
    .unwrap();
    assert_eq!(ask(&responder, "dmx-studio.local"), Some(vec![STAGE]));

    name.set("stage-left");
    assert_eq!(ask(&responder, "stage-left.local"), Some(vec![STAGE]));
    assert_eq!(
        ask(&responder, "dmx-studio.local"),
        None,
        "the old name is free again"
    );
}

// @req FR-050
#[test]
fn the_server_listens_on_the_multicast_dns_port_of_every_interface() {
    let config = Config::for_network(HostName::new("dmx-studio"), Arc::new(Vec::new));
    assert_eq!(config.listen.port(), 5353);
    assert!(config.listen.ip().is_unspecified());
    assert!(config.multicast);
    assert_eq!(mdns::MDNS_GROUP, Ipv4Addr::new(224, 0, 0, 251));
}
