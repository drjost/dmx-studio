// Art-Net output (US-001).

use crate::common;

use common::{fixture_type, node, receive_art_dmx};
use dmx_studio::engine::{Attribute, Engine, Percent};
use dmx_studio::output::{Output, Route, artnet};

// @req FR-006
#[test]
fn an_art_dmx_packet_follows_the_art_net_4_layout() {
    let mut data = [0u8; 512];
    data[0] = 1;
    data[511] = 2;

    let packet = artnet::art_dmx(7, 0x0123, &data);

    assert_eq!(packet.len(), 18 + 512);
    assert_eq!(&packet[..8], b"Art-Net\0", "ID");
    assert_eq!(packet[8..10], [0x00, 0x50], "OpCode ArtDmx, low byte first");
    assert_eq!(packet[10..12], [0, 14], "protocol version 14");
    assert_eq!(packet[12], 7, "sequence");
    assert_eq!(packet[13], 0, "physical");
    assert_eq!(packet[14], 0x23, "SubUni: low byte of the Port-Address");
    assert_eq!(packet[15], 0x01, "Net: high 7 bits of the Port-Address");
    assert_eq!(packet[16..18], [0x02, 0x00], "length 512, high byte first");
    assert_eq!(packet[18..], data);
}

// @req FR-006
#[test]
fn an_assigned_universe_is_sent_to_the_configured_address() {
    let (socket, target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    engine.add_fixture("A", &dimmer, "Standard", 2, 1).unwrap();
    let mut output = Output::new().unwrap();
    output.assign(
        2,
        Route::ArtNet {
            target,
            port_address: 5,
        },
    );

    output.send(&engine.frame()).unwrap();

    let (port_address, data) = receive_art_dmx(&socket).expect("an ArtDmx packet");
    assert_eq!(port_address, 5);
    assert_eq!(data.len(), 512);
}

// @req FR-006
#[test]
fn an_unassigned_universe_is_not_sent() {
    let (socket, target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    engine.add_fixture("A", &dimmer, "Standard", 1, 1).unwrap();
    engine.add_fixture("B", &dimmer, "Standard", 2, 1).unwrap();
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNet {
            target,
            port_address: 0,
        },
    );

    output.send(&engine.frame()).unwrap();

    let (port_address, _) = receive_art_dmx(&socket).expect("universe 1");
    assert_eq!(port_address, 0);
    assert!(receive_art_dmx(&socket).is_none(), "universe 2 is not sent");
}

// @req US-001, FR-001, FR-004, FR-006
#[test]
fn full_intensity_at_universe_1_address_10_arrives_as_255_on_channel_10() {
    let (socket, target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine
        .add_fixture("Front left", &dimmer, "Standard", 1, 10)
        .unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(100.0));
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNet {
            target,
            port_address: 0,
        },
    );

    output.send(&engine.frame()).unwrap();

    let (_, data) = receive_art_dmx(&socket).expect("an ArtDmx packet");
    assert_eq!(data[9], 255, "channel 10");
}
