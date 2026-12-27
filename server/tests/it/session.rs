// The Session page on the engine: columns of groups, rows of scenes, one clip
// per column and launches on the beat of the show tempo (US-173 to US-178,
// ADR-0061). The engine gets fixed instants, so the clock is exact.

use crate::common;

use std::time::{Duration, Instant};

use common::effects::{on_group, sawtooth};
use common::output::{dimmers, dmx, secs, to_dmx};
use dmx_studio::engine::{Attribute, Cell, Engine, FixtureId, Percent, Quantise, Queued};

/// One beat at 120 beats per minute.
const BEAT: f32 = 0.5;

/// Five dimmers: "Front" holds channels 1 and 2, "Back" channels 3 and 4,
/// channel 5 is in no group. "Verse" sets Front to 80 %, "Chorus" Front to
/// 30 % and Back to 100 %, both without fade; then every dimmer is at 20 %.
/// Intensity mixes highest-wins, so a wave on Back (channel 3) is compared
/// with a reference on channel 5. The tempo is 120 BPM with beat 0 at
/// `start`.
fn rig(start: Instant) -> (Engine, Vec<FixtureId>) {
    let (mut engine, ids) = dimmers(5);
    engine.save_group("Front", &ids[..2]).unwrap();
    engine.save_group("Back", &ids[2..]).unwrap();
    engine.set(&ids[..2], Attribute::Intensity, Percent(80.0));
    engine
        .save_scene("Verse", &ids[..2], Duration::ZERO)
        .unwrap();
    engine.set(&ids[..2], Attribute::Intensity, Percent(30.0));
    engine.set(&ids[2..], Attribute::Intensity, Percent(100.0));
    engine
        .save_scene("Chorus", &ids[..4], Duration::ZERO)
        .unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(20.0));
    engine.set_show_tempo(120.0, true, start);
    (engine, ids)
}

/// The instant of `beat` at 120 BPM from `start`.
fn beat(start: Instant, beat: f32) -> Instant {
    start + secs(beat * BEAT)
}

/// Makes the effect instance `name`: a ramp of 2 s on the intensity of the
/// group `group`.
fn wave(engine: &mut Engine, name: &str, group: &str) {
    engine.set_effect_definition(sawtooth("Ramp", 2.0)).unwrap();
    engine
        .set_effect_instance(on_group(name, "Ramp", group, Attribute::Intensity))
        .unwrap();
}

/// A cell that holds the effect instance `name`.
fn clip(name: &str) -> Option<Cell> {
    Some(Cell::Effect {
        instance: name.into(),
    })
}

/// A second ramp "Reference" on channel 5, to start beside a clip.
fn reference(engine: &mut Engine, ids: &[FixtureId]) {
    engine.save_group("Ref", &ids[4..]).unwrap();
    wave(engine, "Reference", "Ref");
}

fn queued(engine: &Engine, at: Instant, column: &str) -> Option<Queued> {
    engine
        .session_state(at)
        .columns
        .into_iter()
        .find(|c| c.name == column)
        .and_then(|c| c.queued)
}

fn assert_level(engine: &Engine, at: Instant, channel: usize, level: f32, what: &str) {
    let actual = dmx(engine, at, channel);
    let expected = to_dmx(level);
    assert!(
        actual.abs_diff(expected) <= 2,
        "{what}: channel {channel} is {actual}, expected {expected} ({level} %)"
    );
}

// @req US-174, FR-441
#[test]
fn the_grid_has_a_column_per_group_then_the_free_columns() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);

    engine.add_column("FX").unwrap();

    let columns = engine.session_columns();
    assert_eq!(
        columns,
        vec![
            ("Front".to_string(), true),
            ("Back".to_string(), true),
            ("FX".to_string(), false),
        ]
    );
    assert!(
        engine.add_column("Front").is_err(),
        "a column name is unique"
    );
    let names: Vec<&str> = engine.scenes().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Verse", "Chorus"], "one row per scene");
}

// @req US-174, FR-441
#[test]
fn a_scenes_values_for_a_group_form_the_look_clip_of_its_column() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.set_quantise(Quantise::None);

    engine.launch_clip("Front", "Verse", start).unwrap();

    assert_level(&engine, start, 1, 80.0, "the look of Verse on Front");
    assert_level(&engine, start, 3, 20.0, "Back is not part of the clip");
    assert!(
        engine.launch_clip("Back", "Verse", start).is_err(),
        "Verse has no values for Back, so its cell is empty"
    );
}

// @req US-173, FR-442, FR-520
#[test]
fn a_cell_holds_nothing_one_clip_or_a_stop_mark() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    wave(&mut engine, "Wave", "Back");
    engine.add_column("FX").unwrap();

    engine.set_clip("Verse", "FX", clip("Wave")).unwrap();
    engine.set_clip("Chorus", "FX", Some(Cell::Stop)).unwrap();

    let verse = &engine.scenes()[0];
    assert_eq!(Some(verse.clips["FX"].clone()), clip("Wave"));
    assert_eq!(engine.scenes()[1].clips["FX"], Cell::Stop);
    engine.set_clip("Verse", "FX", None).unwrap();
    assert!(!engine.scenes()[0].clips.contains_key("FX"));
    assert!(
        engine
            .set_clip("Verse", "Nowhere", Some(Cell::Stop))
            .is_err()
    );
}

// @req US-173, FR-445, FR-444
#[test]
fn a_launch_at_beat_two_and_a_half_starts_at_the_next_bar() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.set_quantise(Quantise::Bar);

    engine
        .launch_clip("Front", "Verse", beat(start, 2.5))
        .unwrap();
    engine.tick(beat(start, 3.9));

    assert_level(&engine, beat(start, 3.9), 1, 20.0, "before the bar");
    assert_eq!(
        queued(&engine, beat(start, 3.9), "Front"),
        Some(Queued {
            scene: Some("Verse".into()),
            beat: 4.0
        })
    );
    engine.tick(beat(start, 4.02));
    assert_level(&engine, beat(start, 4.02), 1, 80.0, "from the bar on");
    assert_eq!(engine.playing("Front"), Some("Verse"));
}

// @req US-173, FR-444
#[test]
fn the_quantisation_decides_the_moment_of_a_launch() {
    for (quantise, starts) in [
        (Quantise::None, 2.5),
        (Quantise::Beat, 3.0),
        (Quantise::Bar, 4.0),
        (Quantise::TwoBars, 8.0),
    ] {
        let start = Instant::now();
        let (mut engine, _) = rig(start);
        engine.set_quantise(quantise);

        engine
            .launch_clip("Front", "Verse", beat(start, 2.5))
            .unwrap();
        engine.tick(beat(start, starts - 0.1));
        let waiting = engine.playing("Front").is_none();
        engine.tick(beat(start, starts));

        assert!(
            quantise == Quantise::None || waiting,
            "{quantise:?} waits until beat {starts}"
        );
        assert_eq!(
            engine.playing("Front"),
            Some("Verse"),
            "{quantise:?} starts at beat {starts}"
        );
    }
}

// @req US-173, FR-445, NFR-050
#[test]
fn a_clip_is_anchored_to_the_beat_and_sends_its_values_in_the_next_frame() {
    let start = Instant::now();
    let (mut engine, ids) = rig(start);
    wave(&mut engine, "Wave", "Back");
    engine.set_quantise(Quantise::Bar);
    engine.set_clip("Verse", "Front", clip("Wave")).unwrap();

    engine
        .launch_clip("Front", "Verse", beat(start, 2.5))
        .unwrap();
    // The frame loop ticks every 25 ms; this tick comes 20 ms after the bar.
    let late = beat(start, 4.0) + Duration::from_millis(20);
    assert!(engine.tick(late), "the waiting launch is carried out");
    // A reference started exactly on the beat on a Back dimmer.
    reference(&mut engine, &ids);
    engine.start_effect("Reference", beat(start, 4.0)).unwrap();

    for step in 0..8 {
        let at = late + Duration::from_millis(5) + secs(0.25 * step as f32);
        assert_eq!(
            dmx(&engine, at, 3),
            dmx(&engine, at, 5),
            "the clip runs as if started on the beat ({step})"
        );
    }
    let state = engine.session_state(late);
    let front = state.columns.iter().find(|c| c.name == "Front").unwrap();
    assert!((front.started_beat.unwrap() - 4.0).abs() < 1e-6);
}

// @req US-173, FR-443
#[test]
fn a_new_clip_in_a_column_stops_the_old_one_and_fades_in() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    wave(&mut engine, "Wave", "Back");
    engine.set_quantise(Quantise::None);
    engine.set_clip("Verse", "Front", clip("Wave")).unwrap();
    engine.launch_clip("Front", "Verse", start).unwrap();
    // Chorus takes 2 s to fade in.
    let mut chorus = engine.scenes()[1].clone();
    chorus.fade_ms = 2000;
    engine.restore_scenes(vec![engine.scenes()[0].clone(), chorus]);
    let change = start + secs(1.0);
    let before = dmx(&engine, change, 1);

    engine.launch_clip("Front", "Chorus", change).unwrap();

    engine.tick(change);
    assert!(
        !engine.running_effects().contains(&"Wave".to_string()),
        "the wave of Verse stops"
    );
    let halfway = f32::from(dmx(&engine, change + secs(1.0), 1));
    let end = to_dmx(30.0);
    assert!(
        (halfway - (f32::from(before) + f32::from(end)) / 2.0).abs() <= 3.0,
        "halfway through the fade: {halfway}, from {before} to {end}"
    );
    assert_level(&engine, change + secs(2.0), 1, 30.0, "after the fade");
    assert_eq!(engine.playing("Front"), Some("Chorus"));
}

// @req US-173, FR-443, FR-837
#[test]
fn an_instance_both_clips_hold_keeps_its_phase() {
    let start = Instant::now();
    let (mut engine, ids) = rig(start);
    wave(&mut engine, "Wave", "Back");
    engine.set_quantise(Quantise::None);
    engine.set_clip("Verse", "Front", clip("Wave")).unwrap();
    engine.set_clip("Chorus", "Front", clip("Wave")).unwrap();
    engine.launch_clip("Front", "Verse", start).unwrap();
    reference(&mut engine, &ids);
    engine.start_effect("Reference", start).unwrap();

    engine
        .launch_clip("Front", "Chorus", start + secs(0.7))
        .unwrap();

    for step in 0..6 {
        let at = start + secs(0.8 + 0.3 * step as f32);
        assert_eq!(
            dmx(&engine, at, 3),
            dmx(&engine, at, 5),
            "the wave goes on without a restart ({step})"
        );
    }
}

// @req US-173, FR-447
#[test]
fn a_later_launch_replaces_a_waiting_one() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.set_quantise(Quantise::Bar);

    engine
        .launch_clip("Front", "Verse", beat(start, 1.0))
        .unwrap();
    engine
        .launch_clip("Front", "Chorus", beat(start, 2.0))
        .unwrap();
    engine.tick(beat(start, 4.0));

    assert_eq!(engine.playing("Front"), Some("Chorus"));
    assert_level(&engine, beat(start, 4.0), 1, 30.0, "the later launch");

    engine
        .launch_clip("Front", "Verse", beat(start, 5.0))
        .unwrap();
    engine.stop_column("Front", beat(start, 6.0)).unwrap();
    assert_eq!(
        queued(&engine, beat(start, 6.0), "Front"),
        Some(Queued {
            scene: None,
            beat: 8.0
        }),
        "the stop waits instead of the launch"
    );
    engine.tick(beat(start, 8.0));
    assert_eq!(engine.playing("Front"), None);
}

// @req US-173, FR-523
#[test]
fn launching_the_playing_clip_restarts_it_on_the_next_moment() {
    let start = Instant::now();
    let (mut engine, ids) = rig(start);
    wave(&mut engine, "Wave", "Back");
    engine.set_quantise(Quantise::Beat);
    engine.set_clip("Verse", "Front", clip("Wave")).unwrap();
    engine.launch_clip("Front", "Verse", start).unwrap();

    engine
        .launch_clip("Front", "Verse", beat(start, 1.4))
        .unwrap();
    engine.tick(beat(start, 2.0));
    reference(&mut engine, &ids);
    engine.start_effect("Reference", beat(start, 2.0)).unwrap();

    for step in 0..6 {
        let at = beat(start, 2.1) + secs(0.3 * step as f32);
        assert_eq!(
            dmx(&engine, at, 3),
            dmx(&engine, at, 5),
            "the clip starts again from its beginning ({step})"
        );
    }
}

// @req US-174, FR-448
#[test]
fn a_row_launch_starts_every_clip_of_the_row_at_the_same_moment() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.set_quantise(Quantise::Bar);

    engine.launch_row("Chorus", beat(start, 1.0)).unwrap();
    engine.tick(beat(start, 3.9));
    assert_level(&engine, beat(start, 3.9), 1, 20.0, "Front waits");
    assert_level(&engine, beat(start, 3.9), 3, 20.0, "Back waits");
    engine.tick(beat(start, 4.0));

    assert_level(&engine, beat(start, 4.0), 1, 30.0, "Front starts");
    assert_level(&engine, beat(start, 4.0), 3, 100.0, "Back starts");
    assert_eq!(engine.playing("Front"), Some("Chorus"));
    assert_eq!(engine.playing("Back"), Some("Chorus"));
}

// @req US-174, FR-449
#[test]
fn an_empty_cell_keeps_its_column_running_on_a_row_launch() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.set_quantise(Quantise::None);
    engine.launch_row("Chorus", start).unwrap();

    engine.launch_row("Verse", start + secs(1.0)).unwrap();

    assert_eq!(engine.playing("Front"), Some("Verse"));
    assert_eq!(engine.playing("Back"), Some("Chorus"), "Back keeps running");
    assert_level(&engine, start + secs(1.0), 3, 100.0, "the look of Back");
}

// @req US-174, FR-520
#[test]
fn a_stop_mark_stops_its_column_at_the_rows_moment() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.set_quantise(Quantise::Bar);
    engine.set_clip("Verse", "Back", Some(Cell::Stop)).unwrap();
    engine.launch_row("Chorus", start).unwrap();

    engine.launch_row("Verse", beat(start, 1.0)).unwrap();
    engine.tick(beat(start, 3.0));
    assert_eq!(engine.playing("Back"), Some("Chorus"), "until the bar");
    engine.tick(beat(start, 4.0));

    assert_eq!(engine.playing("Back"), None);
    assert_eq!(engine.playing("Front"), Some("Verse"));
}

// @req US-175, FR-450
#[test]
fn a_column_stops_at_the_next_quantised_moment() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    wave(&mut engine, "Wave", "Back");
    engine.set_quantise(Quantise::Bar);
    engine.set_clip("Verse", "Front", clip("Wave")).unwrap();
    engine.launch_clip("Front", "Verse", start).unwrap();

    engine.stop_column("Front", beat(start, 5.0)).unwrap();
    engine.tick(beat(start, 7.9));
    assert_eq!(engine.playing("Front"), Some("Verse"), "until the bar");
    engine.tick(beat(start, 8.0));

    assert_eq!(engine.playing("Front"), None);
    assert!(engine.running_effects().is_empty(), "the wave stops");
    assert!(
        engine.stop_column("Back", beat(start, 8.0)).is_err(),
        "nothing plays in Back"
    );
}

// @req US-175, FR-451, FR-991
#[test]
fn stop_all_stops_every_clip_at_once_and_drops_waiting_launches() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    wave(&mut engine, "Wave", "Back");
    engine.add_column("FX").unwrap();
    engine.set_clip("Verse", "FX", clip("Wave")).unwrap();
    engine.set_quantise(Quantise::None);
    engine.launch_clip("FX", "Verse", start).unwrap();
    engine.launch_clip("Back", "Chorus", start).unwrap();
    engine.set_quantise(Quantise::Bar);
    engine
        .launch_clip("Front", "Verse", beat(start, 1.0))
        .unwrap();

    engine.stop_all(beat(start, 1.5));
    engine.tick(beat(start, 4.0));

    for column in ["Front", "Back", "FX"] {
        assert_eq!(engine.playing(column), None, "{column} is stopped");
        assert_eq!(queued(&engine, beat(start, 4.0), column), None);
    }
    assert!(engine.running_effects().is_empty());
}

// @req US-175, FR-459
#[test]
fn a_stopped_look_returns_to_the_values_before_it_over_its_fade_time() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let mut verse = engine.scenes()[0].clone();
    verse.fade_ms = 1000;
    engine.restore_scenes(vec![verse, engine.scenes()[1].clone()]);
    engine.set_quantise(Quantise::None);
    engine.launch_clip("Front", "Verse", start).unwrap();
    assert_level(&engine, start + secs(1.0), 1, 80.0, "the look plays");

    let stop = start + secs(2.0);
    engine.stop_column("Front", stop).unwrap();

    let halfway = f32::from(dmx(&engine, stop + secs(0.5), 1));
    assert!(
        (halfway - f32::from(to_dmx(50.0))).abs() <= 3.0,
        "halfway back: {halfway}"
    );
    assert_level(
        &engine,
        stop + secs(1.0),
        1,
        20.0,
        "the value before the clip",
    );
}

// @req US-176, FR-455, FR-445
#[test]
fn the_beat_counts_from_the_last_beat_one_at_the_show_tempo() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);

    assert!((engine.beat_at(beat(start, 6.0)) - 6.0).abs() < 1e-6);
    engine.set_show_tempo(60.0, true, beat(start, 6.0));

    assert!(
        engine.beat_at(beat(start, 6.0)).abs() < 1e-6,
        "a new beat 1"
    );
    assert!(
        (engine.beat_at(beat(start, 6.0) + secs(2.0)) - 2.0).abs() < 1e-6,
        "at 60 BPM one beat per second"
    );
    engine.set_show_tempo(300.0, false, start);
    assert_eq!(
        engine.show_tempo(),
        240.0,
        "the tempo stays within 40 to 240"
    );
}

// @req US-650, FR-1121, FR-1123
#[test]
fn a_scene_button_starts_its_clips_and_leaves_what_it_does_not_hold() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    wave(&mut engine, "Wave", "Back");
    engine.add_column("FX").unwrap();
    engine.set_clip("Verse", "FX", clip("Wave")).unwrap();
    engine.recall_scene("Verse", start).unwrap();
    assert_eq!(engine.playing("FX"), Some("Verse"));
    assert_eq!(engine.playing("Front"), Some("Verse"));

    engine.recall_scene("Chorus", start + secs(1.0)).unwrap();

    assert_eq!(engine.playing("Front"), Some("Chorus"));
    assert_eq!(engine.playing("Back"), Some("Chorus"));
    assert_eq!(engine.playing("FX"), Some("Verse"), "Chorus has no FX cell");
    assert_eq!(engine.running_effects(), ["Wave"]);
}
