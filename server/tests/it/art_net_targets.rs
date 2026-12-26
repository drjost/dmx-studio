// Sending to the nodes without typing addresses (US-053).

use crate::common;

use std::net::SocketAddr;

use common::{fixture_type, node, receive_art_dmx};
use dmx_studio::engine::{Attribute, Engine};
use dmx_studio::output::{ListeningNode, Output, Route, artnet};

fn engine() -> Engine {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    engine.add_fixture("A", &dimmer, "Standard", 1, 1).unwrap();
    engine
}

fn listening(address: SocketAddr, port_addresses: &[u16]) -> ListeningNode {
    ListeningNode {
        address,
        port_addresses: port_addresses.to_vec(),
    }
}

// @req US-053, FR-133
#[test]
fn an_automatic_universe_goes_by_unicast_only_to_the_node_that_listens() {
    let (listener, listener_addr) = node();
    let (other, other_addr) = node();
    let mut output = Output::new().unwrap();
    output.assign(1, Route::ArtNetAuto { port_address: 0 });
    output.set_listening_nodes(vec![
        listening(listener_addr, &[0]),
        listening(other_addr, &[5]),
    ]);

    output.send(&engine().frame()).unwrap();

    let (port_address, _) = receive_art_dmx(&listener).expect("the listening node receives it");
    assert_eq!(port_address, 0);
    assert!(
        receive_art_dmx(&other).is_none(),
        "the other node receives nothing"
    );
    assert_eq!(output.targets(1), vec![listener_addr]);
}

// @req US-053, FR-133
#[test]
fn an_automatic_universe_is_broadcast_while_no_listed_node_listens() {
    let (_other, other_addr) = node();
    let mut output = Output::new().unwrap();
    output.assign(1, Route::ArtNetAuto { port_address: 0 });
    output.set_listening_nodes(vec![listening(other_addr, &[5])]);

    let broadcast: SocketAddr = ([255, 255, 255, 255], artnet::PORT).into();
    assert_eq!(output.targets(1), vec![broadcast]);
}

// @req US-053, FR-137
#[test]
fn a_universe_with_several_targets_reaches_every_target() {
    let (first, first_addr) = node();
    let (second, second_addr) = node();
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNetMany {
            targets: vec![first_addr, second_addr],
            port_address: 0,
        },
    );

    output.send(&engine().frame()).unwrap();

    assert!(
        receive_art_dmx(&first).is_some(),
        "first target receives it"
    );
    assert!(
        receive_art_dmx(&second).is_some(),
        "second target receives it"
    );
    assert_eq!(output.targets(1), vec![first_addr, second_addr]);
}
