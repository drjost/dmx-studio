// Masters of output channels: any fader, knob, group fader or effect output
// multiplies the mix result of a channel (US-894, US-895; ADR-0185).
//
// Everything goes through the client messages and the running engine, as a
// device does it. "masters" of the state and of the show file is read as JSON.

use crate::common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::effects::{
    add, attribute, definition, drives, group as effect_group, input, read, steady, step,
};
use common::fixture_type;
use dmx_studio::effects::{
    BuiltIn, EffectConnection, EffectInput, EffectInstance, LaneType, StepKind,
};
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

pub(crate) const INTENSITY: Attribute = Attribute::Intensity;
pub(crate) const RED: Attribute = Attribute::Red;

/// Eight pars "PAR 1" to "PAR 8" with intensity and red in the group
/// "Front PARs", one "Wash" of the same type with a pan in the group "Back".
/// The scene "Look" holds the pars at 80 % intensity and red and is recalled.
/// The Live page has the unlinked faders "Front dim" and "All stage" and the
/// fader "Back dim" with a row on the intensity of "Back".
pub(crate) fn rig() -> (Engine, Vec<FixtureId>) {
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
            columns: None,
            rows: None,
            name: "Show".into(),
            controls,
            left_out: Vec::new(),
        }],
    }
}

/// The running engine and what a device does with it.
pub(crate) struct Desk {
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

pub(crate) fn start(engine: Engine) -> Desk {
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

pub(crate) fn desk() -> (Desk, Vec<FixtureId>) {
    let (engine, ids) = rig();
    (start(engine), ids)
}

pub(crate) fn control(name: &str) -> Value {
    json!({"from": "Control", "control": name})
}

pub(crate) fn group_fader(group: &str, channel: &str) -> Value {
    json!({"from": "GroupChannel", "group": group, "channel": channel})
}

fn effect_output(instance: &str) -> Value {
    json!({"from": "Output", "instance": instance, "output": "Level"})
}

pub(crate) fn front() -> Value {
    json!({"type": "Group", "group": "Front PARs"})
}

pub(crate) fn only(id: FixtureId) -> Value {
    json!({"type": "Fixture", "fixture": id})
}

pub(crate) fn control_master(name: &str, target: MasterTarget) -> Master {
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
    pub(crate) fn send(&self, message: Value) -> Result<(), String> {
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
    pub(crate) fn ok(&self, message: Value) {
        let text = message.to_string();
        self.send(message)
            .unwrap_or_else(|e| panic!("{text} refused: {e}"));
    }

    #[track_caller]
    pub(crate) fn add(&self, input: Value, target: Value, attribute: Attribute) {
        self.ok(json!({"type": "AddMaster", "master": master(input, target, attribute)}));
    }

    #[track_caller]
    fn remove(&self, input: Value, target: Value, attribute: Attribute) {
        self.ok(json!({"type": "RemoveMaster", "master": master(input, target, attribute)}));
    }

    #[track_caller]
    pub(crate) fn level(&self, control: &str, level: f32) {
        self.ok(json!({"type": "SetControlLevel", "control": control, "level": level}));
    }

    pub(crate) fn channel(&self, id: FixtureId, attribute: Attribute) -> FlowChannel {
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
    pub(crate) fn assert_out(&self, id: FixtureId, attribute: Attribute, percent: f32, what: &str) {
        let actual = self.out(id, attribute);
        let expected = Percent(percent).to_dmx();
        assert!(
            actual.abs_diff(expected) <= 1,
            "{what}: {actual}, expected {expected}"
        );
    }

    /// Waits until the engine publishes a state that fulfils `check`.
    #[track_caller]
    pub(crate) fn published(&self, what: &str, check: impl Fn(&State) -> bool) -> Arc<State> {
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
    pub(crate) fn inputs(&self, id: FixtureId, attribute: Attribute) -> Vec<Value> {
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
    pub(crate) fn front_dim_at_half(&self) {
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
fn a_connected_master_at_half_dims_all_eight_pars_after_the_mix() {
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

// @req US-885, US-894, FR-1585, FR-1597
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
        .map(|m| m["kind"].clone())
        .collect();
    assert_eq!(kinds, ["Input", "Input", "GrandMaster"]);
    desk.ok(json!({"type": "SetMute", "target": {"kind": "Fixture", "id": ids[0]}, "on": true}));
    let muted: Vec<Value> = serde_json::to_value(desk.channel(ids[0], INTENSITY).masters)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["kind"].clone())
        .collect();
    assert_eq!(muted, ["Muted", "Input", "Input", "GrandMaster"]);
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
pub(crate) fn with_beat() -> (Desk, Vec<FixtureId>) {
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

// @req US-895, FR-1591, FR-1602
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
        columns: None,
        rows: None,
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
fn removing_a_connected_master_ends_it_for_the_group_and_leaves_other_links() {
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
fn a_connected_master_follows_the_fixtures_that_join_and_leave() {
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

// @req US-895, FR-056, FR-1603
#[test]
fn deleting_a_group_names_the_controls_and_effects_that_are_its_masters() {
    let (desk, ids) = with_beat();
    // Connected in another order than the controls have on the page.
    desk.add(effect_output("Beat"), front(), INTENSITY);
    desk.add(control("All stage"), front(), INTENSITY);
    desk.add(control("Front dim"), front(), INTENSITY);
    desk.add(control("Front dim"), front(), RED);

    let refused = desk.send(json!({"type": "DeleteGroup", "name": "Front PARs",
        "confirmed": false}));

    let error = refused.expect_err("deleting the target of a master needs a confirmation");
    assert!(
        error.contains("is used by Front dim, All stage, Beat;"),
        "each user once, controls before effects: {error}"
    );

    desk.ok(json!({"type": "DeleteGroup", "name": "Front PARs", "confirmed": true}));

    desk.assert_masters(&[]);
    let state = desk.published("group deleted", |s| {
        s.groups.iter().all(|g| g.name != "Front PARs")
    });
    let controls: Vec<_> = state.layouts[0].pages[0]
        .controls
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(controls, ["Front dim", "All stage", "Back dim"]);
    desk.assert_out(ids[0], INTENSITY, 80.0, "no master left");
}

// @req US-895, FR-056, FR-1603
#[test]
fn masters_of_fixtures_and_of_other_groups_do_not_use_a_group() {
    let (desk, ids) = desk();
    desk.add(control("Front dim"), only(ids[0]), INTENSITY);
    desk.add(
        control("All stage"),
        json!({"type": "Group", "group": "Back"}),
        INTENSITY,
    );
    // A group fader as input is neither a control nor an animation.
    desk.add(group_fader("Back", "Intensity"), front(), INTENSITY);

    desk.ok(json!({"type": "DeleteGroup", "name": "Front PARs", "confirmed": false}));
}

// @req US-895, FR-056, FR-1603
#[test]
fn a_user_of_a_group_by_a_row_or_target_and_a_master_is_named_once() {
    let (desk, _) = with_beat();
    let back = json!({"type": "Group", "group": "Back"});
    desk.add(control("Back dim"), back.clone(), RED);
    desk.add(effect_output("Beat"), back, RED);

    let refused = desk.send(json!({"type": "DeleteGroup", "name": "Back",
        "confirmed": false}));

    let error = refused.expect_err("deleting a group in use needs a confirmation");
    assert!(error.contains("is used by Back dim, Beat;"), "{error}");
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

// @req FR-1586, FR-1597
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
            .any(|s| s.channel.as_deref() == Some("Red"))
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

// Changes of the show while masters are connected.

/// Where PAR 1 has its intensity in universe 1.
pub(crate) const PAR_1: u16 = 1;

fn row(target: Link, drive: RowDrive) -> LinkRow {
    LinkRow {
        target,
        drive,
        send: 100.0,
    }
}

fn group_link(name: &str) -> Link {
    Link::Group { name: name.into() }
}

fn fader(name: &str, x: u8) -> Control {
    Control::new(name, ControlKind::Fader, x, 1, 1, 3)
}

/// A layout "Desk" with the pages "P1", "P2" and so on.
fn paged(pages: Vec<Vec<Control>>) -> Layout {
    let mut paged = layout(Vec::new());
    paged.pages = pages
        .into_iter()
        .enumerate()
        .map(|(i, controls)| Page {
            columns: None,
            rows: None,
            name: format!("P{}", i + 1),
            controls,
            left_out: Vec::new(),
        })
        .collect();
    paged
}

/// Adds a par in a group of its own of the same name.
fn single_group(engine: &mut Engine, name: &str, address: u16) {
    let par = fixture_type("Par", &[INTENSITY, RED]);
    let id = engine
        .add_fixture(name, &par, "Standard", 1, address)
        .unwrap();
    engine.save_group(name, &[id]).unwrap();
}

impl Desk {
    pub(crate) fn now(&self) -> Arc<State> {
        self.handle.state().borrow().clone()
    }

    #[track_caller]
    fn wait_for_state(&self, ready: impl Fn(&State) -> bool) -> Arc<State> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let state = self.now();
            if ready(&state) {
                return state;
            }
            assert!(Instant::now() < deadline, "published state did not update");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The value of a DMX address of universe 1 in the published output.
    fn frame(&self, address: u16) -> u8 {
        let state = self.now();
        let universe = state
            .universes
            .iter()
            .find(|u| u.universe == 1)
            .expect("universe 1");
        universe.values[usize::from(address) - 1]
    }

    /// The published output frame, not the flow report.
    #[track_caller]
    pub(crate) fn assert_frame(&self, address: u16, expected: u8, what: &str) {
        // A report is answered after the commands before it.
        self.channel(FixtureId(1), INTENSITY);
        std::thread::sleep(Duration::from_millis(100));
        let deadline = Instant::now() + Duration::from_secs(1);
        while self.frame(address).abs_diff(expected) > 1 {
            assert!(
                Instant::now() < deadline,
                "{what}: the output frame has {} at {address}, expected {expected}",
                self.frame(address)
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn shown_level(&self, control: &str) -> Option<f32> {
        self.channel(FixtureId(1), INTENSITY);
        std::thread::sleep(Duration::from_millis(100));
        self.now()
            .control_levels
            .iter()
            .find(|l| l.control == control)
            .map(|l| l.level)
    }

    fn layout_now(&self) -> Layout {
        self.channel(FixtureId(1), INTENSITY);
        std::thread::sleep(Duration::from_millis(100));
        self.now().layouts[0].clone()
    }

    #[track_caller]
    fn set_layout(&self, layout: Layout) {
        self.ok(json!({"type": "SetLayout", "layout": layout}));
    }

    #[track_caller]
    fn group_level(&self, group: &str, channel: &str, level: f32) {
        self.ok(json!({"type": "SetGroupChannelByHand", "group": group,
            "channel": channel, "level": level}));
    }
}

// @req US-895, FR-1603
#[test]
fn deleting_a_group_keeps_the_output_running_while_another_group_fader_is_a_master() {
    let (mut engine, _) = rig();
    single_group(&mut engine, "Third", 201);
    let desk = start(engine);
    desk.group_level("Back", "Intensity", 100.0);
    desk.group_level("Third", "Red", 25.0);
    desk.add(group_fader("Third", "Red"), front(), INTENSITY);
    desk.assert_frame(PAR_1, 51, "80 % at 25 %");

    desk.ok(json!({"type": "DeleteGroup", "name": "Back", "confirmed": true}));
    std::thread::sleep(Duration::from_millis(100));

    desk.group_level("Third", "Red", 50.0);
    desk.assert_masters(&[master(group_fader("Third", "Red"), front(), INTENSITY)]);
    desk.assert_frame(PAR_1, 102, "80 % at 50 %");
}

// @req US-895, FR-1603
#[test]
fn deleting_a_group_does_not_let_a_master_read_another_group_fader() {
    let (mut engine, _) = rig();
    single_group(&mut engine, "Third", 201);
    single_group(&mut engine, "Fourth", 211);
    let desk = start(engine);
    desk.group_level("Back", "Intensity", 100.0);
    desk.group_level("Third", "Red", 25.0);
    desk.group_level("Fourth", "Red", 100.0);
    desk.add(group_fader("Third", "Red"), front(), INTENSITY);
    desk.assert_frame(PAR_1, 51, "80 % at 25 %");

    desk.ok(json!({"type": "DeleteGroup", "name": "Back", "confirmed": true}));

    desk.assert_frame(PAR_1, 51, "still the fader of Third");
}

/// The desk with these pages, "Front dim" on them.
fn paged_desk(pages: Vec<Vec<Control>>) -> Desk {
    let (mut engine, _) = rig();
    engine.set_layout(paged(pages)).unwrap();
    start(engine)
}

// @req US-895, FR-1603
#[test]
fn deleting_a_page_removes_its_masters_and_gives_nothing_to_the_next_one() {
    let desk = paged_desk(vec![vec![fader("Front dim", 1)], vec![fader("Haze", 1)]]);
    desk.level("Haze", 90.0);
    desk.front_dim_at_half();
    let mut changed = desk.layout_now();
    changed.pages.remove(0);

    desk.set_layout(changed);

    assert_eq!(desk.shown_level("Haze"), Some(90.0), "the level of Haze");
    desk.assert_masters(&[]);
    desk.assert_frame(PAR_1, 204, "no master left");
}

// @req US-895, FR-1603
#[test]
fn swapping_two_pages_keeps_every_level_without_masters() {
    let desk = paged_desk(vec![vec![fader("Front dim", 1)], vec![fader("Haze", 1)]]);
    desk.level("Front dim", 50.0);
    desk.level("Haze", 90.0);
    let mut changed = desk.layout_now();
    changed.pages.swap(0, 1);

    desk.set_layout(changed);

    assert_eq!(desk.shown_level("Haze"), Some(90.0), "Haze");
    assert_eq!(desk.shown_level("Front dim"), Some(50.0), "Front dim");
}

/// Inserts a page with the fader "Front dim 2" between "Front dim" and "Haze".
fn insert_between(desk: &Desk) {
    let mut changed = desk.layout_now();
    let mut page = changed.pages[0].clone();
    page.name = "Between".into();
    page.controls = vec![fader("Front dim 2", 1)];
    changed.pages.insert(1, page);
    desk.set_layout(changed);
}

// @req US-895, FR-1603
#[test]
fn inserting_a_page_keeps_the_levels_without_masters() {
    let desk = paged_desk(vec![vec![fader("Front dim", 1)], vec![fader("Haze", 1)]]);
    desk.level("Haze", 90.0);

    insert_between(&desk);

    assert_eq!(desk.shown_level("Haze"), Some(90.0), "Haze");
    assert_eq!(desk.shown_level("Front dim 2"), None, "the new fader");
}

// @req US-895, FR-1603
#[test]
fn inserting_a_page_keeps_the_master_of_the_fader_after_it() {
    let desk = paged_desk(vec![vec![fader("Front dim", 1)], vec![fader("Haze", 1)]]);
    desk.level("Haze", 90.0);
    desk.add(control("Haze"), front(), INTENSITY);

    insert_between(&desk);

    desk.assert_masters(&[master(control("Haze"), front(), INTENSITY)]);
    assert_eq!(desk.shown_level("Haze"), Some(90.0), "Haze");
    desk.assert_frame(PAR_1, 184, "80 % at 90 %");
}

// @req US-895, FR-1603
#[test]
fn renaming_one_of_two_controls_of_a_name_leaves_the_other_its_level_and_master() {
    let desk = paged_desk(vec![vec![fader("Dimmer", 1)], vec![fader("Dimmer", 1)]]);
    desk.level("Dimmer", 50.0);
    desk.add(control("Dimmer"), front(), INTENSITY);
    let mut changed = desk.layout_now();
    changed.pages[1].controls[0].name = "Other".into();

    desk.set_layout(changed);

    desk.assert_masters(&[master(control("Dimmer"), front(), INTENSITY)]);
    assert_eq!(desk.shown_level("Dimmer"), Some(50.0), "Dimmer");
    assert_eq!(desk.shown_level("Other"), None, "Other");
    desk.assert_frame(PAR_1, 102, "80 % at 50 %");
}

// @req US-895, FR-1603
#[test]
fn renaming_a_control_to_a_name_of_another_page_leaves_that_level_and_master() {
    let desk = paged_desk(vec![vec![fader("Haze", 1)], vec![fader("Dimmer", 1)]]);
    desk.level("Haze", 20.0);
    desk.level("Dimmer", 80.0);
    desk.add(control("Dimmer"), front(), INTENSITY);
    let mut changed = desk.layout_now();
    changed.pages[0].controls[0].name = "Dimmer".into();

    desk.set_layout(changed);

    assert_eq!(desk.shown_level("Dimmer"), Some(80.0), "Dimmer");
    desk.assert_frame(PAR_1, 163, "80 % at 80 %");
}

/// Puts `new` in the place of the master "Front dim" at 50 % in the list of
/// controls: nothing of it may pass to the new control.
#[track_caller]
fn assert_replacement_inherits_nothing(new: Control) {
    let desk = paged_desk(vec![vec![fader("Front dim", 1)]]);
    desk.front_dim_at_half();
    let name = new.name.clone();
    let mut changed = desk.layout_now();
    changed.pages[0].controls[0] = new;

    desk.set_layout(changed);

    desk.assert_masters(&[]);
    assert_eq!(desk.shown_level(&name), None, "the new control");
    desk.assert_frame(PAR_1, 204, "no master left");
}

// @req US-895, FR-1603
#[test]
fn a_control_of_another_kind_in_the_place_of_a_master_inherits_nothing() {
    assert_replacement_inherits_nothing(Control::new("Spin", ControlKind::Knob, 1, 1, 1, 3));
}

// @req US-895, FR-1603
#[test]
fn a_fader_elsewhere_instead_of_a_master_inherits_nothing() {
    assert_replacement_inherits_nothing(fader("Haze", 5));
}

// @req US-895, FR-1603, FR-1596
#[test]
fn a_renamed_control_keeps_its_level_and_master() {
    let desk = paged_desk(vec![vec![fader("Front dim", 1)], vec![fader("Haze", 1)]]);
    desk.level("Haze", 90.0);
    desk.front_dim_at_half();
    desk.assert_frame(PAR_1, 102, "before renaming a master without a live send");
    let mut changed = desk.layout_now();
    changed.pages[0].controls[0].name = "Dimmer".into();

    desk.set_layout(changed);

    desk.assert_masters(&[master(control("Dimmer"), front(), INTENSITY)]);
    assert_eq!(desk.shown_level("Dimmer"), Some(50.0), "Dimmer");
    assert_eq!(desk.shown_level("Haze"), Some(90.0), "Haze");
    desk.assert_frame(PAR_1, 102, "80 % at 50 %");
}

/// Renames the master in its existing layout position, as a device does.
#[track_caller]
fn rename_front_dim(desk: &Desk) {
    let mut changed = desk.layout_now();
    changed.pages[0].controls[0].name = "Dimmer".into();
    desk.set_layout(changed);
    desk.assert_masters(&[master(control("Dimmer"), only(FixtureId(1)), INTENSITY)]);
    assert_eq!(desk.shown_level("Dimmer"), Some(90.0));
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_keeps_its_fixture_selection_send() {
    let (desk, ids) = pair_desk();
    desk.level("Front dim", 90.0);
    desk.ok(json!({"type": "Set", "fixtures": [ids[0], ids[1]],
        "attribute": INTENSITY, "level": 90.0, "source": "Front dim"}));
    desk.assert_frame(PAR_1, 230, "selection before rename");
    desk.assert_frame(PAR_1 + 2, 230, "other selection fixture before rename");

    rename_front_dim(&desk);

    desk.assert_frame(PAR_1, 230, "selection after rename");
    desk.assert_frame(PAR_1 + 2, 230, "other selection fixture after rename");
    desk.level("Dimmer", 85.0);
    desk.ok(json!({"type": "Set", "fixtures": [ids[0], ids[1]],
        "attribute": INTENSITY, "level": 85.0, "source": "Dimmer"}));
    desk.assert_frame(PAR_1, Percent(85.0).to_dmx(), "only renamed selection send");
    desk.assert_frame(PAR_1 + 2, Percent(85.0).to_dmx(), "other selection fixture");
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_keeps_its_group_channel_send() {
    let (desk, _) = pair_desk();
    desk.level("Front dim", 90.0);
    desk.ok(
        json!({"type": "SetGroup", "group": "Pair", "attribute": INTENSITY,
        "level": 90.0, "source": "Front dim"}),
    );
    desk.assert_frame(PAR_1, 230, "group send before rename");
    desk.assert_frame(PAR_1 + 2, 230, "other group fixture before rename");

    rename_front_dim(&desk);

    desk.assert_frame(PAR_1, 230, "group send after rename");
    desk.assert_frame(PAR_1 + 2, 230, "other group fixture after rename");
    desk.level("Dimmer", 85.0);
    desk.ok(
        json!({"type": "SetGroup", "group": "Pair", "attribute": INTENSITY,
        "level": 85.0, "source": "Dimmer"}),
    );
    desk.assert_frame(PAR_1, Percent(85.0).to_dmx(), "only renamed group send");
    desk.assert_frame(PAR_1 + 2, Percent(85.0).to_dmx(), "other group fixture");
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_keeps_its_raw_channel_send() {
    let (desk, _) = pair_desk();
    desk.level("Front dim", 90.0);
    for channel in [PAR_1, PAR_1 + 2] {
        desk.ok(
            json!({"type": "SetChannel", "universe": 1, "channel": channel,
            "value": Percent(90.0).to_dmx(), "source": "Front dim"}),
        );
        desk.assert_frame(channel, Percent(90.0).to_dmx(), "raw send before rename");
    }

    rename_front_dim(&desk);

    for channel in [PAR_1, PAR_1 + 2] {
        desk.assert_frame(channel, Percent(90.0).to_dmx(), "raw send after rename");
    }
    desk.level("Dimmer", 85.0);
    for channel in [PAR_1, PAR_1 + 2] {
        desk.ok(
            json!({"type": "SetChannel", "universe": 1, "channel": channel,
            "value": Percent(85.0).to_dmx(), "source": "Dimmer"}),
        );
        desk.assert_frame(channel, Percent(85.0).to_dmx(), "only renamed raw send");
    }
}

/// A rename with a row change has the same output as two successive layouts.
#[track_caller]
fn rename_and_move_row(
    setup: impl Fn() -> Engine,
    old: LinkRow,
    new: LinkRow,
    addresses: [u16; 2],
    level: f32,
    after: [u8; 2],
    at_zero: [u8; 2],
) {
    let [old_address, new_address] = addresses;
    let make_desk = || {
        let mut engine = setup();
        let mut front_dim = fader("Front dim", 1);
        front_dim.rows = vec![old.clone()];
        engine.set_layout(layout(vec![front_dim])).unwrap();
        let desk = start(engine);
        desk.add(control("Front dim"), only(FixtureId(1)), INTENSITY);
        desk.level("Front dim", level);
        desk.assert_frame(
            old_address,
            Percent(level).to_dmx(),
            "old channel before move",
        );
        desk.assert_frame(new_address, 204, "new channel before move");
        desk
    };
    let together = make_desk();
    let separate = make_desk();

    let mut changed = together.layout_now();
    changed.pages[0].controls[0].name = "Dimmer".into();
    changed.pages[0].controls[0].rows = vec![new.clone()];
    together.set_layout(changed);

    let mut renamed = separate.layout_now();
    renamed.pages[0].controls[0].name = "Dimmer".into();
    separate.set_layout(renamed);
    let mut moved = separate.layout_now();
    moved.pages[0].controls[0].rows = vec![new];
    separate.set_layout(moved);

    for (address, expected) in addresses.into_iter().zip(after) {
        separate.assert_frame(address, expected, "two layouts after move");
        together.assert_frame(address, expected, "one layout after move");
        assert_eq!(together.frame(address), separate.frame(address));
    }

    together.level("Dimmer", 0.0);
    separate.level("Dimmer", 0.0);
    for (address, expected) in addresses.into_iter().zip(at_zero) {
        separate.assert_frame(address, expected, "two layouts at zero");
        together.assert_frame(address, expected, "one layout at zero");
        assert_eq!(together.frame(address), separate.frame(address));
    }
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_and_moving_a_fixture_row_releases_the_old_fixture() {
    let (_, ids) = rig();
    let fixture = |id| {
        row(
            Link::Fixture { fixture: id },
            RowDrive::Attribute {
                attribute: INTENSITY,
            },
        )
    };
    rename_and_move_row(
        || rig().0,
        fixture(ids[1]),
        fixture(ids[2]),
        [PAR_1 + 2, PAR_1 + 4],
        100.0,
        [204, 255],
        [204, 204],
    );
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_and_moving_a_group_row_releases_the_old_group() {
    let group = |name| {
        row(
            group_link(name),
            RowDrive::Attribute {
                attribute: INTENSITY,
            },
        )
    };
    // The existing one-fixture groups have distinct destinations.
    rename_and_move_row(
        || {
            let (mut engine, ids) = rig();
            engine.save_group("Second", &ids[1..2]).unwrap();
            engine.save_group("Third", &ids[2..3]).unwrap();
            engine
        },
        group("Second"),
        group("Third"),
        [PAR_1 + 2, PAR_1 + 4],
        100.0,
        [204, 255],
        [204, 204],
    );
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_and_moving_a_raw_channel_row_matches_two_layouts() {
    let channel = |channel| {
        row(
            Link::Channel {
                universe: 1,
                channel,
            },
            RowDrive::ChannelValue,
        )
    };
    // The raw row writes the shared channel value, not the fader position
    // when rows change. Ninety percent differs from the scene's 80% look.
    rename_and_move_row(
        || rig().0,
        channel(PAR_1 + 2),
        channel(PAR_1 + 4),
        [PAR_1 + 2, PAR_1 + 4],
        90.0,
        [230, 204],
        [230, 204],
    );
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_keeps_an_effect_input_row() {
    let (mut engine, ids) = rig();
    effect_with_level_input(&mut engine);
    let mut front_dim = fader("Front dim", 1);
    front_dim.rows = vec![row(
        Link::Effect {
            name: "Beat".into(),
        },
        RowDrive::Input {
            name: "Level".into(),
        },
    )];
    engine.set_layout(layout(vec![front_dim])).unwrap();
    let desk = start(engine);
    desk.add(control("Front dim"), only(ids[0]), INTENSITY);
    let mut changed = desk.layout_now();
    changed.pages[0].controls[0].name = "Dimmer".into();
    desk.set_layout(changed);
    let state = desk.wait_for_state(|state| {
        state.effects.instances[0].inputs.get("Level")
            == Some(&EffectConnection::Control {
                control: "Dimmer".into(),
            })
    });
    assert_eq!(
        state.effects.instances[0].inputs.get("Level"),
        Some(&EffectConnection::Control {
            control: "Dimmer".into()
        })
    );
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_and_removing_an_effect_input_row_unfeeds_it() {
    let (mut engine, ids) = rig();
    effect_with_level_input(&mut engine);
    let mut front_dim = fader("Front dim", 1);
    front_dim.rows = vec![row(
        Link::Effect {
            name: "Beat".into(),
        },
        RowDrive::Input {
            name: "Level".into(),
        },
    )];
    engine.set_layout(layout(vec![front_dim])).unwrap();
    let desk = start(engine);
    desk.add(control("Front dim"), only(ids[0]), INTENSITY);
    let mut changed = desk.layout_now();
    changed.pages[0].controls[0].name = "Dimmer".into();
    changed.pages[0].controls[0].rows.clear();
    desk.set_layout(changed);
    let state = desk.wait_for_state(|state| {
        !matches!(
            state.effects.instances[0].inputs.get("Level"),
            Some(EffectConnection::Control { .. })
        )
    });
    assert!(!matches!(
        state.effects.instances[0].inputs.get("Level"),
        Some(EffectConnection::Control { .. })
    ));
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_keeps_its_top_row_above_scenes() {
    let (desk, ids) = pair_desk();
    desk.ok(json!({"type": "Set", "fixtures": [ids[0], ids[1]],
        "attribute": INTENSITY, "level": 30.0, "source": "Front dim"}));
    for id in &ids[..2] {
        desk.ok(json!({"type": "SetChannelRule", "fixture": id,
            "attribute": INTENSITY, "rule": "Top"}));
        desk.ok(json!({"type": "MoveSource", "fixture": id,
            "attribute": INTENSITY,
            "source": {"kind": "Control", "name": "Front dim"},
            "before": {"kind": "Scenes"}}));
    }
    desk.assert_frame(PAR_1, 77, "top control before rename");
    let mut changed = desk.layout_now();
    changed.pages[0].controls[0].name = "Dimmer".into();
    desk.set_layout(changed);
    desk.assert_frame(PAR_1, 77, "top control after rename");
    desk.assert_frame(PAR_1 + 2, 77, "other top control after rename");
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_replaces_an_existing_group_send_of_the_new_name() {
    let (desk, _) = pair_desk();
    desk.ok(
        json!({"type": "SetGroup", "group": "Pair", "attribute": INTENSITY,
        "level": 100.0, "source": "Dimmer"}),
    );
    desk.level("Front dim", 90.0);
    desk.ok(
        json!({"type": "SetGroup", "group": "Pair", "attribute": INTENSITY,
        "level": 90.0, "source": "Front dim"}),
    );
    let mut changed = desk.layout_now();
    changed.pages[0].controls[0].name = "Dimmer".into();
    desk.set_layout(changed);
    desk.ok(
        json!({"type": "SetGroup", "group": "Pair", "attribute": INTENSITY,
        "level": 85.0, "source": "Dimmer"}),
    );
    desk.assert_frame(PAR_1, 217, "one updated group send");
}

// @req US-895, FR-1603, FR-1596
#[test]
fn renaming_a_master_without_changing_its_row_keeps_the_output() {
    let (mut engine, ids) = rig();
    let mut front_dim = fader("Front dim", 1);
    front_dim.rows = vec![row(
        Link::Fixture { fixture: ids[1] },
        RowDrive::Attribute {
            attribute: INTENSITY,
        },
    )];
    engine.set_layout(layout(vec![front_dim])).unwrap();
    let desk = start(engine);
    desk.add(control("Front dim"), only(ids[0]), INTENSITY);
    desk.level("Front dim", 100.0);
    desk.assert_frame(PAR_1 + 2, 255, "row before rename");
    let mut changed = desk.layout_now();
    changed.pages[0].controls[0].name = "Dimmer".into();
    desk.set_layout(changed);
    desk.assert_frame(PAR_1 + 2, 255, "same row after rename");
}

fn effect_with_level_input(engine: &mut Engine) {
    engine
        .set_effect_definition(definition(
            "Input",
            vec![input("Level", LaneType::Dmx8, 10.0)],
            vec![read(
                step(1, StepKind::Math, &[("operation", 0.0)], &[add("Out")]),
                "a",
                "Level",
            )],
            &["Out"],
        ))
        .unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Beat".into(),
            definition: "Input".into(),
            ..EffectInstance::default()
        })
        .unwrap();
}

/// `message` would make a master a source of its own channel: it is refused,
/// and layouts, instances, masters and output stay the same.
#[track_caller]
fn assert_conflict_refused(desk: &Desk, message: Value) {
    let layouts = vec![desk.layout_now()];
    let instances = desk.now().effects.instances.clone();
    let masters = masters_of(&desk.now());
    let red = desk.frame(PAR_1 + 1);
    let intensity = desk.frame(PAR_1);

    let text = message.to_string();
    match desk.send(message) {
        Ok(()) => panic!("accepted: {text}"),
        Err(reason) => assert!(!reason.is_empty()),
    }

    assert_eq!(vec![desk.layout_now()], layouts);
    assert_eq!(desk.now().effects.instances, instances);
    assert_eq!(masters_of(&desk.now()), masters);
    desk.assert_frame(PAR_1, intensity, "unchanged intensity");
    desk.assert_frame(PAR_1 + 1, red, "unchanged red");
}

// @req US-894, FR-1596
#[test]
fn adding_a_row_that_makes_a_master_a_source_is_refused() {
    let (desk, _) = desk();
    desk.front_dim_at_half();

    assert_conflict_refused(
        &desk,
        json!({"type": "AddRow", "layout": "Desk", "control": "Front dim",
            "target": group_link("Front PARs")}),
    );
}

// @req US-894, FR-1596
#[test]
fn changing_a_row_so_that_a_master_becomes_a_source_is_refused() {
    let (desk, _) = desk();
    desk.level("Back dim", 50.0);
    desk.add(control("Back dim"), front(), INTENSITY);

    assert_conflict_refused(
        &desk,
        json!({"type": "SetRow", "layout": "Desk", "control": "Back dim",
            "index": 0, "row": intensity_row("Front PARs")}),
    );
}

// @req US-894, FR-1596
#[test]
fn duplicating_a_row_so_that_a_master_becomes_a_source_is_refused() {
    let (mut engine, _) = rig();
    let mut front_dim = fader("Front dim", 1);
    front_dim.rows = vec![row(
        group_link("Front PARs"),
        RowDrive::Attribute { attribute: RED },
    )];
    engine.set_layout(layout(vec![front_dim])).unwrap();
    let desk = start(engine);
    desk.add(control("Front dim"), front(), INTENSITY);

    assert_conflict_refused(
        &desk,
        json!({"type": "DuplicateRow", "layout": "Desk", "control": "Front dim",
            "index": 0}),
    );
}

// @req US-894, FR-1596
#[test]
fn an_effect_target_that_makes_a_master_a_source_is_refused() {
    let (desk, ids) = with_beat();
    desk.ok(json!({"type": "StartEffect", "name": "Beat"}));
    desk.add(effect_output("Beat"), front(), INTENSITY);
    desk.assert_out(ids[0], INTENSITY, 56.0, "80 % at 70 %");

    assert_conflict_refused(
        &desk,
        json!({"type": "SetEffectTarget", "name": "Beat",
            "target": effect_group("Front PARs"), "on": true}),
    );
}

// @req US-894, FR-1596
#[test]
fn effect_channels_that_make_a_master_a_source_are_refused() {
    let (mut engine, _) = rig();
    engine.set_effect_definition(steady("Flat", 178.5)).unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Beat".into(),
            definition: "Flat".into(),
            targets: vec![effect_group("Front PARs")],
            channels: drives(&[("Level", RED)]),
            ..EffectInstance::default()
        })
        .unwrap();
    engine.start_effect("Beat", Instant::now()).unwrap();
    let desk = start(engine);
    desk.add(effect_output("Beat"), front(), INTENSITY);

    assert_conflict_refused(
        &desk,
        json!({"type": "SetEffectChannels", "name": "Beat", "output": "Level",
            "target": null,
            "channels": [attribute(INTENSITY)]}),
    );
}

// @req US-894, FR-1596
#[test]
fn renaming_a_master_and_linking_it_to_its_target_in_one_layout_is_refused() {
    let (desk, _) = desk();
    desk.front_dim_at_half();
    let mut changed = desk.layout_now();
    changed.pages[0].controls[0].name = "Dimmer".into();
    changed.pages[0].controls[0].rows = vec![intensity_row("Front PARs")];

    assert_conflict_refused(&desk, json!({"type": "SetLayout", "layout": changed}));
}

// The output frame has the position a master fader shows, also when a fader
// that was never moved gets another one.

impl Desk {
    /// The value of the one master of PAR 1 as Signal flow shows it.
    #[track_caller]
    fn assert_shown(&self, percent: f64) {
        let rows = self.inputs(FixtureId(1), INTENSITY);
        let shown = rows[0]["percent"].as_f64().unwrap();
        assert!(
            (shown - percent).abs() < 0.5,
            "the report shows {shown}, expected {percent}"
        );
    }
}

/// "Back dim", never moved, masters the pars while it shows `shown` %.
#[track_caller]
fn back_dim_as_master(engine: Engine, shown: f32) -> Desk {
    let par = FixtureId(1);
    let desk = start(engine);
    desk.add(control("Back dim"), front(), INTENSITY);
    desk.assert_out(par, INTENSITY, 0.8 * shown, "before, report");
    desk.assert_frame(PAR_1, Percent(0.8 * shown).to_dmx(), "before");
    desk
}

// @req US-895, FR-1602
#[test]
fn the_frame_follows_a_never_moved_master_when_its_value_is_set() {
    let (engine, ids) = rig();
    let desk = back_dim_as_master(engine, 0.0);

    desk.ok(json!({"type": "Set", "fixtures": [ids[8]],
        "attribute": INTENSITY, "level": 60.0}));

    desk.assert_shown(60.0);
    desk.assert_frame(PAR_1, 122, "80 % at 60 %");
}

/// The rig with a scene "Back look" of the wash at 60 %; the wash is at 0 %.
fn rig_with_back_look() -> (Engine, Vec<FixtureId>) {
    let (mut engine, ids) = rig();
    engine.set(&ids[8..], INTENSITY, Percent(60.0));
    engine
        .save_scene("Back look", &ids[8..], Duration::ZERO)
        .unwrap();
    engine.set(&ids[8..], INTENSITY, Percent(0.0));
    (engine, ids)
}

// @req US-895, FR-1602
#[test]
fn the_frame_follows_a_never_moved_master_when_a_scene_changes_its_value() {
    let (engine, _) = rig_with_back_look();
    let desk = back_dim_as_master(engine, 0.0);

    desk.ok(json!({"type": "RecallScene", "name": "Back look"}));

    desk.assert_shown(60.0);
    desk.assert_frame(PAR_1, 122, "80 % at 60 %");
}

// @req US-895, FR-1602
#[test]
fn the_frame_follows_a_never_moved_master_when_a_recall_ends_a_value_set_by_hand() {
    let (mut engine, ids) = rig_with_back_look();
    engine.set_by_hand(&ids[8..], INTENSITY, Percent(30.0));
    let desk = back_dim_as_master(engine, 30.0);

    desk.ok(json!({"type": "RecallScene", "name": "Back look"}));

    desk.assert_shown(60.0);
    desk.assert_frame(PAR_1, 122, "80 % at 60 %");
}

// @req US-895, FR-1602
#[test]
fn the_frame_follows_a_master_fader_that_an_effect_rate_moves() {
    let (desk, _) = with_beat();
    let mut changed = desk.layout_now();
    let mut size = fader("Size", 4);
    size.rows = vec![row(
        Link::Effect {
            name: "Beat".into(),
        },
        RowDrive::Size,
    )];
    changed.pages[0].controls.push(size);
    desk.set_layout(changed);
    desk.add(control("Size"), front(), INTENSITY);
    desk.assert_frame(PAR_1, 204, "the fader shows full size");

    desk.ok(json!({"type": "SetEffectRate", "name": "Beat", "rate": "Size", "level": 50.0}));

    desk.assert_shown(50.0);
    desk.assert_frame(PAR_1, 102, "80 % at 50 %");
}

// @req US-895, FR-1602
#[test]
fn the_frame_follows_a_never_moved_master_when_a_shared_channel_value_changes() {
    let (mut engine, _) = rig();
    let shared = |name: &str, x: u8| {
        let mut control = fader(name, x);
        control.rows = vec![row(
            Link::Channel {
                universe: 1,
                channel: 300,
            },
            RowDrive::ChannelValue,
        )];
        control
    };
    engine
        .set_layout(layout(vec![shared("Haze A", 1), shared("Haze B", 2)]))
        .unwrap();
    let desk = start(engine);
    desk.add(control("Haze B"), front(), INTENSITY);
    desk.assert_frame(PAR_1, 0, "no value yet");

    desk.level("Haze A", 50.0);

    desk.assert_shown(50.0);
    desk.assert_frame(PAR_1, 102, "80 % at 50 %");
}

/// An instance "Name" of a steady value `level` (DMX) without any target.
fn untargeted(engine: &mut Engine, name: &str, level: f32) {
    let definition = format!("Flat {name}");
    engine
        .set_effect_definition(steady(&definition, level))
        .unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: name.into(),
            definition,
            ..EffectInstance::default()
        })
        .unwrap();
}

// @req US-895, FR-1602
#[test]
fn a_running_effect_without_targets_has_a_value_as_a_master() {
    let (mut engine, ids) = rig();
    untargeted(&mut engine, "Beat", 178.5);
    let desk = start(engine);
    desk.add(effect_output("Beat"), front(), INTENSITY);
    desk.assert_frame(PAR_1, 204, "not running");

    desk.ok(json!({"type": "StartEffect", "name": "Beat"}));

    desk.assert_out(ids[0], INTENSITY, 56.0, "80 % at 70 %");
    desk.assert_frame(PAR_1, 143, "80 % at 70 %");
    let rows = desk.inputs(ids[0], INTENSITY);
    assert!(rows[0]["off"].is_null(), "{rows:?}");
    assert!(
        (rows[0]["percent"].as_f64().unwrap() - 70.0).abs() < 0.5,
        "{rows:?}"
    );
}

// @req US-895, FR-1597, FR-1603
#[test]
fn two_effects_are_masters_and_removing_one_leaves_the_other() {
    let (mut engine, _) = with_two_steady_effects();
    engine.start_effect("Beat", Instant::now()).unwrap();
    engine.start_effect("Pulse", Instant::now()).unwrap();
    let desk = start(engine);
    desk.add(effect_output("Beat"), front(), INTENSITY);
    desk.add(effect_output("Pulse"), front(), INTENSITY);
    desk.assert_frame(PAR_1, 71, "80 % at 70 % and 50 %");

    desk.ok(json!({"type": "RemoveEffectInstance", "name": "Beat"}));

    desk.assert_masters(&[master(effect_output("Pulse"), front(), INTENSITY)]);
    desk.assert_frame(PAR_1, 102, "80 % at 50 %");
}

/// The rig with "Beat" at 70 % and "Pulse" at 50 %, both on "Back".
fn with_two_steady_effects() -> (Engine, Vec<FixtureId>) {
    let (mut engine, ids) = rig();
    for (name, level) in [("Beat", 178.5), ("Pulse", 127.5)] {
        engine.set_effect_definition(steady(name, level)).unwrap();
        engine
            .set_effect_instance(EffectInstance {
                name: name.into(),
                definition: name.into(),
                targets: vec![effect_group("Back")],
                channels: drives(&[("Level", INTENSITY)]),
                ..EffectInstance::default()
            })
            .unwrap();
    }
    (engine, ids)
}

/// The show of `desk` as a file with `masters`, opened in a new engine.
fn reopen_with(desk: &Desk, masters: Vec<Value>) -> Desk {
    desk.layout_now();
    let file = projects::to_file(&Project::from_state("Show", &desk.now())).unwrap();
    let mut written: Value = serde_json::from_slice(&file).unwrap();
    written["masters"] = Value::Array(masters);
    let project = projects::from_file(&serde_json::to_vec(&written).unwrap()).unwrap();
    let mut engine = Engine::new();
    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();
    start(engine)
}

// @req US-894, FR-1597, FR-1603
#[test]
fn a_loaded_master_dims_the_output() {
    let (desk, _) = desk();
    let kept = master(control("Front dim"), front(), INTENSITY);
    let reopened = reopen_with(&desk, vec![kept.clone()]);
    reopened.assert_masters(&[kept]);

    reopened.level("Front dim", 50.0);
    reopened.ok(json!({"type": "SetByHand", "fixtures": [FixtureId(1)],
        "attribute": INTENSITY, "level": 80.0}));

    reopened.assert_frame(PAR_1, 102, "80 % at 50 %");
}

// @req US-894, FR-1598, FR-1603
#[test]
fn loading_keeps_only_masters_of_allowed_channels_with_existing_ends() {
    let (desk, ids) = desk();
    let wash = ids[8];
    let kept = master(control("Front dim"), front(), INTENSITY);
    let group = |name: &str| json!({"type": "Group", "group": name});

    let reopened = reopen_with(
        &desk,
        vec![
            kept.clone(),
            master(control("Front dim"), only(wash), Attribute::Pan),
            master(control("Nobody"), front(), INTENSITY),
            master(group_fader("Back", "Nothing"), front(), INTENSITY),
            master(effect_output("Nothing"), front(), INTENSITY),
            master(control("Front dim"), group("Nowhere"), INTENSITY),
            master(control("Front dim"), only(FixtureId(999)), INTENSITY),
        ],
    );
    reopened.ok(json!({"type": "SetByHand", "fixtures": [wash],
        "attribute": Attribute::Pan, "level": 80.0}));

    reopened.assert_masters(&[kept]);
    reopened.assert_frame(103, 204, "pan of the wash is not scaled");
}

// Live sends of a fader that is a master are never refused: the source counts
// and the master pauses there (FR-1596).

/// "Front dim" at 50 % is the master of PAR 1 alone; PAR 1 and PAR 2 are in
/// the group "Pair".
fn pair_desk() -> (Desk, Vec<FixtureId>) {
    let (mut engine, ids) = rig();
    engine.save_group("Pair", &ids[..2]).unwrap();
    let desk = start(engine);
    desk.level("Front dim", 50.0);
    desk.add(control("Front dim"), only(ids[0]), INTENSITY);
    desk.assert_out(ids[0], INTENSITY, 40.0, "80 % at 50 %");
    (desk, ids)
}

/// The source counts on PAR 1 and PAR 2 and the master of PAR 1 pauses.
#[track_caller]
fn assert_paused(desk: &Desk, ids: &[FixtureId]) {
    desk.assert_out(ids[0], INTENSITY, 90.0, "PAR 1 has what is sent");
    desk.assert_out(ids[1], INTENSITY, 90.0, "PAR 2 follows");
    assert!(desk.inputs(ids[0], INTENSITY).is_empty(), "master pauses");
    desk.assert_masters(&[master(control("Front dim"), only(ids[0]), INTENSITY)]);
}

// @req US-895, FR-1596
#[test]
fn a_send_to_the_selection_is_accepted_and_pauses_the_master_there() {
    let (desk, ids) = pair_desk();
    desk.level("Front dim", 90.0);

    desk.ok(json!({"type": "Set", "fixtures": [ids[0], ids[1]],
        "attribute": INTENSITY, "level": 90.0, "source": "Front dim"}));

    assert_paused(&desk, &ids);
}

// @req US-895, FR-1596
#[test]
fn a_send_to_a_group_channel_pauses_the_master_until_it_no_longer_reaches_it() {
    let (desk, ids) = pair_desk();
    desk.level("Front dim", 90.0);

    desk.ok(json!({"type": "SetGroup", "group": "Pair",
        "attribute": INTENSITY, "level": 90.0, "source": "Front dim"}));
    assert_paused(&desk, &ids);

    // PAR 1 leaves the group, so the send is released there.
    desk.ok(json!({"type": "SetGroupFixtures", "name": "Pair",
        "fixtures": [ids[1]]}));

    desk.assert_out(ids[0], INTENSITY, 72.0, "80 % at 90 %, master again");
    assert_eq!(desk.inputs(ids[0], INTENSITY).len(), 1);
    desk.assert_out(ids[1], INTENSITY, 90.0, "PAR 2 keeps the send");
}

// @req US-895, FR-1596
#[test]
fn a_raw_channel_send_pauses_the_master_until_it_is_released() {
    let (desk, ids) = pair_desk();
    desk.level("Front dim", 90.0);
    let value = Percent(90.0).to_dmx();

    for channel in [PAR_1, PAR_1 + 2] {
        desk.ok(
            json!({"type": "SetChannel", "universe": 1, "channel": channel,
            "value": value, "source": "Front dim"}),
        );
    }
    assert_paused(&desk, &ids);

    desk.ok(
        json!({"type": "ReleaseChannel", "universe": 1, "channel": PAR_1,
        "source": "Front dim"}),
    );

    desk.assert_out(ids[0], INTENSITY, 72.0, "80 % at 90 %, master again");
    assert_eq!(desk.inputs(ids[0], INTENSITY).len(), 1);
    desk.assert_out(ids[1], INTENSITY, 90.0, "PAR 2 keeps the send");
}

// The engine directly: both changes reach the next frame without a command in
// between, as two actions of one button do.
// @req US-895, FR-1596
#[test]
fn a_send_that_appears_while_another_ends_leaves_no_old_plan() {
    let (mut engine, ids) = rig();
    for (name, id) in [("Front dim", ids[0]), ("All stage", ids[1])] {
        engine.set_control_level(name, 50.0);
        engine
            .add_master(control_master(name, MasterTarget::Fixture { fixture: id }))
            .unwrap();
    }
    let outputs = |engine: &Engine| {
        let frame = engine.frame();
        let data = frame.universe(1);
        [data[usize::from(PAR_1) - 1], data[usize::from(PAR_1) + 1]]
    };
    engine
        .set_channel_from("All stage", 1, PAR_1 + 2, 230)
        .unwrap();
    assert_eq!(outputs(&engine), [102, 230]);

    engine
        .release_channel_from("All stage", 1, PAR_1 + 2)
        .unwrap();
    engine.set_channel_from("Front dim", 1, PAR_1, 230).unwrap();

    assert_eq!(outputs(&engine), [230, 102]);
}

// An effect edited to publish fewer outputs: the masters of the old lanes must
// not be read from the new ones, in a frame or a report right after the edit.
// @req US-895, FR-1602
#[test]
fn a_frame_right_after_an_effect_loses_an_output_does_not_panic() {
    let both = |name: &str, lanes: &[&str]| {
        let inputs = lanes
            .iter()
            .map(|lane| input(lane, LaneType::Dmx8, 102.0))
            .collect();
        definition(name, inputs, Vec::new(), lanes)
    };
    for targets in [Vec::new(), vec![effect_group("Back")]] {
        for kept in ["First", "Second"] {
            let (mut engine, ids) = rig();
            engine
                .set_effect_definition(both("Two", &["First", "Second"]))
                .unwrap();
            engine
                .set_effect_instance(EffectInstance {
                    name: "Beat".into(),
                    definition: "Two".into(),
                    targets: targets.clone(),
                    ..EffectInstance::default()
                })
                .unwrap();
            for output in ["First", "Second"] {
                engine
                    .add_master(Master {
                        input: MasterInput::Output {
                            instance: "Beat".into(),
                            output: output.into(),
                        },
                        target: MasterTarget::Fixture { fixture: ids[0] },
                        attribute: INTENSITY,
                    })
                    .unwrap();
            }
            let now = Instant::now();
            engine.start_effect("Beat", now).unwrap();
            engine.frame_at(now);

            engine.set_effect_definition(both("Two", &[kept])).unwrap();
            let query = FlowQuery::Fixtures {
                fixtures: vec![ids[0]],
            };
            engine.flow(&query, now);
            engine.frame_at(now);
            engine.flow(&query, now);
        }
    }
}
