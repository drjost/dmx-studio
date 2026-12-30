// Masters of output channels: any fader, knob, group fader or effect output
// multiplies the mix result of a channel (US-894, US-895; ADR-0185).
//
// Everything goes through the client messages and the running engine, as a
// device does it. "masters" of the state and of the show file is read as JSON.

use crate::common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::effects::{add, definition, drives, group as effect_group, input, read, steady, step};
use common::fixture_type;
use dmx_studio::effects::{BuiltIn, EffectInput, EffectInstance, LaneType, StepKind};
use dmx_studio::engine::{
    self, Attribute, ChannelDetail, Command, Engine, EngineHandle, FixtureId, FlowChannel,
    FlowQuery, Master, MasterInput, MasterTarget, Mode, Percent, Quantise, Running, State,
};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, Page, ROWS, RowDrive,
};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Project};
use dmx_studio::web::ClientMessage;
use serde_json::{Value, json};

const INTENSITY: Attribute = Attribute::Intensity;
const RED: Attribute = Attribute::Red;

/// Eight pars "PAR 1" to "PAR 8" with intensity and red in the group
/// "Front PARs", one "Wash" of the same type with a pan in the group "Back".
/// The scene "Look" holds the pars at 80 % intensity and red and is recalled.
/// The Live page has the unlinked faders "Front dim" and "All stage" and the
/// fader "Back dim" with a row on the intensity of "Back".
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[INTENSITY, RED]);
    let wash = fixture_type("Wash", &[INTENSITY, RED, Attribute::Pan]);
    let mut ids: Vec<FixtureId> = (0..8u16)
        .map(|i| {
            engine
                .add_fixture(&format!("PAR {}", i + 1), &par, "Standard", 1, 1 + 2 * i)
                .unwrap()
        })
        .collect();
    ids.push(
        engine
            .add_fixture("Wash", &wash, "Standard", 1, 101)
            .unwrap(),
    );
    engine.save_group("Front PARs", &ids[..8]).unwrap();
    engine.save_group("Back", &ids[8..]).unwrap();
    engine.set_quantise(Quantise::None);
    engine.set(&ids[..8], INTENSITY, Percent(80.0));
    engine.set(&ids[..8], RED, Percent(80.0));
    engine
        .save_scene("Look", &ids[..8], Duration::ZERO)
        .unwrap();
    engine.recall_scene("Look", Instant::now()).unwrap();
    let mut back = Control::new("Back dim", ControlKind::Fader, 3, 1, 1, 3);
    back.rows = vec![intensity_row("Back")];
    engine
        .set_layout(layout(vec![
            Control::new("Front dim", ControlKind::Fader, 1, 1, 1, 3),
            Control::new("All stage", ControlKind::Fader, 2, 1, 1, 3),
            back,
        ]))
        .unwrap();
    (engine, ids)
}

fn intensity_row(group: &str) -> LinkRow {
    LinkRow {
        target: Link::Group { name: group.into() },
        drive: RowDrive::Attribute {
            attribute: INTENSITY,
        },
        send: 100.0,
    }
}

fn layout(controls: Vec<Control>) -> Layout {
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            name: "Show".into(),
            controls,
            left_out: Vec::new(),
        }],
    }
}

/// The running engine and what a device does with it.
struct Desk {
    /// Taken when it is stopped.
    running: Option<Running>,
    handle: EngineHandle,
    runtime: tokio::runtime::Runtime,
}

impl Drop for Desk {
    fn drop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop();
        }
    }
}

fn start(engine: Engine) -> Desk {
    let running = engine::spawn(engine, Output::new().unwrap());
    let handle = running.handle();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let desk = Desk {
        running: Some(running),
        handle,
        runtime,
    };
    // No DMX leaves the computer.
    desk.ok(json!({"type": "SetOutputEnabled", "enabled": false}));
    desk
}

fn desk() -> (Desk, Vec<FixtureId>) {
    let (engine, ids) = rig();
    (start(engine), ids)
}

fn control(name: &str) -> Value {
    json!({"from": "Control", "control": name})
}

fn group_fader(group: &str, channel: &str) -> Value {
    json!({"from": "GroupChannel", "group": group, "channel": channel})
}

fn effect_output(instance: &str) -> Value {
    json!({"from": "Output", "instance": instance, "output": "Level"})
}

fn front() -> Value {
    json!({"type": "Group", "group": "Front PARs"})
}

fn only(id: FixtureId) -> Value {
    json!({"type": "Fixture", "fixture": id})
}

fn control_master(name: &str, target: MasterTarget) -> Master {
    Master {
        input: MasterInput::Control {
            control: name.into(),
        },
        target,
        attribute: INTENSITY,
    }
}

fn master(input: Value, target: Value, attribute: Attribute) -> Value {
    json!({"input": input, "target": target, "attribute": attribute})
}

impl Desk {
    /// Sends a client message and waits for the answer of the engine.
    fn send(&self, message: Value) -> Result<(), String> {
        let text = message.to_string();
        let parsed: ClientMessage =
            serde_json::from_value(message).unwrap_or_else(|e| panic!("{text}: {e}"));
        let command = Command::try_from(parsed)
            .ok()
            .unwrap_or_else(|| panic!("no engine command: {text}"));
        self.runtime
            .block_on(self.handle.execute(command))
            .map_err(|e| e.to_string())
    }

    #[track_caller]
    fn ok(&self, message: Value) {
        let text = message.to_string();
        self.send(message)
            .unwrap_or_else(|e| panic!("{text} refused: {e}"));
    }

    #[track_caller]
    fn add(&self, input: Value, target: Value, attribute: Attribute) {
        self.ok(json!({"type": "AddMaster", "master": master(input, target, attribute)}));
    }

    #[track_caller]
    fn remove(&self, input: Value, target: Value, attribute: Attribute) {
        self.ok(json!({"type": "RemoveMaster", "master": master(input, target, attribute)}));
    }

    #[track_caller]
    fn level(&self, control: &str, level: f32) {
        self.ok(json!({"type": "SetControlLevel", "control": control, "level": level}));
    }

    fn channel(&self, id: FixtureId, attribute: Attribute) -> FlowChannel {
        let report = self
            .runtime
            .block_on(
                self.handle
                    .report(FlowQuery::Fixtures { fixtures: vec![id] }),
            )
            .unwrap();
        report.fixtures[0]
            .channels
            .iter()
            .find(|c| c.attribute == attribute)
            .expect("the channel")
            .clone()
    }

    /// The output of a channel of a fixture, of a 16-bit one its coarse byte.
    fn out(&self, id: FixtureId, attribute: Attribute) -> u8 {
        self.channel(id, attribute).dmx[0]
    }

    #[track_caller]
    fn assert_out(&self, id: FixtureId, attribute: Attribute, percent: f32, what: &str) {
        let actual = self.out(id, attribute);
        let expected = Percent(percent).to_dmx();
        assert!(
            actual.abs_diff(expected) <= 1,
            "{what}: {actual}, expected {expected}"
        );
    }

    /// Waits until the engine publishes a state that fulfils `check`.
    #[track_caller]
    fn published(&self, what: &str, check: impl Fn(&State) -> bool) -> Arc<State> {
        let state = self.handle.state();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let current = state.borrow().clone();
            if check(&current) {
                return current;
            }
            assert!(Instant::now() < deadline, "not published: {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Waits until the published state lists exactly these masters.
    #[track_caller]
    fn assert_masters(&self, expected: &[Value]) {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let current = masters_of(&self.handle.state().borrow().clone());
            if current.len() == expected.len() && expected.iter().all(|m| current.contains(m)) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "masters {current:?}, expected {expected:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The master entries of the flow report that come from inputs.
    fn inputs(&self, id: FixtureId, attribute: Attribute) -> Vec<Value> {
        let masters = serde_json::to_value(self.channel(id, attribute).masters).unwrap();
        masters
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["kind"] == "Input")
            .cloned()
            .collect()
    }

    /// Adds a group Front PARs master "Front dim" at 50 % on the intensity.
    #[track_caller]
    fn front_dim_at_half(&self) {
        self.level("Front dim", 50.0);
        self.add(control("Front dim"), front(), INTENSITY);
    }
}

fn masters_of(state: &State) -> Vec<Value> {
    serde_json::to_value(state).unwrap()["masters"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

// @req US-894, FR-1596, FR-1597, FR-1599
#[test]
fn a_group_master_at_half_dims_all_eight_pars_after_the_mix() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();

    for &id in &ids[..8] {
        desk.assert_out(id, INTENSITY, 40.0, "80 % from the scene at 50 %");
        let rows = desk.inputs(id, INTENSITY);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0]["name"], "Front dim");
    }
    desk.assert_out(ids[0], RED, 80.0, "another channel is not dimmed");
    desk.published("the output frame", |s| {
        let values = &s.universes[0].values;
        values[0].abs_diff(Percent(40.0).to_dmx()) <= 1
            && values[14].abs_diff(Percent(40.0).to_dmx()) <= 1
    });
}

// @req US-894, FR-1597
#[test]
fn two_masters_and_the_grand_master_multiply_in_series() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();
    desk.ok(json!({"type": "SetGrandMaster", "level": 50.0}));
    desk.level("All stage", 50.0);

    desk.add(control("All stage"), front(), INTENSITY);

    desk.assert_out(ids[0], INTENSITY, 10.0, "80 x 50 x 50 x 50 %");
    let channel = desk.channel(ids[0], INTENSITY);
    let kinds: Vec<Value> = serde_json::to_value(channel.masters)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        // FR-541's group master remains in this unit and has its own GroupMaster entry.
        .filter(|m| m["kind"] != "GroupMaster")
        .map(|m| m["kind"].clone())
        .collect();
    assert_eq!(kinds, ["Input", "Input", "GrandMaster"]);
}

// @req FR-1601, FR-1602
#[test]
fn signal_flow_lists_a_master_with_its_input_value_and_target() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();

    let rows = desk.inputs(ids[2], INTENSITY);

    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["input"], control("Front dim"));
    assert_eq!(rows[0]["name"], "Front dim");
    assert_eq!(rows[0]["percent"].as_f64(), Some(50.0));
    assert_eq!(rows[0]["target"], front());
    assert!(rows[0]["off"].is_null(), "{rows:?}");
    let sources = desk.channel(ids[2], INTENSITY).sources;
    assert!(
        sources.iter().all(|s| s.name != "Front dim"),
        "a master is not a source: {sources:?}"
    );
}

// @req US-894, FR-1599
#[test]
fn a_master_for_one_fixture_scales_only_its_channel() {
    let (desk, ids) = desk();
    desk.level("Front dim", 50.0);

    desk.add(control("Front dim"), only(ids[0]), RED);

    desk.assert_out(ids[0], RED, 40.0, "red of PAR 1");
    desk.assert_out(ids[0], INTENSITY, 80.0, "intensity of PAR 1");
    desk.assert_out(ids[1], RED, 80.0, "red of PAR 2");
}

// @req US-894, FR-1597
#[test]
fn a_value_set_by_hand_is_multiplied_by_the_master() {
    let (desk, ids) = desk();
    desk.ok(json!({"type": "SetByHand", "fixtures": [ids[0]],
        "attribute": INTENSITY, "level": 60.0}));

    desk.front_dim_at_half();

    desk.assert_out(ids[0], INTENSITY, 30.0, "by hand 60 % at 50 %");
}

// @req US-894, FR-1597
#[test]
fn a_held_flash_is_multiplied_by_the_master() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();

    desk.ok(json!({"type": "PressFlash",
        "target": {"type": "Fixtures", "fixtures": [ids[0]]}}));

    desk.assert_out(ids[0], INTENSITY, 50.0, "full at 50 %");
}

// @req US-894, FR-1597
#[test]
fn mute_solo_and_blackout_still_make_a_mastered_fixture_dark() {
    let (desk, ids) = desk();
    desk.level("Front dim", 100.0);
    desk.add(control("Front dim"), front(), INTENSITY);
    let fixture = json!({"kind": "Fixture", "id": ids[0]});

    desk.ok(json!({"type": "SetMute", "target": fixture, "on": true}));
    desk.assert_out(ids[0], INTENSITY, 0.0, "muted fixture");
    desk.ok(json!({"type": "SetMute", "target": fixture, "on": false}));
    desk.ok(json!({"type": "SetSolo",
        "target": {"kind": "Fixture", "id": ids[1]}, "on": true}));
    desk.assert_out(ids[0], INTENSITY, 0.0, "another one is soloed");
    desk.ok(json!({"type": "SetSolo",
        "target": {"kind": "Fixture", "id": ids[1]}, "on": false}));
    desk.ok(json!({"type": "SetBlackout", "active": true}));
    desk.assert_out(ids[0], INTENSITY, 0.0, "blackout");
}

// @req US-895, FR-1596, FR-1602
#[test]
fn a_group_fader_is_a_master_and_counts_as_full_while_released() {
    let (desk, ids) = desk();

    desk.add(group_fader("Back", "Intensity"), front(), INTENSITY);

    desk.assert_out(ids[0], INTENSITY, 80.0, "never moved: released");
    let rows = desk.inputs(ids[0], INTENSITY);
    assert_eq!(rows[0]["percent"].as_f64(), Some(100.0), "{rows:?}");
    assert_eq!(rows[0]["off"], "Released", "{rows:?}");
    desk.ok(json!({"type": "SetGroupChannelByHand", "group": "Back",
        "channel": "Intensity", "level": 25.0}));
    desk.assert_out(ids[0], INTENSITY, 20.0, "80 % at 25 %");
    desk.ok(json!({"type": "ReleaseGroupChannel", "group": "Back",
        "channel": "Intensity"}));
    desk.assert_out(ids[0], INTENSITY, 80.0, "released again");
}

/// A desk with an instance "Beat" on "Back" that publishes 70 % as "Level".
fn with_beat() -> (Desk, Vec<FixtureId>) {
    let (mut engine, ids) = rig();
    engine.set_effect_definition(steady("Flat", 178.5)).unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Beat".into(),
            definition: "Flat".into(),
            targets: vec![effect_group("Back")],
            channels: drives(&[("Level", INTENSITY)]),
            ..EffectInstance::default()
        })
        .unwrap();
    (start(engine), ids)
}

// @req US-895, FR-1596, FR-1602
#[test]
fn an_effect_output_is_a_master_and_counts_as_full_while_the_effect_stops() {
    let (desk, ids) = with_beat();
    desk.add(effect_output("Beat"), front(), INTENSITY);

    desk.assert_out(ids[0], INTENSITY, 80.0, "not running");
    assert_eq!(desk.inputs(ids[0], INTENSITY)[0]["off"], "NotRunning");
    desk.ok(json!({"type": "StartEffect", "name": "Beat"}));
    desk.assert_out(ids[0], INTENSITY, 56.0, "80 % at 70 %");
    let rows = desk.inputs(ids[0], INTENSITY);
    assert!(
        (rows[0]["percent"].as_f64().unwrap() - 70.0).abs() < 0.5,
        "{rows:?}"
    );
    desk.ok(json!({"type": "StopEffect", "name": "Beat"}));
    desk.assert_out(ids[0], INTENSITY, 80.0, "stopped");
}

// @req US-895, FR-1602
#[test]
fn a_master_from_an_effect_output_follows_its_value_in_every_frame() {
    let (desk, ids) = with_beat();
    let mut fed = desk.published("the instance", |s| !s.effects.instances.is_empty());
    let mut beat = Arc::make_mut(&mut fed).effects.instances.remove(0);
    beat.inputs.insert(
        "Level".into(),
        serde_json::from_value(control("All stage")).unwrap(),
    );
    desk.ok(json!({"type": "SetEffectInstance", "instance": beat}));
    desk.ok(json!({"type": "StartEffect", "name": "Beat"}));
    desk.add(effect_output("Beat"), front(), INTENSITY);

    desk.level("All stage", 50.0);
    desk.assert_out(ids[0], INTENSITY, 40.0, "80 % at 50 %");
    desk.level("All stage", 25.0);
    desk.assert_out(ids[0], INTENSITY, 20.0, "80 % at 25 %");
}

// @req US-895, FR-1602
#[test]
fn a_fader_never_moved_that_shows_zero_makes_the_channel_dark() {
    let (desk, ids) = desk();

    desk.add(control("Front dim"), front(), INTENSITY);

    desk.assert_out(ids[0], INTENSITY, 0.0, "the fader stands at 0 %");
    let rows = desk.inputs(ids[0], INTENSITY);
    assert_eq!(rows[0]["percent"].as_f64(), Some(0.0), "{rows:?}");
    assert!(rows[0]["off"].is_null(), "it counts: {rows:?}");
}

// @req US-895, FR-1602
#[test]
fn a_fader_never_moved_counts_with_the_position_it_shows() {
    let (mut engine, ids) = rig();
    // "Back dim" shows the intensity of "Back", which it was never moved to.
    engine.set_by_hand(&ids[8..], INTENSITY, Percent(60.0));
    let desk = start(engine);

    desk.add(control("Back dim"), front(), INTENSITY);

    desk.assert_out(ids[0], INTENSITY, 48.0, "80 % at 60 %");
}

// @req US-895, FR-1602
#[test]
fn a_muted_input_counts_as_full_and_dims_again_when_unmuted() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();

    desk.ok(json!({"type": "SetControlMute", "control": "Front dim", "on": true}));

    desk.assert_out(ids[0], INTENSITY, 80.0, "muted");
    let rows = desk.inputs(ids[0], INTENSITY);
    assert_eq!(rows[0]["off"], "Muted", "{rows:?}");
    assert_eq!(rows[0]["percent"].as_f64(), Some(100.0), "{rows:?}");
    desk.ok(json!({"type": "SetControlMute", "control": "Front dim", "on": false}));
    desk.assert_out(ids[0], INTENSITY, 40.0, "unmuted");
}

// @req US-895, FR-1602
#[test]
fn a_muted_effect_counts_as_full() {
    let (desk, ids) = with_beat();
    desk.ok(json!({"type": "StartEffect", "name": "Beat"}));
    desk.add(effect_output("Beat"), front(), INTENSITY);

    desk.ok(json!({"type": "SetEffectMute", "instance": "Beat", "on": true}));

    desk.assert_out(ids[0], INTENSITY, 80.0, "muted");
    assert_eq!(desk.inputs(ids[0], INTENSITY)[0]["off"], "Muted");
}

// @req US-894, FR-1599
#[test]
fn an_input_connected_for_the_group_and_the_fixture_counts_once() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();

    desk.add(control("Front dim"), only(ids[0]), INTENSITY);

    desk.assert_out(ids[0], INTENSITY, 40.0, "once, not 20 %");
    let rows = desk.inputs(ids[0], INTENSITY);
    assert_eq!(rows.len(), 1, "{rows:?}");
}

// @req FR-1596
#[test]
fn adding_the_same_master_twice_changes_nothing() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();

    desk.add(control("Front dim"), front(), INTENSITY);

    desk.assert_masters(&[master(control("Front dim"), front(), INTENSITY)]);
    desk.assert_out(ids[0], INTENSITY, 40.0, "once");
}

// @req FR-1596
#[test]
fn a_fader_linked_on_two_pages_is_one_input() {
    let (mut engine, ids) = rig();
    let mut desk_layout = engine.layouts()[0].clone();
    desk_layout.pages.push(Page {
        name: "Again".into(),
        controls: vec![Control::new("Front dim", ControlKind::Fader, 1, 1, 1, 3)],
        left_out: Vec::new(),
    });
    engine.set_layout(desk_layout).unwrap();
    let desk = start(engine);

    desk.front_dim_at_half();

    desk.assert_out(ids[0], INTENSITY, 40.0, "once");
    assert_eq!(desk.inputs(ids[0], INTENSITY).len(), 1);
}

// @req US-894, FR-1600
#[test]
fn removing_a_group_master_ends_it_for_the_group_and_leaves_other_links() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();
    desk.add(control("Front dim"), front(), RED);
    desk.level("All stage", 50.0);
    desk.add(control("All stage"), front(), INTENSITY);

    desk.remove(control("Front dim"), front(), INTENSITY);

    for &id in &ids[..8] {
        desk.assert_out(id, INTENSITY, 40.0, "only All stage");
        desk.assert_out(id, RED, 40.0, "Front dim stays on red");
    }
    desk.assert_masters(&[
        master(control("Front dim"), front(), RED),
        master(control("All stage"), front(), INTENSITY),
    ]);
}

// @req US-895, FR-1599, FR-1603
#[test]
fn a_group_master_follows_the_fixtures_that_join_and_leave() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();
    desk.ok(json!({"type": "SetByHand", "fixtures": [ids[8]],
        "attribute": INTENSITY, "level": 80.0}));

    desk.ok(json!({"type": "SetGroupFixtures", "name": "Front PARs",
        "fixtures": [ids[1], ids[8]]}));

    desk.assert_out(ids[8], INTENSITY, 40.0, "joined");
    desk.assert_out(ids[1], INTENSITY, 40.0, "stays");
    desk.assert_out(ids[0], INTENSITY, 80.0, "left");
}

// @req US-895, FR-1603
#[test]
fn a_renamed_group_and_control_keep_their_master() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();

    desk.ok(json!({"type": "RenameGroup", "from": "Front PARs", "to": "Stage"}));
    let state = desk.published("renamed group", |s| {
        s.groups.iter().any(|g| g.name == "Stage")
    });
    let mut renamed = state.layouts[0].clone();
    renamed.pages[0].controls[0].name = "Dimmer".into();
    desk.ok(json!({"type": "SetLayout", "layout": renamed}));

    desk.assert_masters(&[master(
        control("Dimmer"),
        json!({"type": "Group", "group": "Stage"}),
        INTENSITY,
    )]);
    desk.assert_out(ids[0], INTENSITY, 40.0, "still dimmed");
}

// @req US-895, FR-1603
#[test]
fn a_renamed_fixture_keeps_its_master() {
    let (desk, ids) = desk();
    desk.level("Front dim", 50.0);
    desk.add(control("Front dim"), only(ids[0]), INTENSITY);

    desk.ok(json!({"type": "EditFixtures", "fixtures": [ids[0]],
        "edit": {"name": "Spot", "mode": null, "universe": null, "addresses": null},
        "confirmed": false}));

    desk.assert_masters(&[master(control("Front dim"), only(ids[0]), INTENSITY)]);
    desk.assert_out(ids[0], INTENSITY, 40.0, "still dimmed");
}

// @req US-895, FR-1603
#[test]
fn a_renamed_effect_instance_keeps_its_master() {
    let (desk, ids) = with_beat();
    desk.ok(json!({"type": "StartEffect", "name": "Beat"}));
    desk.add(effect_output("Beat"), front(), INTENSITY);

    desk.ok(json!({"type": "RenameEffectInstance", "from": "Beat", "to": "Pulse"}));

    desk.assert_masters(&[master(effect_output("Pulse"), front(), INTENSITY)]);
    desk.assert_out(ids[0], INTENSITY, 56.0, "still dimmed");
}

// @req US-895, FR-1603
#[test]
fn a_renamed_group_channel_keeps_its_master_and_a_deleted_one_loses_it() {
    let (desk, ids) = desk();
    desk.ok(json!({"type": "CreateGroupChannel", "group": "Back", "name": "Warm"}));
    desk.add(group_fader("Back", "Warm"), front(), INTENSITY);

    desk.ok(json!({"type": "RenameGroupChannel", "group": "Back",
        "from": "Warm", "to": "Hot"}));
    desk.assert_masters(&[master(group_fader("Back", "Hot"), front(), INTENSITY)]);
    desk.ok(json!({"type": "DeleteGroupChannel", "group": "Back", "channel": "Hot"}));

    desk.assert_masters(&[]);
    desk.assert_out(ids[0], INTENSITY, 80.0, "no master left");
}

// @req US-895, FR-1603
#[test]
fn a_deleted_fader_takes_its_masters_and_leaves_the_others() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();
    desk.level("All stage", 50.0);
    desk.add(control("All stage"), front(), INTENSITY);
    let state = desk.published("layout", |s| !s.layouts.is_empty());
    let mut without = state.layouts[0].clone();
    without.pages[0].controls.remove(0);

    desk.ok(json!({"type": "SetLayout", "layout": without}));

    desk.assert_masters(&[master(control("All stage"), front(), INTENSITY)]);
    desk.assert_out(ids[0], INTENSITY, 40.0, "only All stage");
}

// @req US-895, FR-1603
#[test]
fn a_deleted_group_takes_its_master_connections() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();

    desk.ok(json!({"type": "DeleteGroup", "name": "Front PARs", "confirmed": true}));

    desk.assert_masters(&[]);
    desk.assert_out(ids[0], INTENSITY, 80.0, "no master left");
}

// @req US-895, FR-1603
#[test]
fn a_deleted_group_of_a_group_fader_input_takes_its_masters() {
    let (desk, _) = desk();
    desk.add(group_fader("Back", "Intensity"), front(), INTENSITY);

    desk.ok(json!({"type": "DeleteGroup", "name": "Back", "confirmed": true}));

    desk.assert_masters(&[]);
}

// @req US-895, FR-1603
#[test]
fn a_deleted_fixture_takes_its_master_connections() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();
    desk.add(control("Front dim"), only(ids[0]), RED);

    desk.ok(json!({"type": "RemoveFixtures", "fixtures": [ids[0]], "confirmed": true}));

    desk.assert_masters(&[master(control("Front dim"), front(), INTENSITY)]);
}

// @req US-895, FR-1603
#[test]
fn a_deleted_effect_instance_takes_its_masters() {
    let (desk, ids) = with_beat();
    desk.ok(json!({"type": "StartEffect", "name": "Beat"}));
    desk.add(effect_output("Beat"), front(), INTENSITY);

    desk.ok(json!({"type": "RemoveEffectInstance", "name": "Beat"}));

    desk.assert_masters(&[]);
    desk.assert_out(ids[0], INTENSITY, 80.0, "no master left");
}

// @req US-894, FR-1603
#[test]
fn a_saved_show_keeps_its_masters() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();
    desk.add(control("All stage"), only(ids[0]), RED);
    let state = desk.published("masters", |s| masters_of(s).len() == 2);

    let file = projects::to_file(&Project::from_state("Show", &state)).unwrap();
    let written: Value = serde_json::from_slice(&file).unwrap();
    assert_eq!(written["masters"].as_array().map(Vec::len), Some(2));
    let mut reopened = Engine::new();
    reopened
        .load_project(
            &projects::from_file(&file).unwrap(),
            Instant::now(),
            Duration::ZERO,
        )
        .unwrap();
    let reopened = start(reopened);

    reopened.assert_masters(&masters_of(&state));
}

/// Refused with a reason, and nothing is connected.
#[track_caller]
fn assert_refused(desk: &Desk, input: Value, target: Value, attribute: Attribute) {
    let before = masters_of(&desk.handle.state().borrow().clone());
    let what = master(input, target, attribute);
    match desk.send(json!({"type": "AddMaster", "master": what})) {
        Ok(()) => panic!("accepted: {what}"),
        Err(reason) => assert!(!reason.is_empty()),
    }
    desk.channel(FixtureId(1), INTENSITY);
    desk.assert_masters(&before);
}

// @req FR-1596
#[test]
fn a_master_with_an_unknown_end_is_refused() {
    let (desk, _) = with_beat();
    assert_refused(&desk, control("Nobody"), front(), INTENSITY);
    assert_refused(
        &desk,
        group_fader("Nowhere", "Intensity"),
        front(),
        INTENSITY,
    );
    assert_refused(&desk, group_fader("Back", "Nothing"), front(), INTENSITY);
    assert_refused(&desk, effect_output("Nothing"), front(), INTENSITY);
    assert_refused(
        &desk,
        json!({"from": "Output", "instance": "Beat", "output": "Nothing"}),
        front(),
        INTENSITY,
    );
    assert_refused(
        &desk,
        control("Front dim"),
        json!({"type": "Group", "group": "Nowhere"}),
        INTENSITY,
    );
    assert_refused(&desk, control("Front dim"), only(FixtureId(999)), INTENSITY);
}

// @req US-894, FR-1598
#[test]
fn only_intensity_and_additive_colours_take_a_master() {
    let (desk, ids) = desk();
    assert_refused(&desk, control("Front dim"), only(ids[8]), Attribute::Pan);
    for attribute in [
        Attribute::Tilt,
        Attribute::Gobo,
        Attribute::Cyan,
        Attribute::Magenta,
        Attribute::Yellow,
    ] {
        assert_refused(&desk, control("Front dim"), front(), attribute);
    }
    for attribute in [
        Attribute::Intensity,
        Attribute::Red,
        Attribute::Green,
        Attribute::Blue,
        Attribute::White,
        Attribute::Amber,
        Attribute::Lime,
        Attribute::UV,
    ] {
        desk.add(control("Front dim"), front(), attribute);
    }
}

// @req US-894, FR-1596
#[test]
fn a_source_of_a_channel_cannot_become_its_master() {
    let (desk, ids) = desk();
    let back = json!({"type": "Group", "group": "Back"});
    assert_refused(&desk, control("Back dim"), back.clone(), INTENSITY);
    assert_refused(&desk, control("Back dim"), only(ids[8]), INTENSITY);
    assert_refused(
        &desk,
        group_fader("Back", "Intensity"),
        back.clone(),
        INTENSITY,
    );
    // On another channel it can be both.
    desk.add(control("Back dim"), back, RED);
    desk.add(control("Back dim"), front(), INTENSITY);
}

// @req FR-1596
#[test]
fn an_effect_that_drives_a_channel_cannot_become_its_master() {
    let (desk, ids) = with_beat();
    assert_refused(
        &desk,
        effect_output("Beat"),
        json!({"type": "Group", "group": "Back"}),
        INTENSITY,
    );
    assert_refused(&desk, effect_output("Beat"), only(ids[8]), INTENSITY);
}

// @req FR-1596
#[test]
fn a_master_of_a_channel_cannot_become_its_source() {
    let (desk, _) = desk();
    desk.front_dim_at_half();
    let state = desk.published("layout", |s| !s.layouts.is_empty());
    let mut linked = state.layouts[0].clone();
    linked.pages[0].controls[0].rows = vec![intensity_row("Front PARs")];

    let answer = desk.send(json!({"type": "SetLayout", "layout": linked}));

    assert!(answer.is_err(), "linked as a source of what it masters");
}

// @req US-895, FR-1597
#[test]
fn freeze_holds_the_output_when_a_master_changes() {
    let (desk, ids) = desk();
    desk.ok(json!({"type": "SetFreeze", "active": true}));

    desk.front_dim_at_half();

    desk.assert_out(ids[0], INTENSITY, 80.0, "frozen");
    desk.ok(json!({"type": "SetFreeze", "active": false}));
    desk.assert_out(ids[0], INTENSITY, 40.0, "unfrozen");
}

/// Half of the value before it.
fn halve() -> EffectInstance {
    EffectInstance {
        name: "Halve".into(),
        definition: "Half".into(),
        targets: vec![effect_group("Front PARs")],
        channels: drives(&[("Level", INTENSITY)]),
        ..EffectInstance::default()
    }
}

// @req FR-1597
#[test]
fn an_effect_after_the_mix_is_multiplied_by_the_master() {
    let (mut engine, ids) = rig();
    let before = EffectInput {
        builtin: Some(BuiltIn::Before),
        ..input("Before", LaneType::Dmx8, 0.0)
    };
    let times = read(
        step(
            1,
            StepKind::Math,
            &[("b", 0.5), ("operation", 2.0)],
            &[add("Level")],
        ),
        "a",
        "Before",
    );
    engine
        .set_effect_definition(definition("Half", vec![before], vec![times], &["Level"]))
        .unwrap();
    engine.set_effect_instance(halve()).unwrap();
    engine.start_effect("Halve", Instant::now()).unwrap();
    let desk = start(engine);

    desk.front_dim_at_half();

    desk.assert_out(ids[0], INTENSITY, 20.0, "80 %, halved, at 50 %");
}

// @req FR-1597
#[test]
fn a_master_multiplies_all_bytes_of_a_16_bit_channel() {
    let (mut engine, _) = rig();
    let mut fine = fixture_type("Fine", &[]);
    fine.modes = vec![Mode {
        name: "Standard".into(),
        channels: vec![INTENSITY, INTENSITY],
        details: vec![
            ChannelDetail::default(),
            ChannelDetail {
                fine_of: Some(0),
                ..ChannelDetail::default()
            },
        ],
    }];
    let id = engine
        .add_fixture("Fine", &fine, "Standard", 1, 201)
        .unwrap();
    engine.set_by_hand(&[id], INTENSITY, Percent(100.0));
    let desk = start(engine);
    desk.level("Front dim", 50.0);

    desk.add(control("Front dim"), only(id), INTENSITY);

    let dmx = desk.channel(id, INTENSITY).dmx;
    let value = u16::from_be_bytes([dmx[0], dmx[1]]);
    assert!(value.abs_diff(32768) <= 1, "{dmx:?}");
}

// @req US-895, FR-1602
#[test]
fn a_recalled_master_fader_dims_at_the_position_shown_during_its_fade() {
    let (mut engine, ids) = rig();
    let id = ids[0];
    let start = Instant::now();
    engine.set_control_level("Front dim", 100.0);
    let scene = engine.save_scene_as_new(start).unwrap();
    engine
        .set_scene_fade(&scene, Duration::from_secs(2))
        .unwrap();
    engine.set_control_level("Front dim", 0.0);
    engine
        .add_master(control_master(
            "Front dim",
            MasterTarget::Fixture { fixture: id },
        ))
        .unwrap();

    engine.recall_scene(&scene, start).unwrap();
    for (elapsed, shown, expected) in [(0, 0.0, 0), (1, 50.0, 102), (2, 100.0, 204)] {
        let now = start + Duration::from_secs(elapsed);
        engine.tick(now);
        let actual = engine.frame_at(now).universe(1)[0];
        assert_eq!(actual, expected, "at {elapsed}s, master shows {shown}%");
    }
}

// @req US-894, FR-1597
#[test]
fn two_masters_round_the_eight_bit_product_only_once() {
    let (mut engine, ids) = rig();
    engine.set_by_hand(&[ids[0]], INTENSITY, Percent(5.0 * 100.0 / 255.0));
    let desk = start(engine);
    desk.level("Front dim", 50.0);
    desk.level("All stage", 50.0);
    desk.add(control("Front dim"), only(ids[0]), INTENSITY);
    desk.add(control("All stage"), only(ids[0]), INTENSITY);

    assert_eq!(desk.out(ids[0], INTENSITY), 1, "round(5 x .5 x .5)");
}

// @req US-894, FR-1597
#[test]
fn a_master_and_grand_master_round_the_eight_bit_product_only_once() {
    let (mut engine, ids) = rig();
    engine.set_by_hand(&[ids[0]], INTENSITY, Percent(5.0 * 100.0 / 255.0));
    let desk = start(engine);
    desk.level("Front dim", 50.0);
    desk.add(control("Front dim"), only(ids[0]), INTENSITY);
    desk.ok(json!({"type": "SetGrandMaster", "level": 50.0}));

    assert_eq!(desk.out(ids[0], INTENSITY), 1, "round(5 x .5 x .5)");
}

// @req US-894, FR-1597
#[test]
fn two_masters_round_the_sixteen_bit_product_only_once() {
    let (mut engine, _) = rig();
    let mut fine = fixture_type("Fine rounding", &[]);
    fine.modes = vec![Mode {
        name: "Standard".into(),
        channels: vec![INTENSITY, INTENSITY],
        details: vec![
            ChannelDetail::default(),
            ChannelDetail {
                fine_of: Some(0),
                ..ChannelDetail::default()
            },
        ],
    }];
    let id = engine
        .add_fixture("Fine rounding", &fine, "Standard", 1, 201)
        .unwrap();
    engine.set_by_hand(&[id], INTENSITY, Percent(101.0 * 100.0 / 65535.0));
    let desk = start(engine);
    desk.level("Front dim", 50.0);
    desk.level("All stage", 50.0);
    desk.add(control("Front dim"), only(id), INTENSITY);
    desk.add(control("All stage"), only(id), INTENSITY);

    let dmx = desk.channel(id, INTENSITY).dmx;
    assert_eq!(
        u16::from_be_bytes([dmx[0], dmx[1]]),
        25,
        "round(101 x .5 x .5): {dmx:?}"
    );
}

// @req US-894, FR-1597
#[test]
fn a_master_and_grand_master_round_the_sixteen_bit_product_only_once() {
    let (mut engine, _) = rig();
    let mut fine = fixture_type("Fine rounding", &[]);
    fine.modes = vec![Mode {
        name: "Standard".into(),
        channels: vec![INTENSITY, INTENSITY],
        details: vec![
            ChannelDetail::default(),
            ChannelDetail {
                fine_of: Some(0),
                ..ChannelDetail::default()
            },
        ],
    }];
    let id = engine
        .add_fixture("Fine rounding", &fine, "Standard", 1, 201)
        .unwrap();
    engine.set_by_hand(&[id], INTENSITY, Percent(101.0 * 100.0 / 65535.0));
    let desk = start(engine);
    desk.level("Front dim", 50.0);
    desk.add(control("Front dim"), only(id), INTENSITY);
    desk.ok(json!({"type": "SetGrandMaster", "level": 50.0}));

    let dmx = desk.channel(id, INTENSITY).dmx;
    assert_eq!(
        u16::from_be_bytes([dmx[0], dmx[1]]),
        25,
        "round(101 x .5 x .5): {dmx:?}"
    );
}

// @req US-894, FR-1596
#[test]
fn an_explicit_live_source_link_is_refused_without_changing_the_layout_or_master() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();
    let state = desk.published("layout", |s| !s.layouts.is_empty());
    let mut linked = state.layouts[0].clone();
    linked.pages[0].controls[0].rows = vec![intensity_row("Front PARs")];

    let error = desk
        .send(json!({"type": "SetLayout", "layout": linked}))
        .unwrap_err();
    assert!(!error.is_empty());
    desk.assert_masters(&[master(control("Front dim"), front(), INTENSITY)]);
    let after = desk.published("unchanged layout", |s| !s.layouts.is_empty());
    assert_eq!(after.layouts[0], state.layouts[0]);
    desk.assert_out(ids[0], INTENSITY, 40.0, "master still acts");
}

// @req US-894, FR-1596
#[test]
fn an_explicit_effect_output_target_is_refused_without_changing_the_instance() {
    let (desk, ids) = with_beat();
    desk.ok(json!({"type": "StartEffect", "name": "Beat"}));
    desk.add(effect_output("Beat"), front(), INTENSITY);
    let state = desk.published("instance", |s| !s.effects.instances.is_empty());
    let mut changed = state.effects.instances[0].clone();
    changed.targets.push(effect_group("Front PARs"));

    let error = desk
        .send(json!({"type": "SetEffectInstance", "instance": changed}))
        .unwrap_err();
    assert!(!error.is_empty());
    desk.assert_masters(&[master(effect_output("Beat"), front(), INTENSITY)]);
    let after = desk.published("unchanged instance", |s| !s.effects.instances.is_empty());
    assert_eq!(after.effects.instances, state.effects.instances);
    desk.assert_out(ids[0], INTENSITY, 56.0, "master still acts");
}

// @req US-894, FR-1596
#[test]
fn joining_a_group_excludes_its_source_input_from_masters_on_that_channel() {
    let (desk, ids) = desk();
    desk.level("Back dim", 50.0);
    desk.add(control("Back dim"), front(), INTENSITY);
    desk.add(control("Back dim"), only(ids[0]), INTENSITY);
    desk.assert_out(ids[0], INTENSITY, 40.0, "before joining Back");

    desk.ok(json!({"type": "SetGroupFixtures", "name": "Back",
        "fixtures": [ids[8], ids[0]]}));

    desk.assert_out(
        ids[0],
        INTENSITY,
        80.0,
        "scene wins; source excludes its own master",
    );
    assert!(desk.inputs(ids[0], INTENSITY).is_empty());
    assert!(
        desk.channel(ids[0], INTENSITY)
            .sources
            .iter()
            .any(|s| s.name == "Back dim")
    );
    desk.assert_out(ids[1], INTENSITY, 40.0, "still a master elsewhere");
    desk.ok(json!({"type": "SetGroupFixtures", "name": "Back", "fixtures": [ids[8]]}));
    desk.assert_out(ids[0], INTENSITY, 40.0, "master returns when source goes");
}

// @req US-894, FR-1596
#[test]
fn rerouting_a_group_channel_makes_its_source_replace_its_master_until_the_route_goes() {
    let (desk, ids) = desk();
    let wash = ids[8];
    desk.ok(json!({"type": "SetByHand", "fixtures": [wash],
        "attribute": INTENSITY, "level": 80.0}));
    desk.ok(json!({"type": "SetGroupChannelByHand", "group": "Back",
        "channel": "Red", "level": 50.0}));
    desk.add(group_fader("Back", "Red"), only(wash), INTENSITY);
    desk.assert_out(wash, INTENSITY, 40.0, "master before reroute");

    desk.ok(
        json!({"type": "SetChannelRoute", "group": "Back", "channel": "Red",
        "route": {"fixture": wash, "attribute": INTENSITY, "scale": 100.0, "invert": false}}),
    );
    desk.ok(json!({"type": "ReleaseByHand", "fixtures": [wash]}));

    assert_eq!(
        desk.out(wash, INTENSITY),
        Percent(50.0).to_dmx(),
        "the rerouted source sends 50%, without scaling itself"
    );
    assert!(desk.inputs(wash, INTENSITY).is_empty());
    assert!(
        desk.channel(wash, INTENSITY)
            .sources
            .iter()
            .any(|s| s.name.contains("Red"))
    );
    desk.ok(json!({"type": "ResetGroupChannel", "group": "Back", "channel": "Red"}));
    desk.ok(json!({"type": "SetByHand", "fixtures": [wash],
        "attribute": INTENSITY, "level": 80.0}));
    desk.assert_out(wash, INTENSITY, 40.0, "master after route reset");
}

// @req US-894, FR-1596
#[test]
fn another_output_of_the_same_effect_can_master_a_channel_it_sources() {
    let (mut engine, ids) = rig();
    engine
        .set_effect_definition(definition(
            "Two",
            vec![
                input("Source", LaneType::Dmx8, 178.5),
                input("Dim", LaneType::Dmx8, 127.5),
            ],
            vec![],
            &["Source", "Dim"],
        ))
        .unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Two".into(),
            definition: "Two".into(),
            targets: vec![effect_group("Front PARs")],
            channels: drives(&[("Source", INTENSITY)]),
            ..EffectInstance::default()
        })
        .unwrap();
    engine.start_effect("Two", Instant::now()).unwrap();
    let desk = start(engine);

    desk.add(
        json!({"from": "Output", "instance": "Two", "output": "Dim"}),
        only(ids[0]),
        INTENSITY,
    );

    desk.assert_out(ids[0], INTENSITY, 40.0, "80% mix at 50% Dim");
    assert_eq!(desk.inputs(ids[0], INTENSITY).len(), 1);
}
