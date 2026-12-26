// Preparing with the DMX output switched off (US-055).

use crate::common;

use common::{fixture_type, node, receive_art_dmx};
use dmx_studio::engine::{Attribute, Engine, Percent};
use dmx_studio::output::{Output, Route};

fn setup() -> (Engine, Output, std::net::UdpSocket) {
    let (socket, target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    engine.add_fixture("A", &dimmer, "Standard", 1, 1).unwrap();
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNet {
            target,
            port_address: 0,
        },
    );
    (engine, output, socket)
}

// @req US-055, FR-136, US-020, FR-035
#[test]
fn with_the_output_off_no_universe_is_sent() {
    let (engine, mut output, socket) = setup();

    output.set_enabled(false);
    output.send(&engine.frame()).unwrap();

    assert!(!output.is_enabled());
    assert!(receive_art_dmx(&socket).is_none(), "no packet while off");
}

// @req US-055, FR-136, US-020, FR-035
#[test]
fn a_fader_moved_while_off_changes_the_values_but_sends_nothing() {
    let (mut engine, mut output, socket) = setup();
    output.set_enabled(false);
    let id = engine.fixtures()[0].id;

    engine.set(&[id], Attribute::Intensity, Percent(60.0));
    output.send(&engine.frame()).unwrap();

    assert_eq!(engine.frame().universe(1)[0], Percent(60.0).to_dmx());
    assert!(receive_art_dmx(&socket).is_none(), "no packet while off");
}

// @req US-055, FR-136, US-020, FR-035
#[test]
fn switching_the_output_on_sends_the_current_values_from_the_next_frame() {
    let (mut engine, mut output, socket) = setup();
    let id = engine.fixtures()[0].id;
    output.set_enabled(false);
    engine.set(&[id], Attribute::Intensity, Percent(60.0));
    output.send(&engine.frame()).unwrap();
    assert!(receive_art_dmx(&socket).is_none(), "no packet while off");

    output.set_enabled(true);
    output.send(&engine.frame()).unwrap();

    let (_, data) = receive_art_dmx(&socket).expect("sent again after switching on");
    assert_eq!(data[0], Percent(60.0).to_dmx());
}
