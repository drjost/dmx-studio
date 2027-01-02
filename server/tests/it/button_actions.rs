// Button actions: press and release lists (NEED-079, ADR-0125).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::{EffectInstance, LaneType};
use dmx_studio::engine::{
    self, Attribute, Command, EffectRate, Engine, FixtureId, Percent, Quantise,
};
use dmx_studio::layouts::{
    Action, Behaviour, COLUMNS, Control, ControlKind, Layout, Link, Page, ROWS,
};
use dmx_studio::output::Output;

fn button(name: &str, x: u8) -> Control {
    Control::new(name, ControlKind::Button, x, 1, 1, 1)
}

fn layout(controls: Vec<Control>) -> Layout {
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            controls,
            left_out: Vec::new(),
        }],
    }
}

/// One fixture in the group "Front" with a scene "Chorus" at 80 % over 2 s,
/// and the effect instance "Strobe": a ramp of one second on Red.
fn rig() -> (Engine, FixtureId) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let id = engine.add_fixture("Par", &par, "Standard", 1, 1).unwrap();
    engine.save_group("Front", &[id]).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(80.0));
    engine
        .save_scene("Chorus", &[id], Duration::from_secs(2))
        .unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(0.0));
    engine.set_effect_definition(sawtooth("Saw", 1.0)).unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Strobe".into(),
            definition: "Saw".into(),
            targets: vec![group("Front")],
            channels: drives(&[("Level", Attribute::Red)]),
            ..EffectInstance::default()
        })
        .unwrap();
    engine.set_quantise(Quantise::None);
    (engine, id)
}

fn dimmer(engine: &Engine, at: Instant) -> u8 {
    engine.frame_at(at).universe(1)[0]
}

// @req US-641, FR-1050, FR-1074
#[test]
fn the_actions_of_a_press_are_carried_out_together_and_a_failing_one_stops_none() {
    let (engine, _) = rig();
    let running = engine::spawn(engine, Output::new().unwrap());
    let handle = running.handle();
    let runtime = tokio::runtime::Runtime::new().unwrap();

    let result = runtime.block_on(handle.execute(Command::Batch(vec![
        // Nothing to stop: no error.
        Command::ReleaseEffect {
            name: "Strobe".into(),
        },
        Command::RecallScene {
            name: "Gone".into(),
        },
        Command::LaunchEffect {
            name: "Strobe".into(),
        },
        Command::SetGrandMaster {
            level: Percent(50.0),
        },
    ])));

    let error = result.unwrap_err();
    assert!(error.0.contains("Gone"), "{error}");
    let state = handle.state();
    let deadline = Instant::now() + Duration::from_secs(2);
    while state.borrow().grand_master != 50.0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let s = state.borrow().clone();
    assert_eq!(s.grand_master, 50.0);
    assert_eq!(s.running_effects, ["Strobe"]);
    running.stop();
}

// @req US-641, FR-1057
#[test]
fn restart_runs_an_instance_from_its_first_step() {
    let (mut engine, _) = rig();
    let t0 = Instant::now();
    engine.restart_effect("Strobe", t0).unwrap();
    assert_eq!(engine.running_effects(), ["Strobe"], "a stopped one starts");

    let red = |engine: &mut Engine, at: Instant| {
        engine.tick(at);
        engine.frame_at(at).universe(1)[1]
    };
    let later = t0 + Duration::from_millis(500);
    assert!(red(&mut engine, later) > 64, "half way up the ramp");
    engine.restart_effect("Strobe", later).unwrap();
    assert!(red(&mut engine, later) < 10, "back at its start");
}

// @req US-641, FR-1057
#[test]
fn restart_waits_for_the_bar_where_launches_are_quantised() {
    let (mut engine, _) = rig();
    engine.set_quantise(Quantise::Bar);
    let t0 = Instant::now();
    engine.set_show_tempo(120.0, true, t0);
    engine
        .restart_effect("Strobe", t0 + Duration::from_millis(100))
        .unwrap();
    assert!(engine.running_effects().is_empty());
    assert_eq!(engine.queued_effects().len(), 1);
    engine.tick(t0 + Duration::from_secs(2));
    assert_eq!(engine.running_effects(), ["Strobe"]);
}

// @req US-641, FR-1058
#[test]
fn an_action_sets_speed_and_size_and_moves_the_faders_of_the_instance() {
    let (mut engine, _) = rig();
    let fader = |name: &str, x, behaviour| {
        let mut c = Control::new(name, ControlKind::Fader, x, 1, 1, 4);
        c.behaviour = Some(behaviour);
        c.targets = vec![Link::Effect {
            name: "Strobe".into(),
        }];
        c
    };
    engine
        .set_layout(layout(vec![
            fader("Fast", 1, Behaviour::Speed),
            fader("Deep", 2, Behaviour::Size),
        ]))
        .unwrap();
    let t0 = Instant::now();
    engine.restart_effect("Strobe", t0).unwrap();
    engine
        .set_effect_rate("Strobe", EffectRate::Size, 0.0)
        .unwrap();
    engine
        .set_effect_rate("Strobe", EffectRate::Speed, 150.0)
        .unwrap();

    let mut levels: Vec<(String, f32)> = engine
        .control_levels()
        .into_iter()
        .map(|l| (l.control, l.level))
        .collect();
    levels.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(levels, [("Deep".into(), 0.0), ("Fast".into(), 75.0)]);
    let at = t0 + Duration::from_millis(500);
    engine.tick(at);
    assert_eq!(engine.frame_at(at).universe(1)[1], 0, "size 0 %");
    assert!(
        engine
            .set_effect_rate("Nope", EffectRate::Speed, 1.0)
            .is_err()
    );
}

// @req US-641, FR-1058
#[test]
fn a_speed_set_while_the_start_waits_for_its_bar_counts_from_the_start() {
    let (mut engine, _) = rig();
    engine.set_quantise(Quantise::Bar);
    let t0 = Instant::now();
    engine.set_show_tempo(120.0, true, t0);
    engine
        .restart_effect("Strobe", t0 + Duration::from_millis(100))
        .unwrap();
    engine
        .set_effect_rate("Strobe", EffectRate::Size, 0.0)
        .unwrap();
    let at = t0 + Duration::from_millis(2500);
    engine.tick(t0 + Duration::from_secs(2));
    engine.tick(at);
    assert_eq!(engine.frame_at(at).universe(1)[1], 0, "size 0 %");
}

// @req US-641, FR-1060
#[test]
fn a_fade_time_override_covers_every_recall_until_off() {
    let (mut engine, _) = rig();
    let t0 = Instant::now();
    engine.set_recall_fade(Some(Duration::ZERO));
    assert_eq!(engine.recall_fade(), Some(Duration::ZERO));
    engine.recall_scene("Chorus", t0).unwrap();
    assert_eq!(dimmer(&engine, t0), 204, "cuts in");

    engine.set_recall_fade(None);
    engine.set(&[FixtureId(1)], Attribute::Intensity, Percent(0.0));
    engine.recall_scene("Chorus", t0).unwrap();
    assert_eq!(dimmer(&engine, t0), 0, "its own fade again");
    let half = dimmer(&engine, t0 + Duration::from_secs(1));
    assert!((90..115).contains(&half), "{half}");

    // Session rows are recalls too, and a longer override slows them.
    engine.set_recall_fade(Some(Duration::from_secs(4)));
    engine.set(&[FixtureId(1)], Attribute::Intensity, Percent(0.0));
    engine.launch_row("Chorus", t0).unwrap();
    let quarter = dimmer(&engine, t0 + Duration::from_secs(1));
    assert!((40..62).contains(&quarter), "{quarter}");
}

// @req US-641, FR-1061
#[test]
fn next_recall_instantly_covers_one_recall_and_can_be_taken_back() {
    let (mut engine, _) = rig();
    let t0 = Instant::now();
    engine.toggle_next_instant();
    engine.toggle_next_instant();
    assert!(!engine.next_instant());

    engine.toggle_next_instant();
    engine.launch_row("Chorus", t0).unwrap();
    assert_eq!(dimmer(&engine, t0), 204);
    assert!(!engine.next_instant());

    engine.set(&[FixtureId(1)], Attribute::Intensity, Percent(0.0));
    engine.recall_scene("Chorus", t0).unwrap();
    assert_eq!(dimmer(&engine, t0), 0, "the following recall fades again");

    engine.toggle_next_instant();
    engine.recall_scene("Chorus", t0).unwrap();
    assert_eq!(dimmer(&engine, t0), 204);
    assert!(!engine.next_instant());
}

// @req US-642, FR-1074
#[test]
fn renames_follow_into_the_actions_and_deleted_targets_stay() {
    let (mut engine, _) = rig();
    let mut cue = button("Cue", 1);
    cue.press = vec![
        Action::RecallScene {
            name: "Chorus".into(),
        },
        Action::StartEffect {
            name: "Strobe".into(),
        },
        Action::FlashGroup {
            group: "Front".into(),
        },
        Action::LaunchRow {
            scene: "Chorus".into(),
        },
    ];
    cue.release = vec![Action::StopEffect {
        name: "Strobe".into(),
    }];
    engine.set_layout(layout(vec![cue])).unwrap();

    engine.rename_scene("Chorus", "Verse").unwrap();
    engine.rename_effect_instance("Strobe", "Hit").unwrap();
    engine.rename_group("Front", "Back").unwrap();

    let cue = engine.layouts()[0].pages[0].controls[0].clone();
    assert_eq!(
        cue.press,
        [
            Action::RecallScene {
                name: "Verse".into()
            },
            Action::StartEffect { name: "Hit".into() },
            Action::FlashGroup {
                group: "Back".into()
            },
            Action::LaunchRow {
                scene: "Verse".into()
            },
        ]
    );
    assert_eq!(cue.release, [Action::StopEffect { name: "Hit".into() }]);
    let users = engine.delete_group("Back", false).unwrap_err();
    assert!(users.0.contains("Cue"), "{users}");

    engine.delete_scene("Verse").unwrap();
    engine.remove_effect_instance("Hit").unwrap();
    let after = engine.layouts()[0].pages[0].controls[0].clone();
    assert_eq!(after.press, cue.press);
}

// @req US-641, FR-1056, FR-846
#[test]
fn a_latch_button_keeps_a_switch_input_on_and_a_flash_action_does_not() {
    let mut latch = button("Latch", 1);
    latch.latch = true;
    let mut hit = button("Hit", 2);
    hit.press = vec![Action::FlashSwitch];
    let (mut engine, _) = rig();
    engine.set_layout(layout(vec![latch, hit])).unwrap();
    engine
        .set_effect_definition(definition(
            "Gate",
            vec![input("On", LaneType::Switch, 1.0)],
            Vec::new(),
            &["On"],
        ))
        .unwrap();
    for (name, control) in [("A", "Latch"), ("B", "Hit")] {
        engine
            .set_effect_instance(EffectInstance {
                name: name.into(),
                definition: "Gate".into(),
                targets: vec![group("Front")],
                inputs: [(
                    "On".into(),
                    dmx_studio::effects::EffectConnection::Control {
                        control: control.into(),
                    },
                )]
                .into(),
                ..EffectInstance::default()
            })
            .unwrap();
    }
    engine.set_control_level("Latch", 100.0);
    engine.set_control_level("Hit", 100.0);
    assert_eq!(engine.switched_on(), ["Latch"]);
}
