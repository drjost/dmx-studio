// Fades of the virtual Intensity beside other sources (US-897, ADR-0186):
// no value stays no value, and 100 % is only what it gives while nothing
// sends to it.
//
// The fades are sampled over their whole length, so that a flash to full or
// to black between two points shows up. The same steps run with a real
// Intensity, which has to stay as it is.

use std::time::{Duration, Instant};

use crate::common;
use crate::masters::control_master;

use common::fixture_type;
use dmx_studio::engine::Attribute::{Blue, Green, Intensity, Red};
use dmx_studio::engine::{
    Attribute, ChannelRule, Engine, FixtureId, FlowQuery, MasterTarget, Percent, Quantise, Scene,
    SceneValue,
};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, Page, ROWS, RowDrive,
};
use dmx_studio::projects::Project;

const VIRTUAL: [Attribute; 3] = [Red, Green, Blue];
const REAL: [Attribute; 4] = [Intensity, Red, Green, Blue];
const RULES: [ChannelRule; 2] = [ChannelRule::Highest, ChannelRule::Latest];
const FADE: Duration = Duration::from_secs(2);

/// What holds the light at 20 % besides the scenes.
#[derive(Clone, Copy, Debug)]
enum Other {
    GroupFader,
    LiveFader,
}
const OTHERS: [Other; 2] = [Other::GroupFader, Other::LiveFader];

/// Two pars of the group "Wash" at full red. The light, in percent, is on
/// channel 1 for both kinds: the red of an RGB par, or its Intensity. The
/// scenes "Look" and "Low" fade in 2 s and store an Intensity of 40 % and
/// 30 %, but nothing sends to the Intensity yet.
fn wash(channels: &[Attribute], rule: ChannelRule) -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    engine.set_quantise(Quantise::None);
    let par = fixture_type("Par", channels);
    let step = u16::try_from(channels.len()).unwrap();
    let ids: Vec<FixtureId> = (0..2u16)
        .map(|i| {
            let name = format!("PAR {}", i + 1);
            engine
                .add_fixture(&name, &par, "Standard", 1, 1 + step * i)
                .unwrap()
        })
        .collect();
    engine.save_group("Wash", &ids).unwrap();
    engine.set(&ids, Red, Percent(100.0));
    for &id in &ids {
        engine.set_channel_rule(id, Intensity, Some(rule)).unwrap();
    }
    engine.save_scene("Look", &ids, FADE).unwrap();
    let plain = engine.scenes()[0].clone();
    engine.restore_scenes(vec![
        with_intensity(&plain, "Look", &ids, 40.0),
        with_intensity(&plain, "Low", &ids, 30.0),
    ]);
    (engine, ids)
}

fn with_intensity(plain: &Scene, name: &str, ids: &[FixtureId], level: f32) -> Scene {
    let mut scene = plain.clone();
    scene.name = name.into();
    scene.values.retain(|v| v.attribute != Intensity);
    scene.values.extend(ids.iter().map(|&fixture| SceneValue {
        fixture,
        attribute: Intensity,
        level,
    }));
    scene
}

/// A layout with the fader "Dim", which sends Intensity to `target`.
fn dim(target: Link) -> Layout {
    let mut control = Control::new("Dim", ControlKind::Fader, 1, 1, 1, 3);
    control.rows = vec![LinkRow {
        target,
        drive: RowDrive::Attribute {
            attribute: Intensity,
        },
        send: 100.0,
    }];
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

fn group() -> Link {
    Link::Group {
        name: "Wash".into(),
    }
}

fn hold(engine: &mut Engine, other: Other, level: f32) {
    match other {
        Other::GroupFader => engine
            .set_group_channel_by_hand("Wash", "Intensity", Percent(level), Instant::now())
            .unwrap(),
        Other::LiveFader => {
            if engine.layouts().is_empty() {
                engine.set_layout(dim(group())).unwrap();
            }
            engine.set_control_level("Dim", level);
        }
    }
}

/// The light at `now` in percent.
fn light(engine: &mut Engine, now: Instant) -> f32 {
    engine.tick(now);
    f32::from(engine.frame_at(now).universe(1)[0]) / 2.55
}

/// The light every 100 ms from `start` on, until half a second after the end
/// of a fade of 2 s.
fn samples(engine: &mut Engine, start: Instant) -> Vec<f32> {
    (0..=25)
        .map(|i| light(engine, start + Duration::from_millis(100 * i)))
        .collect()
}

/// The fade starts at `from`, ends at `to` and only moves towards it, so it
/// never leaves the range between them.
#[track_caller]
fn assert_fade(actual: &[f32], from: f32, to: f32, what: &str) {
    let near = |a: f32, b: f32| (a - b).abs() <= 1.0;
    let end = actual.len() - 6;
    let towards = actual
        .windows(2)
        .all(|w| (w[1] - w[0]) * (to - from).signum() >= -0.5);
    assert!(
        near(actual[0], from) && actual[end..].iter().all(|&a| near(a, to)) && towards,
        "{what}: not from {from} % straight to {to} %: {actual:.0?}"
    );
}

/// The light at 0, 500, 1000, 1500, 2000 and 2500 ms.
#[track_caller]
fn assert_points(actual: &[f32], expected: [f32; 6], what: &str) {
    for (i, &level) in expected.iter().enumerate() {
        let found = actual[i * 5];
        assert!(
            (found - level).abs() <= 1.0,
            "{what}: {found:.0} % at {} ms, expected {level} %: {actual:.0?}",
            i * 500
        );
    }
}

/// How many sources send to the Intensity of `id`; the report also lists
/// those that are silent.
fn sources(engine: &Engine, id: FixtureId) -> usize {
    let report = engine.flow(&FlowQuery::Fixtures { fixtures: vec![id] }, Instant::now());
    let channels = &report.fixtures[0].channels;
    let found = channels.iter().find(|c| c.attribute == Intensity);
    let listed = &found.expect("an Intensity").sources;
    listed.iter().filter(|s| s.changed.is_some()).count()
}

/// The Intensity values that a scene saved now stores.
fn stored_now(engine: &mut Engine) -> Vec<f32> {
    let name = engine.save_scene_as_new(Instant::now()).unwrap();
    let scene = engine.scenes().iter().find(|s| s.name == name).unwrap();
    let values = scene.values.iter();
    values
        .filter(|v| v.attribute == Intensity)
        .map(|v| v.level)
        .collect()
}

#[derive(Clone, Copy, Debug)]
enum End {
    Stop,
    StopAll,
}
const ENDS: [End; 2] = [End::Stop, End::StopAll];

fn end(engine: &mut Engine, how: End, now: Instant) {
    match how {
        End::Stop => engine.stop_column("Wash", now).unwrap(),
        End::StopAll => engine.stop_all(now),
    }
}

// --- A clip that stops ---

// @req US-897, FR-1605, FR-459
#[test]
fn a_stopped_clip_fades_to_the_other_source_and_leaves_no_value() {
    for (how, other, rule) in cases(ENDS) {
        let what = format!("{how:?}, {other:?}, {rule:?}");
        let (mut engine, ids) = wash(&VIRTUAL, rule);
        hold(&mut engine, other, 20.0);
        assert_eq!(sources(&engine, ids[0]), 1, "{what}: the other one");
        let start = Instant::now();
        engine.launch_clip("Wash", "Look", start).unwrap();
        let stop = start + Duration::from_secs(3);
        assert!((light(&mut engine, stop) - 40.0).abs() <= 1.0, "{what}");

        end(&mut engine, how, stop);

        assert_fade(&samples(&mut engine, stop), 40.0, 20.0, &what);
        assert_eq!(sources(&engine, ids[0]), 1, "{what}: only the other one");
        hold(&mut engine, other, 10.0);
        let later = light(&mut engine, stop + Duration::from_secs(4));
        assert!((later - 10.0).abs() <= 1.0, "{what}: dims to 10 %: {later}");
        assert_eq!(
            stored_now(&mut engine),
            Vec::<f32>::new(),
            "{what}: nothing left over"
        );
    }
}

// @req US-897, FR-1605, FR-459
#[test]
fn a_stopped_clip_without_another_source_fades_to_full_and_leaves_no_value() {
    for how in ENDS {
        for rule in RULES {
            let what = format!("{how:?}, {rule:?}");
            let (mut engine, ids) = wash(&VIRTUAL, rule);
            let start = Instant::now();
            engine.launch_clip("Wash", "Look", start).unwrap();
            let stop = start + Duration::from_secs(3);
            light(&mut engine, stop);

            end(&mut engine, how, stop);

            assert_fade(&samples(&mut engine, stop), 40.0, 100.0, &what);
            assert_eq!(sources(&engine, ids[0]), 0, "{what}: nothing sends");
            assert_eq!(
                stored_now(&mut engine),
                Vec::<f32>::new(),
                "{what}: nothing left over"
            );
        }
    }
}

// @req US-897, FR-1605, FR-459
#[test]
fn a_clip_stopped_without_a_fade_leaves_no_value() {
    let (mut engine, ids) = wash(&VIRTUAL, ChannelRule::Highest);
    engine.set_scene_fade("Look", Duration::ZERO).unwrap();
    hold(&mut engine, Other::GroupFader, 20.0);
    let start = Instant::now();
    engine.launch_clip("Wash", "Look", start).unwrap();
    assert!((light(&mut engine, start) - 40.0).abs() <= 1.0);

    let stop = start + Duration::from_secs(1);
    engine.stop_column("Wash", stop).unwrap();

    let after = light(&mut engine, stop);
    assert!((after - 20.0).abs() <= 1.0, "the group fader: {after}");
    assert_eq!(sources(&engine, ids[0]), 1);
    assert_eq!(stored_now(&mut engine), Vec::<f32>::new());
}

// @req US-897, FR-1605, FR-459, FR-443
#[test]
fn a_chain_of_clips_leaves_no_value_behind() {
    let (mut engine, ids) = wash(&VIRTUAL, ChannelRule::Highest);
    hold(&mut engine, Other::GroupFader, 20.0);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut seen = Vec::new();
    // The second clip replaces the first, which is launched again while the
    // stop still fades.
    engine.launch_clip("Wash", "Look", at(0)).unwrap();
    seen.extend(samples(&mut engine, at(0)));
    engine.launch_clip("Wash", "Low", at(3000)).unwrap();
    seen.extend(samples(&mut engine, at(3000)));
    engine.stop_column("Wash", at(6000)).unwrap();
    seen.extend((0..10).map(|i| light(&mut engine, at(6000 + 100 * i))));
    engine.launch_clip("Wash", "Look", at(7000)).unwrap();
    seen.extend(samples(&mut engine, at(7000)));
    engine.stop_column("Wash", at(10_000)).unwrap();

    assert_fade(
        &samples(&mut engine, at(10_000)),
        40.0,
        20.0,
        "the last stop",
    );
    assert!(
        seen.iter().all(|l| (19.0..=41.0).contains(l)),
        "between 20 % and 40 % all the time: {seen:.0?}"
    );
    assert_eq!(sources(&engine, ids[0]), 1);
    assert_eq!(stored_now(&mut engine), Vec::<f32>::new());
}

// --- A scene that is recalled ---

// @req US-897, FR-1605, FR-1607, FR-013
#[test]
fn a_recall_fades_from_the_light_another_source_gives() {
    for (_, other, rule) in cases([End::Stop]) {
        let what = format!("{other:?}, {rule:?}");
        let (mut engine, _) = wash(&VIRTUAL, rule);
        hold(&mut engine, other, 20.0);
        let start = Instant::now();
        assert!((light(&mut engine, start) - 20.0).abs() <= 1.0, "{what}");

        engine.recall_scene("Look", start).unwrap();

        assert_fade(&samples(&mut engine, start), 20.0, 40.0, &what);
    }
}

// @req US-897, FR-1605, FR-1607, FR-443
#[test]
fn a_launched_clip_fades_from_the_light_another_source_gives() {
    for (_, other, rule) in cases([End::Stop]) {
        let what = format!("{other:?}, {rule:?}");
        let (mut engine, _) = wash(&VIRTUAL, rule);
        hold(&mut engine, other, 20.0);
        let start = Instant::now();

        engine.launch_clip("Wash", "Look", start).unwrap();

        assert_fade(&samples(&mut engine, start), 20.0, 40.0, &what);
    }
}

// @req US-897, FR-1605, FR-1607
#[test]
fn a_recall_below_the_other_source_follows_the_mix_rule() {
    for (rule, to) in [(ChannelRule::Highest, 60.0), (ChannelRule::Latest, 40.0)] {
        let (mut engine, _) = wash(&VIRTUAL, rule);
        hold(&mut engine, Other::GroupFader, 60.0);
        let start = Instant::now();

        engine.recall_scene("Look", start).unwrap();

        let seen = samples(&mut engine, start);
        assert_fade(&seen, 60.0, to, &format!("{rule:?}"));
        assert!(seen.iter().all(|&l| l <= 61.0), "{rule:?}: {seen:.0?}");
    }
}

// @req US-897, FR-1605, FR-112
#[test]
fn a_fixture_that_another_source_keeps_dark_takes_the_colour_at_once() {
    for channels in [&VIRTUAL[..], &REAL] {
        let (mut engine, ids) = wash(channels, ChannelRule::Highest);
        engine.set(&ids, Red, Percent(0.0));
        engine.set(&ids, Blue, Percent(100.0));
        hold(&mut engine, Other::GroupFader, 0.0);
        let start = Instant::now();
        assert_eq!(light(&mut engine, start), 0.0, "dark");

        engine.recall_scene("Look", start).unwrap();

        let blue = channels.iter().position(|&a| a == Blue).unwrap();
        let red = channels.iter().position(|&a| a == Red).unwrap();
        // "Look" stores red and no blue, so blue stays; red has its value as
        // soon as the light rises, in step with blue.
        for ms in (0..=2000).step_by(100) {
            let now = start + Duration::from_millis(ms);
            engine.tick(now);
            let frame = engine.frame_at(now);
            let data = frame.universe(1);
            assert!(
                data[red].abs_diff(data[blue]) <= 1,
                "{channels:?} at {ms} ms: red {}, blue {}",
                data[red],
                data[blue]
            );
        }
    }
}

// --- A crossfader ---

/// The light while a crossfader moves to "Look" in 20 steps.
fn crossfaded(engine: &mut Engine) -> Vec<f32> {
    let start = Instant::now();
    engine.set_next_scene(1, Some("Look"), start).unwrap();
    let mut seen = vec![light(engine, start)];
    for i in 0..=20u16 {
        let now = start + Duration::from_millis(100 * u64::from(i + 1));
        // The first step is a small move, the last one the end.
        let position = if i == 0 { 1.0 } else { f32::from(i) * 5.0 };
        engine.move_crossfader(1, Percent(position), now).unwrap();
        seen.push(light(engine, now));
    }
    let after = start + Duration::from_secs(3);
    seen.extend((0..5).map(|i| light(engine, after + Duration::from_millis(100 * i))));
    seen
}

// @req US-897, FR-1605, FR-1607, FR-116
#[test]
fn a_crossfader_moves_from_the_light_another_source_gives() {
    for (_, other, rule) in cases([End::Stop]) {
        let (mut engine, _) = wash(&VIRTUAL, rule);
        hold(&mut engine, other, 20.0);

        let seen = crossfaded(&mut engine);

        assert_fade(&seen, 20.0, 40.0, &format!("{other:?}, {rule:?}"));
    }
}

// @req US-897, FR-1605, FR-1607, FR-013, FR-116
#[test]
fn a_fade_without_another_source_starts_at_full() {
    for rule in RULES {
        let (mut engine, _) = wash(&VIRTUAL, rule);
        let start = Instant::now();
        engine.recall_scene("Look", start).unwrap();
        let seen = samples(&mut engine, start);
        assert_points(&seen, [100.0, 85.0, 70.0, 55.0, 40.0, 40.0], "a recall");

        let (mut engine, _) = wash(&VIRTUAL, rule);
        let seen = crossfaded(&mut engine);
        assert_fade(&seen, 100.0, 40.0, "a crossfader");
    }
}

// --- A Live fader that was never moved ---

/// Whether the scene holds the fader "Dim" as not set, and no level for it.
fn holds_as_not_set(scene: &Scene) -> bool {
    let json = serde_json::to_value(scene).unwrap();
    json["unset_controls"] == serde_json::json!(["Dim"]) && !scene.controls.contains_key("Dim")
}

// @req US-897, FR-1633, FR-1605, FR-1120
#[test]
fn a_scene_stores_a_fader_that_was_never_moved_as_not_set() {
    for to_fixture in [false, true] {
        let (mut engine, ids) = wash(&VIRTUAL, ChannelRule::Highest);
        let target = if to_fixture {
            Link::Fixture { fixture: ids[0] }
        } else {
            group()
        };
        let what = format!("{target:?}");
        engine.set_layout(dim(target)).unwrap();
        let now = Instant::now();
        let scene = engine.save_scene_as_new(now).unwrap();
        engine.save_state(now);
        let found = engine.scenes().iter().find(|s| s.name == scene).unwrap();
        assert!(holds_as_not_set(found), "{what}: {found:?}");

        engine.set_control_level("Dim", 60.0);
        assert!((light(&mut engine, now) - 60.0).abs() <= 1.0, "{what}");
        engine.set_scene_fade(&scene, Duration::ZERO).unwrap();
        engine.recall_scene(&scene, now).unwrap();
        assert_eq!(engine.control_level("Dim"), None, "{what}");
        let lit = light(&mut engine, now);
        assert!((lit - 100.0).abs() <= 1.0, "{what}, recalled: {lit}");

        engine.set_control_level("Dim", 60.0);
        engine.recall_state(now);
        let lit = light(&mut engine, now);
        assert!((lit - 100.0).abs() <= 1.0, "{what}, the state slot: {lit}");
        assert_eq!(engine.control_level("Dim"), None, "{what}, the slot");
    }
}

// @req US-897, FR-1633, FR-1605, FR-1126
#[test]
fn the_default_scene_takes_a_new_fader_as_not_set() {
    let (mut engine, ids) = wash(&VIRTUAL, ChannelRule::Highest);
    let mut scenes = engine.scenes().to_vec();
    scenes.push(Scene {
        name: "Default".into(),
        looks: ids,
        ..Scene::default()
    });
    engine.restore_scenes(scenes);

    engine.set_layout(dim(group())).unwrap();

    let default = engine.scenes().iter().find(|s| s.name == "Default");
    assert!(holds_as_not_set(default.unwrap()), "{default:?}");
}

/// "Look" holds the fader "Dim" at 40 % in place of values.
fn holds_the_fader(engine: &mut Engine) {
    let mut scene = engine.scenes()[0].clone();
    scene.values.clear();
    scene.looks.clear();
    scene.controls.insert("Dim".into(), 40.0);
    engine.restore_scenes(vec![scene]);
}

// @req US-897, FR-1605, FR-1122, FR-1145
#[test]
fn a_fader_that_was_never_moved_fades_from_full() {
    let (mut engine, _) = wash(&VIRTUAL, ChannelRule::Highest);
    engine.set_layout(dim(group())).unwrap();
    holds_the_fader(&mut engine);
    let start = Instant::now();
    engine.recall_scene("Look", start).unwrap();
    let seen = samples(&mut engine, start);
    assert_points(&seen, [100.0, 85.0, 70.0, 55.0, 40.0, 40.0], "a recall");
    assert_fade(&seen, 100.0, 40.0, "a recall");

    let (mut engine, _) = wash(&VIRTUAL, ChannelRule::Highest);
    engine.set_layout(dim(group())).unwrap();
    holds_the_fader(&mut engine);
    let seen = crossfaded(&mut engine);
    assert_fade(&seen, 100.0, 40.0, "a crossfader");
}

// @req US-897, FR-1605, FR-1602
#[test]
fn a_fader_that_was_never_moved_is_a_master_at_full() {
    let (mut engine, ids) = wash(&VIRTUAL, ChannelRule::Highest);
    engine
        .set_layout(dim(Link::Fixture { fixture: ids[0] }))
        .unwrap();

    // It is a source of the first par and a master of the second.
    let target = MasterTarget::Fixture { fixture: ids[1] };
    engine.add_master(control_master("Dim", target)).unwrap();

    let red = engine.frame_at(Instant::now()).universe(1)[3];
    assert_eq!(red, 255, "the second par is not dark");
}

// --- Freeze and another project ---

// @req US-897, FR-1605, FR-1608
#[test]
fn another_project_reports_its_own_virtual_intensity_while_frozen() {
    let (mut engine, ids) = wash(&VIRTUAL, ChannelRule::Highest);
    engine.set_by_hand(&ids, Intensity, Percent(40.0));
    let now = Instant::now();
    engine.set_freeze(true, now);
    let (other, _) = wash(&VIRTUAL, ChannelRule::Highest);
    let project = Project {
        fixtures: other.fixtures().to_vec(),
        fixture_types: engine.fixture_types().to_vec(),
        ..Project::new_show("Other")
    };
    assert_eq!(project.fixtures[0].id, ids[0], "the same ID");

    engine.load_project(&project, now, Duration::ZERO).unwrap();

    let query = FlowQuery::Fixtures {
        fixtures: vec![ids[0]],
    };
    let report = serde_json::to_value(engine.flow(&query, now)).unwrap();
    let channels = report["fixtures"][0]["channels"].as_array().unwrap();
    let found = channels
        .iter()
        .find(|c| c["attribute"] == "Intensity")
        .unwrap();
    assert_eq!(found["virtual_output"], 100.0, "nothing sends to it");
}

// --- The same steps with a real Intensity stay as they are ---

// @req US-897, FR-1607, FR-013, FR-116, FR-459
#[test]
fn a_real_intensity_fades_from_and_to_its_neutral_zero() {
    let up = |rule| match rule {
        ChannelRule::Highest => [20.0, 20.0, 20.0, 30.0, 40.0, 40.0],
        _ => [0.0, 10.0, 20.0, 30.0, 40.0, 40.0],
    };
    let down = |rule| match rule {
        ChannelRule::Highest => [40.0, 30.0, 20.0, 20.0, 20.0, 20.0],
        _ => [40.0, 30.0, 20.0, 10.0, 0.0, 0.0],
    };
    for (how, other, rule) in cases(ENDS) {
        let what = format!("{how:?}, {other:?}, {rule:?}");
        let (mut engine, _) = wash(&REAL, rule);
        hold(&mut engine, other, 20.0);
        let start = Instant::now();
        engine.recall_scene("Look", start).unwrap();
        assert_points(&samples(&mut engine, start), up(rule), &what);

        let (mut engine, _) = wash(&REAL, rule);
        hold(&mut engine, other, 20.0);
        engine.launch_clip("Wash", "Look", start).unwrap();
        assert_points(&samples(&mut engine, start), up(rule), &what);
        let stop = start + Duration::from_secs(3);
        end(&mut engine, how, stop);
        assert_points(&samples(&mut engine, stop), down(rule), &what);

        let (mut engine, _) = wash(&REAL, rule);
        hold(&mut engine, other, 20.0);
        let seen = crossfaded(&mut engine);
        // The place of a position in the samples: 25 %, 50 %, 75 %, 100 %.
        let found = [6, 11, 16, 21].map(|i| seen[i]);
        for (found, expected) in found.iter().zip(&up(rule)[1..5]) {
            assert!((found - expected).abs() <= 1.0, "{what}: {seen:.0?}");
        }
    }
}

// @req US-897, FR-1607, FR-1120, FR-1122
#[test]
fn a_fader_of_a_real_intensity_that_was_never_moved_stands_at_zero() {
    let (mut engine, _) = wash(&REAL, ChannelRule::Highest);
    engine.set_layout(dim(group())).unwrap();
    let scene = engine.save_scene_as_new(Instant::now()).unwrap();
    let found = engine.scenes().iter().find(|s| s.name == scene).unwrap();
    assert_eq!(found.controls.get("Dim"), Some(&0.0));

    holds_the_fader(&mut engine);
    let start = Instant::now();
    engine.recall_scene("Look", start).unwrap();

    let seen = samples(&mut engine, start);
    assert_points(&seen, [0.0, 10.0, 20.0, 30.0, 40.0, 40.0], "a recall");
}

/// Each way to end a clip with each other source and mix rule.
fn cases<const N: usize>(ends: [End; N]) -> Vec<(End, Other, ChannelRule)> {
    let mut found = Vec::new();
    for how in ends {
        for other in OTHERS {
            found.extend(RULES.map(|rule| (how, other, rule)));
        }
    }
    found
}
