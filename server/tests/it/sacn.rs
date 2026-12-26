// sACN output (US-003).

use crate::common;

use common::{fixture_type, node, receive_art_dmx, receive_sacn};
use dmx_studio::engine::{Attribute, Engine, Percent};
use dmx_studio::output::{Output, Route};

// @req US-003, FR-007
#[test]
fn an_sacn_universe_carries_its_values_and_priority() {
    let (socket, target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine.add_fixture("A", &dimmer, "Standard", 2, 3).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(100.0));
    let mut output = Output::new().unwrap();
    output.assign(
        2,
        Route::Sacn {
            universe: 2,
            priority: 120,
            target: Some(target),
        },
    );

    output.send(&engine.frame()).unwrap();

    let (universe, priority, data) = receive_sacn(&socket).expect("an E1.31 data packet");
    assert_eq!(universe, 2);
    assert_eq!(priority, 120);
    assert_eq!(data.len(), 512);
    assert_eq!(data[2], 255, "channel 3");
}

// @req US-003, FR-006, FR-007
#[test]
fn each_universe_is_sent_only_with_its_own_protocol() {
    let (art_net_node, art_net_target) = node();
    let (sacn_node, sacn_target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let first = engine.add_fixture("A", &dimmer, "Standard", 1, 1).unwrap();
    let second = engine.add_fixture("B", &dimmer, "Standard", 2, 1).unwrap();
    engine.set(&[first], Attribute::Intensity, Percent(100.0));
    engine.set(&[second], Attribute::Intensity, Percent(20.0));
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNet {
            target: art_net_target,
            port_address: 0,
        },
    );
    output.assign(
        2,
        Route::Sacn {
            universe: 2,
            priority: 100,
            target: Some(sacn_target),
        },
    );

    output.send(&engine.frame()).unwrap();

    let (port_address, data) = receive_art_dmx(&art_net_node).expect("Art-Net for universe 1");
    assert_eq!((port_address, data[0]), (0, 255));
    assert!(
        receive_art_dmx(&art_net_node).is_none(),
        "nothing else over Art-Net"
    );
    let (universe, _, data) = receive_sacn(&sacn_node).expect("sACN for universe 2");
    assert_eq!((universe, data[0]), (2, 51));
    assert!(receive_sacn(&sacn_node).is_none(), "nothing else over sACN");
}
