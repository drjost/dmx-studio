// Releasing also ends what faders and knobs sent live to the selected fixtures
// (US-898, FR-1612).
//
// Everything goes through the client messages and the running engine, as a
// device does it. "live" of the state is read as JSON.

use crate::common::fixture_type;
use crate::masters::{Desk, INTENSITY, PAR_1, RED, desk, rig, start, with_beat};

use dmx_studio::engine::{Attribute, ChannelDetail, FixtureId, Mode, Percent, State};
use serde_json::{Value, json};

/// DMX addresses of the rig: PAR 1 has its intensity at 1 and its red at 2.
const PAR_1_RED: u16 = PAR_1 + 1;
/// The intensity of the wash, the only fixture of "Back".
const WASH: u16 = 101;
/// The coarse and the fine channel of the 16-bit fixture of `fine_desk`.
const COARSE: u16 = 201;
const FINE: u16 = 202;

/// The live send of a fader to fixtures, as a device sends it.
#[track_caller]
fn send_live(desk: &Desk, source: &str, fixtures: &[FixtureId], attribute: Attribute, level: f32) {
    desk.ok(
        json!({"type": "Set", "fixtures": fixtures, "attribute": attribute,
        "level": level, "source": source}),
    );
}

#[track_caller]
fn release(desk: &Desk, fixtures: &[FixtureId]) {
    desk.ok(json!({"type": "ReleaseByHand", "fixtures": fixtures}));
}

#[track_caller]
fn release_channel(desk: &Desk, channel: u16) {
    desk.ok(json!({"type": "ReleaseChannel", "universe": 1, "channel": channel}));
}

fn live_of(state: &State) -> Option<Value> {
    serde_json::to_value(state).unwrap().get("live").cloned()
}

/// Waits until the state lists exactly these live sends; none means that the
/// field is left out.
#[track_caller]
fn assert_live(desk: &Desk, expected: &[(FixtureId, Attribute)]) {
    let expected: Vec<Value> = expected
        .iter()
        .map(|(fixture, attribute)| json!({"fixture": fixture, "attribute": attribute}))
        .collect();
    let matches = |state: &State| match live_of(state) {
        None => expected.is_empty(),
        Some(live) => {
            let live = live.as_array().cloned().unwrap_or_default();
            !expected.is_empty()
                && live.len() == expected.len()
                && expected.iter().all(|e| live.contains(e))
        }
    };
    desk.published(&format!("live {expected:?}"), matches);
}

#[track_caller]
fn assert_position(desk: &Desk, control: &str, level: f32) {
    desk.published(&format!("{control} at {level}"), |state| {
        state
            .control_levels
            .iter()
            .any(|l| l.control == control && (l.level - level).abs() < 0.5)
    });
}

/// The rig with a 16-bit fixture "Fine" at 201 and 202 that no scene holds.
fn fine_desk() -> (Desk, Vec<FixtureId>, FixtureId) {
    let (mut engine, ids) = rig();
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
        .add_fixture("Fine", &fine, "Standard", 1, COARSE)
        .unwrap();
    (start(engine), ids, id)
}

// @req US-898, FR-1612
#[test]
fn releasing_a_fixture_ends_the_live_send_of_a_fader_without_a_link() {
    let (desk, ids) = desk();
    desk.level("Front dim", 90.0);
    send_live(&desk, "Front dim", &ids[..1], INTENSITY, 90.0);
    desk.assert_out(ids[0], INTENSITY, 90.0, "the live send");

    release(&desk, &ids[..1]);

    desk.assert_out(ids[0], INTENSITY, 80.0, "the scene counts again");
    desk.assert_frame(PAR_1, Percent(80.0).to_dmx(), "the output");
    assert_position(&desk, "Front dim", 90.0);
}

// @req US-898, FR-1612
#[test]
fn a_master_paused_by_its_own_live_send_acts_again_after_the_release() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();
    desk.assert_frame(PAR_1, 102, "80 % at 50 %");
    send_live(&desk, "Front dim", &ids[..1], INTENSITY, 50.0);
    desk.published("the master pauses", |s| s.universes[0].values[0] != 102);
    assert!(desk.inputs(ids[0], INTENSITY).is_empty(), "paused");

    release(&desk, &ids[..1]);

    desk.assert_frame(PAR_1, 102, "the master acts again");
    assert_eq!(desk.inputs(ids[0], INTENSITY).len(), 1);
    assert_position(&desk, "Front dim", 50.0);
}

// @req US-898, FR-1612
#[test]
fn releasing_one_channel_lets_its_master_act_again() {
    let (desk, ids) = desk();
    desk.front_dim_at_half();
    send_live(&desk, "Front dim", &ids[..1], INTENSITY, 90.0);
    desk.assert_frame(PAR_1, Percent(90.0).to_dmx(), "the master pauses");

    release_channel(&desk, PAR_1);

    desk.assert_frame(PAR_1, 102, "80 % at 50 %");
}

// @req US-898, FR-1612
#[test]
fn releasing_one_fixture_keeps_the_live_send_to_the_other() {
    let (desk, ids) = desk();
    send_live(&desk, "Front dim", &ids[..2], INTENSITY, 90.0);

    release(&desk, &ids[..1]);

    desk.assert_out(ids[0], INTENSITY, 80.0, "PAR 1 is released");
    desk.assert_out(ids[1], INTENSITY, 90.0, "PAR 2 keeps the send");
    assert_live(&desk, &[(ids[1], INTENSITY)]);
}

// @req US-898, FR-1612
#[test]
fn releasing_a_dmx_channel_ends_the_live_send_of_that_fixture_channel_only() {
    let (desk, ids) = desk();
    send_live(&desk, "Front dim", &ids[..2], INTENSITY, 90.0);
    send_live(&desk, "Front dim", &ids[..1], RED, 90.0);
    desk.assert_frame(PAR_1_RED, Percent(90.0).to_dmx(), "the live red");

    release_channel(&desk, PAR_1_RED);

    desk.assert_out(ids[0], RED, 80.0, "red is released");
    desk.assert_out(ids[0], INTENSITY, 90.0, "intensity stays");
    desk.assert_out(ids[1], INTENSITY, 90.0, "PAR 2 stays");
    assert_live(&desk, &[(ids[0], INTENSITY), (ids[1], INTENSITY)]);
}

#[track_caller]
fn releases_the_whole_16_bit_channel(address: u16) {
    let (desk, ids, fine) = fine_desk();
    send_live(&desk, "Front dim", &[fine, ids[0]], INTENSITY, 90.0);
    desk.assert_frame(COARSE, 230, "the live send");

    release_channel(&desk, address);

    desk.assert_frame(COARSE, 0, "coarse");
    desk.assert_frame(FINE, 0, "fine");
    desk.assert_out(ids[0], INTENSITY, 90.0, "another fixture keeps its send");
    assert_live(&desk, &[(ids[0], INTENSITY)]);
}

// @req US-898, FR-1612
#[test]
fn releasing_the_coarse_address_ends_a_16_bit_live_send() {
    releases_the_whole_16_bit_channel(COARSE);
}

// @req US-898, FR-1612
#[test]
fn releasing_the_fine_address_ends_a_16_bit_live_send() {
    releases_the_whole_16_bit_channel(FINE);
}

// @req US-898, FR-1612
#[test]
fn a_fader_with_a_link_keeps_sending_after_releasing_fixtures() {
    let (desk, ids) = desk();
    let wash = ids[8];
    // "Back dim" sends to the wash by its link and live to PAR 1.
    send_live(&desk, "Back dim", &ids[..1], INTENSITY, 90.0);
    desk.level("Back dim", 50.0);
    desk.assert_out(wash, INTENSITY, 50.0, "the link");
    desk.assert_out(ids[0], INTENSITY, 90.0, "the live send");

    release(&desk, &ids);

    desk.assert_out(ids[0], INTENSITY, 80.0, "the live send ends");
    desk.assert_out(wash, INTENSITY, 50.0, "the link keeps sending");
    desk.level("Back dim", 70.0);
    desk.assert_out(wash, INTENSITY, 70.0, "the link still follows");
}

// @req US-898, FR-1612
#[test]
fn a_fader_with_a_link_keeps_sending_after_releasing_channels() {
    let (desk, ids) = desk();
    let wash = ids[8];
    send_live(&desk, "Back dim", &ids[..1], INTENSITY, 90.0);
    desk.level("Back dim", 50.0);

    release_channel(&desk, WASH);
    release_channel(&desk, PAR_1);

    desk.assert_out(ids[0], INTENSITY, 80.0, "the live send ends");
    desk.assert_out(wash, INTENSITY, 50.0, "the link keeps sending");
}

// A guard: releasing by hand has no say over group channels, group faders and
// effects.
// @req US-898, FR-1612
#[test]
fn group_channels_group_faders_and_effects_stay_after_releasing_all() {
    let (desk, ids) = with_beat();
    let wash = ids[8];
    desk.ok(json!({"type": "StartEffect", "name": "Beat"}));
    desk.ok(json!({"type": "SetGroup", "group": "Front PARs",
        "attribute": INTENSITY, "level": 90.0, "source": "All stage"}));
    desk.ok(json!({"type": "SetGroupChannelByHand", "group": "Back",
        "channel": "Red", "level": 40.0}));
    desk.assert_out(wash, INTENSITY, 70.0, "the effect");

    release(&desk, &ids);

    desk.assert_out(ids[0], INTENSITY, 90.0, "the group channel");
    desk.assert_out(wash, RED, 40.0, "the group fader");
    desk.assert_out(wash, INTENSITY, 70.0, "the effect");
}

// @req US-898, FR-1612
#[test]
fn a_release_ends_a_hand_value_and_a_live_send_on_one_channel() {
    let (desk, ids) = desk();
    send_live(&desk, "Front dim", &ids[..2], INTENSITY, 90.0);
    desk.ok(json!({"type": "SetByHand", "fixtures": [ids[0], ids[1]],
        "attribute": INTENSITY, "level": 20.0}));
    desk.assert_out(ids[0], INTENSITY, 20.0, "by hand wins");

    release(&desk, &ids[..1]);

    desk.assert_out(ids[0], INTENSITY, 80.0, "both are gone");

    release_channel(&desk, PAR_1 + 2);
    release(&desk, &ids[1..2]);

    desk.assert_out(ids[1], INTENSITY, 80.0, "both are gone on PAR 2");
}

// @req FR-341, FR-1612
#[test]
fn a_linked_fader_under_a_hand_value_counts_again_after_the_release() {
    let (desk, ids) = desk();
    let wash = ids[8];
    desk.level("Back dim", 50.0);
    desk.ok(json!({"type": "SetByHand", "fixtures": [wash],
        "attribute": INTENSITY, "level": 20.0}));
    desk.assert_out(wash, INTENSITY, 20.0, "by hand wins");

    release(&desk, &[wash]);

    desk.assert_out(wash, INTENSITY, 50.0, "the linked fader again");
}

// @req US-898, FR-1612
#[test]
fn the_state_lists_each_live_channel_once() {
    let (desk, ids) = desk();
    send_live(&desk, "Front dim", &ids[..2], INTENSITY, 90.0);
    send_live(&desk, "All stage", &ids[..1], INTENSITY, 30.0);
    send_live(&desk, "All stage", &ids[..1], RED, 30.0);

    assert_live(
        &desk,
        &[(ids[0], INTENSITY), (ids[1], INTENSITY), (ids[0], RED)],
    );

    release(&desk, &ids);

    assert_live(&desk, &[]);
}

// @req US-898, FR-1612
#[test]
fn the_state_does_not_list_what_a_link_drives() {
    let (desk, ids) = desk();
    desk.level("Back dim", 50.0);
    desk.assert_out(ids[8], INTENSITY, 50.0, "the link");
    assert_live(&desk, &[]);

    send_live(&desk, "Back dim", &ids[..1], INTENSITY, 90.0);

    assert_live(&desk, &[(ids[0], INTENSITY)]);
}
