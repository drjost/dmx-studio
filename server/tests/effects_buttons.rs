// A Live button feeds a Switch input of an effect instance (FR-846): on while
// a Flash button is held or a Toggle button is on, off otherwise.

mod common;

use std::time::Instant;

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::{EffectConnection, EffectInstance, EffectTarget, LaneType};
use dmx_studio::engine::{Attribute, Engine, FlashTarget};
use dmx_studio::layouts::{Behaviour, COLUMNS, Control, ControlKind, Layout, Page, ROWS};

/// One fixture; the instance "A" of a definition that gives its Switch input
/// "On" (on by default) to Red, connected to the control `control`.
fn rig(control: &str) -> Engine {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let id = engine
        .add_fixture("Par", &par, "Standard", 1, 1)
        .unwrap();
    engine.save_group("Front", &[id]).unwrap();
    let button = |name: &str, x, behaviour| {
        let mut c = Control::new(name, ControlKind::Button, x, 1, 1, 1);
        c.behaviour = Some(behaviour);
        c
    };
    engine
        .set_layout(Layout {
            name: "Desk".into(),
            columns: COLUMNS,
            rows: ROWS,
            pages: vec![Page {
                name: "Show".into(),
                controls: vec![
                    button("Hit", 1, Behaviour::Flash),
                    button("Latch", 2, Behaviour::Toggle),
                ],
                left_out: Vec::new(),
            }],
        })
        .unwrap();
    engine
        .set_effect_definition(definition(
            "Gate",
            vec![input("On", LaneType::Switch, 1.0)],
            Vec::new(),
            &["On"],
        ))
        .unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "A".into(),
            definition: "Gate".into(),
            group: "Front".into(),
            inputs: [(
                "On".into(),
                EffectConnection::Control {
                    control: control.into(),
                },
            )]
            .into(),
            outputs: [(
                "On".into(),
                EffectTarget::Attribute {
                    attribute: Attribute::Red,
                },
            )]
            .into(),
            ..EffectInstance::default()
        })
        .unwrap();
    engine.start_effect("A", Instant::now()).unwrap();
    engine
}

fn red(engine: &Engine) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[1]
}

fn hit() -> FlashTarget {
    FlashTarget::Control {
        control: "Hit".into(),
    }
}

// @req FR-846
#[test]
fn a_toggle_button_keeps_the_input_on_until_it_is_toggled_off() {
    let mut engine = rig("Latch");
    assert_eq!(red(&engine), 0, "off, not the default of the input");
    assert!(engine.switched_on().is_empty());
    engine.set_control_level("Latch", 100.0);
    assert_eq!(red(&engine), 255);
    assert_eq!(engine.switched_on(), ["Latch"]);
    engine.set_control_level("Latch", 0.0);
    assert_eq!(red(&engine), 0);
    assert!(engine.switched_on().is_empty());
}

// @req FR-846
#[test]
fn a_flash_button_holds_the_input_on_while_any_device_holds_it() {
    let mut engine = rig("Hit");
    assert_eq!(red(&engine), 0);
    engine.press_flash(1, hit()).unwrap();
    engine.press_flash(2, hit()).unwrap();
    assert_eq!(red(&engine), 255);
    assert_eq!(engine.switched_on(), ["Hit"]);
    engine.release_flash(1, &hit());
    assert_eq!(red(&engine), 255, "the other device still holds it");
    // A device that loses its connection lets go (FR-210).
    engine.release_flashes(2);
    assert_eq!(red(&engine), 0);
    // A position left from an earlier behaviour does not hold a Flash button.
    engine.set_control_level("Hit", 100.0);
    assert_eq!(red(&engine), 0);
}
