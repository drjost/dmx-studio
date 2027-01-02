// Releasing also ends what faders and knobs sent live to the selected fixtures
// (US-898, FR-1612).
//
// Everything goes through the client messages and the running engine, as a
// device does it. "live" of the state is read as JSON.

use crate::common::fixture_type;
use crate::masters::{Desk, INTENSITY, PAR_1, RED, desk, rig, start, with_beat};

use dmx_studio::engine::{Attribute, ChannelDetail, Engine, FixtureId, Mode, Percent, State};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, MixerMode, OutputValue, Page, ROWS,
    RowDrive, RowOutput,
};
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

// What a row writes is linked, a colour a mixer derives included.

fn front_link() -> Link {
    Link::Group {
        name: "Front".into(),
    }
}

fn one_control(control: Control) -> Layout {
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            controls: vec![control],
            left_out: Vec::new(),
        }],
    }
}

/// A fixture in the group "Front" with an intensity at address 1 and the given
/// channels from address 2.
fn single(channels: &[Attribute]) -> (Engine, FixtureId) {
    let mut engine = Engine::new();
    let channels = [&[INTENSITY], channels].concat();
    let kind = fixture_type("Colour", &channels);
    let id = engine
        .add_fixture("Colour 1", &kind, "Standard", 1, 1)
        .unwrap();
    engine.save_group("Front", &[id]).unwrap();
    (engine, id)
}

/// Releases the fixture as the property panel does.
fn by_fixture(desk: &Desk, id: FixtureId, _channels: &[u16]) {
    release(desk, &[id]);
}

/// Releases the DMX channels as the Channels view does.
fn by_channel(desk: &Desk, _id: FixtureId, channels: &[u16]) {
    for &channel in channels {
        release_channel(desk, channel);
    }
}

type Release = fn(&Desk, FixtureId, &[u16]);

/// A mixer "Mix" with rows for red, green and blue on "Front", moved to the
/// given colour.
fn mixed(channels: &[Attribute], colour: [f32; 3]) -> (Desk, FixtureId) {
    let (mut engine, id) = single(channels);
    let mut mixer = Control::new("Mix", ControlKind::ColourMixer, 1, 1, 2, 2);
    mixer.mixer = Some(MixerMode::Rgb);
    mixer.rows = [
        (RowOutput::Red, Attribute::Red),
        (RowOutput::Green, Attribute::Green),
        (RowOutput::Blue, Attribute::Blue),
    ]
    .into_iter()
    .map(|(output, attribute)| LinkRow::new(front_link(), RowDrive::Output { output, attribute }))
    .collect();
    engine.set_layout(one_control(mixer)).unwrap();
    let desk = start(engine);
    let outputs: Vec<OutputValue> = [RowOutput::Red, RowOutput::Green, RowOutput::Blue]
        .into_iter()
        .zip(colour)
        .map(|(output, level)| OutputValue { output, level })
        .collect();
    desk.ok(json!({"type": "SetControlOutputs", "control": "Mix", "outputs": outputs}));
    (desk, id)
}

const RGB_LIME: [Attribute; 4] = [
    Attribute::Red,
    Attribute::Green,
    Attribute::Blue,
    Attribute::Lime,
];

const RGB_CMY: [Attribute; 6] = [
    Attribute::Red,
    Attribute::Green,
    Attribute::Blue,
    Attribute::Cyan,
    Attribute::Magenta,
    Attribute::Yellow,
];

#[track_caller]
fn keeps_the_lime_of_a_mixer(release: Release) {
    let (desk, id) = mixed(&RGB_LIME, [75.0, 100.0, 0.0]);
    desk.assert_frame(5, 255, "lime of the mix");

    release(&desk, id, &[5]);

    desk.assert_frame(5, 255, "the link keeps lime");
}

// @req FR-1612, FR-710
#[test]
fn releasing_a_fixture_keeps_the_lime_of_a_linked_mixer() {
    keeps_the_lime_of_a_mixer(by_fixture);
}

// @req FR-1612, FR-710, FR-341
#[test]
fn releasing_a_channel_keeps_the_lime_of_a_linked_mixer() {
    keeps_the_lime_of_a_mixer(by_channel);
}

#[track_caller]
fn keeps_the_cmy_of_a_mixer(release: Release) {
    let (desk, id) = mixed(&RGB_CMY, [100.0, 0.0, 0.0]);
    desk.assert_frame(6, 255, "magenta of the mix");
    desk.assert_frame(7, 255, "yellow of the mix");

    release(&desk, id, &[5, 6, 7]);

    desk.assert_frame(6, 255, "the link keeps magenta");
    desk.assert_frame(7, 255, "the link keeps yellow");
}

// @req FR-1612, FR-710
#[test]
fn releasing_a_fixture_keeps_the_cmy_flags_of_a_linked_mixer() {
    keeps_the_cmy_of_a_mixer(by_fixture);
}

// @req FR-1612, FR-710, FR-341
#[test]
fn releasing_channels_keeps_the_cmy_flags_of_a_linked_mixer() {
    keeps_the_cmy_of_a_mixer(by_channel);
}

// @req FR-1612, FR-710
#[test]
fn the_state_does_not_list_the_derived_colours_of_a_linked_mixer() {
    for (channels, colour) in [
        (&RGB_LIME[..], [75.0, 100.0, 0.0]),
        (&RGB_CMY[..], [100.0, 0.0, 0.0]),
    ] {
        let (desk, _) = mixed(channels, colour);
        // Red at 2 or green at 3: the mix has reached the output.
        desk.assert_frame(if colour[1] > 0.0 { 3 } else { 2 }, 255, "the mix");

        assert_live(&desk, &[]);
    }
}

/// A colour grid "Grid" over an RGB fixture in "Front" whose Red was pressed.
fn pressed_grid(with_targets: bool) -> (Desk, FixtureId) {
    let (mut engine, id) = single(&[Attribute::Red, Attribute::Green, Attribute::Blue]);
    let mut grid = Control::new("Grid", ControlKind::ColourGrid, 1, 1, 3, 2);
    if with_targets {
        grid.targets = vec![front_link()];
    }
    engine.set_layout(one_control(grid)).unwrap();
    let desk = start(engine);
    send_live(&desk, "Grid", &[id], RED, 100.0);
    desk.assert_frame(2, 255, "the press");
    (desk, id)
}

#[track_caller]
fn keeps_the_press_of_a_grid_with_targets(release: Release) {
    let (desk, id) = pressed_grid(true);

    release(&desk, id, &[2]);

    desk.assert_frame(2, 255, "the grid keeps its colour");
}

// @req FR-1612, FR-1162
#[test]
fn releasing_a_fixture_keeps_the_colour_of_a_grid_with_targets() {
    keeps_the_press_of_a_grid_with_targets(by_fixture);
}

// @req FR-1612, FR-1162, FR-341
#[test]
fn releasing_a_channel_keeps_the_colour_of_a_grid_with_targets() {
    keeps_the_press_of_a_grid_with_targets(by_channel);
}

// @req FR-1612, FR-1162
#[test]
fn the_state_does_not_list_the_cells_of_a_grid_with_targets() {
    let (desk, _) = pressed_grid(true);

    assert_live(&desk, &[]);
}

#[track_caller]
fn ends_the_press_of_a_grid_without_targets(release: Release) {
    let (desk, id) = pressed_grid(false);
    assert_live(&desk, &[(id, RED)]);

    release(&desk, id, &[2]);

    desk.assert_frame(2, 0, "the send to the selection ends");
    assert_live(&desk, &[]);
}

// @req FR-1612, FR-1162
#[test]
fn releasing_a_fixture_ends_the_send_of_a_grid_without_targets() {
    ends_the_press_of_a_grid_without_targets(by_fixture);
}

// @req FR-1612, FR-1162, FR-341
#[test]
fn releasing_a_channel_ends_the_send_of_a_grid_without_targets() {
    ends_the_press_of_a_grid_without_targets(by_channel);
}

// A row that never writes a fixture channel does not make an earlier live send
// of its control linked.

/// An unlinked fader "F" sends 90 % to the intensity of PAR 1, is then linked
/// by `row` to a target that reaches PAR 1 and is moved to 20 %.
fn linked_afterwards(row: LinkRow) -> (Desk, FixtureId) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[INTENSITY, RED]);
    let id = engine
        .add_fixture("PAR 1", &par, "Standard", 1, PAR_1)
        .unwrap();
    engine.save_group("Front", &[id]).unwrap();
    let mut fader = Control::new("F", ControlKind::Fader, 1, 1, 1, 3);
    engine.set_layout(one_control(fader.clone())).unwrap();
    let desk = start(engine);
    send_live(&desk, "F", &[id], INTENSITY, 90.0);
    fader.rows = vec![row];
    desk.ok(json!({"type": "SetLayout", "layout": one_control(fader)}));
    desk.level("F", 20.0);
    desk.assert_frame(PAR_1, 230, "the live send is higher");
    (desk, id)
}

#[track_caller]
fn ends_the_send_and_keeps_the_row(row: LinkRow, release: Release) {
    let (desk, id) = linked_afterwards(row);
    assert_live(&desk, &[(id, INTENSITY)]);

    release(&desk, id, &[PAR_1]);

    desk.assert_frame(PAR_1, 51, "the row keeps counting");
    assert_live(&desk, &[]);
}

fn group_channel_row() -> LinkRow {
    let target = Link::GroupChannel {
        group: "Front".into(),
        channel: "Intensity".into(),
    };
    LinkRow::new(target, RowDrive::Value)
}

fn dmx_row(drive: RowDrive) -> LinkRow {
    let target = Link::Channel {
        universe: 1,
        channel: PAR_1,
    };
    LinkRow::new(target, drive)
}

// @req FR-1612
#[test]
fn releasing_a_fixture_ends_a_send_of_a_fader_now_on_a_group_channel() {
    ends_the_send_and_keeps_the_row(group_channel_row(), by_fixture);
}

// @req FR-1612, FR-341
#[test]
fn releasing_a_channel_ends_a_send_of_a_fader_now_on_a_group_channel() {
    ends_the_send_and_keeps_the_row(group_channel_row(), by_channel);
}

// @req FR-1612
#[test]
fn releasing_a_fixture_ends_a_send_of_a_fader_now_on_a_dmx_channel() {
    ends_the_send_and_keeps_the_row(dmx_row(RowDrive::Value), by_fixture);
}

// @req FR-1612, FR-341
#[test]
fn releasing_a_channel_ends_a_send_of_a_fader_now_on_a_dmx_channel() {
    ends_the_send_and_keeps_the_row(dmx_row(RowDrive::Value), by_channel);
}

// @req FR-1612
#[test]
fn releasing_a_fixture_ends_a_send_of_a_fader_now_on_a_channel_value() {
    ends_the_send_and_keeps_the_row(dmx_row(RowDrive::ChannelValue), by_fixture);
}

// @req FR-1612, FR-341
#[test]
fn releasing_a_channel_ends_a_send_of_a_fader_now_on_a_channel_value() {
    ends_the_send_and_keeps_the_row(dmx_row(RowDrive::ChannelValue), by_channel);
}

// The Release button of a channel ends a value of the property panel too.

#[track_caller]
fn set_by_hand(desk: &Desk, fixtures: &[FixtureId], attribute: Attribute, level: f32) {
    desk.ok(json!({"type": "SetByHand", "fixtures": fixtures,
        "attribute": attribute, "level": level}));
}

fn assert_by_hand(desk: &Desk, expected: &[(FixtureId, Attribute)]) {
    let mut expected = expected.to_vec();
    expected.sort();
    desk.published(&format!("by hand {expected:?}"), |state| {
        state
            .by_hand
            .iter()
            .map(|h| (h.fixture, h.attribute))
            .eq(expected.iter().copied())
    });
}

// @req FR-341, FR-535, FR-1612
#[test]
fn releasing_a_dmx_channel_ends_the_value_set_by_hand_there() {
    let (desk, ids) = desk();
    set_by_hand(&desk, &ids[..2], INTENSITY, 20.0);
    set_by_hand(&desk, &ids[..1], RED, 20.0);
    desk.assert_out(ids[0], INTENSITY, 20.0, "by hand");

    release_channel(&desk, PAR_1);

    desk.assert_out(ids[0], INTENSITY, 80.0, "the scene again");
    desk.assert_out(ids[0], RED, 20.0, "another channel stays");
    desk.assert_out(ids[1], INTENSITY, 20.0, "another fixture stays");
    assert_by_hand(&desk, &[(ids[0], RED), (ids[1], INTENSITY)]);
}

#[track_caller]
fn releases_the_whole_16_bit_hand_value(address: u16) {
    let (desk, _, fine) = fine_desk();
    set_by_hand(&desk, &[fine], INTENSITY, 90.0);
    desk.assert_frame(COARSE, 230, "by hand");

    release_channel(&desk, address);

    desk.assert_frame(COARSE, 0, "coarse");
    desk.assert_frame(FINE, 0, "fine");
    assert_by_hand(&desk, &[]);
}

// @req FR-341, FR-535, FR-1612
#[test]
fn releasing_the_coarse_address_ends_a_16_bit_value_set_by_hand() {
    releases_the_whole_16_bit_hand_value(COARSE);
}

// @req FR-341, FR-535, FR-1612
#[test]
fn releasing_the_fine_address_ends_a_16_bit_value_set_by_hand() {
    releases_the_whole_16_bit_hand_value(FINE);
}
