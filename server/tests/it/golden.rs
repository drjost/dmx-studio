// The same output as before the engine change of performance part 1
// (ADR-0128, ADR-0129): a fixed time line with scenes, fades, effects,
// masters, flashes, blackout and freeze is played and every byte of every
// frame is compared with the frames recorded from main before the change.
//
// Record again, only when the output is meant to change:
//   DMX_GOLDEN=record cargo test --test it golden::

use crate::common;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::effects::{drives, group, on_group, sawtooth};
use common::fixture_type;
use dmx_studio::engine::{
    Attribute, ChannelRule, Engine, FixtureId, FlashTarget, Frame, Master, MasterInput,
    MasterTarget, MuteTarget, Percent, Processing, ResponseCurve,
};
use dmx_studio::projects;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/golden")
        .join(name)
}

/// Appends the universes of `frame`: their count, then number and values.
fn push(out: &mut Vec<u8>, frame: &Frame) {
    let universes = frame.universes();
    out.push(universes.len() as u8);
    for universe in universes {
        out.extend_from_slice(&universe.to_be_bytes());
        out.extend_from_slice(&frame.universe(universe));
    }
}

/// Splits a recording into the frames, each as number and values.
fn frames(mut bytes: &[u8]) -> Vec<Vec<(u16, Vec<u8>)>> {
    let mut frames = Vec::new();
    while let Some((&count, rest)) = bytes.split_first() {
        bytes = rest;
        let mut universes = Vec::new();
        for _ in 0..count {
            let number = u16::from_be_bytes([bytes[0], bytes[1]]);
            universes.push((number, bytes[2..514].to_vec()));
            bytes = &bytes[514..];
        }
        frames.push(universes);
    }
    frames
}

fn check(name: &str, played: &[u8]) {
    let path = data(name);
    if std::env::var("DMX_GOLDEN").is_ok_and(|v| v == "record") {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(played).unwrap();
        std::fs::write(&path, encoder.finish().unwrap()).unwrap();
        return;
    }
    let mut recorded = Vec::new();
    DeflateDecoder::new(&std::fs::read(&path).expect("the recording exists")[..])
        .read_to_end(&mut recorded)
        .unwrap();
    let (recorded, played) = (frames(&recorded), frames(played));
    assert_eq!(recorded.len(), played.len(), "number of frames");
    // The sine of another system's maths library may differ in the last
    // place, which can round a value the other way.
    let slack = u8::from(!cfg!(windows));
    for (i, (before, now)) in recorded.iter().zip(&played).enumerate() {
        let numbers = |f: &[(u16, Vec<u8>)]| f.iter().map(|u| u.0).collect::<Vec<_>>();
        assert_eq!(numbers(before), numbers(now), "universes of frame {i}");
        for ((universe, old), (_, new)) in before.iter().zip(now) {
            for (channel, (&a, &b)) in old.iter().zip(new).enumerate() {
                assert!(
                    a.abs_diff(b) <= slack,
                    "frame {i}, universe {universe}, channel {}: was {a}, is {b}",
                    channel + 1
                );
            }
        }
    }
}

/// Plays `count` frames at 40 per second; `script` acts before each frame.
fn play(
    engine: &mut Engine,
    base: Instant,
    count: u32,
    mut script: impl FnMut(&mut Engine, u32, Instant),
) -> Vec<u8> {
    let mut out = Vec::new();
    for i in 0..count {
        let now = base + Duration::from_millis(25) * i;
        script(engine, i, now);
        engine.tick(now);
        push(&mut out, &engine.frame_at(now));
    }
    out
}

// @req US-670, US-896, FR-1604
#[test]
fn the_demo_show_gives_the_recorded_frames() {
    let bytes = std::fs::read(data("demo-venue.dmxstudio.json")).unwrap();
    let project = projects::from_file(&bytes).unwrap();
    let base = Instant::now();
    let mut engine = Engine::new();
    engine.open_project(&project, base, Duration::ZERO).unwrap();
    engine.set_show_tempo(120.0, true, base);
    let members = |engine: &Engine, name: &str| -> Vec<FixtureId> {
        engine
            .groups()
            .iter()
            .find(|g| g.name == name)
            .expect("a group of the demo")
            .fixtures
            .clone()
    };
    let pars = members(&engine, "Front PARs");
    let wash = members(&engine, "Stage wash");

    let played = play(&mut engine, base, 2400, |e, i, now| match i {
        40 => e.recall_scene("Walk-in", now).unwrap(),
        200 => e.recall_scene("Warm stage", now).unwrap(),
        300 => e.launch_effect("PAR chase", now).unwrap(),
        400 => e.recall_scene("Blue mood", now).unwrap(),
        480 => e.set_from("Fader", &pars, Attribute::Intensity, Percent(60.0)),
        520 => e.set_by_hand(&wash, Attribute::Red, Percent(80.0)),
        560 => e.set_channel(1, 500, 200).unwrap(),
        600 => e.set_channel_from("Knob", 2, 40, 90).unwrap(),
        700 => e.recall_scene("Party", now).unwrap(),
        800 => e.set_speed_master(150.0, now),
        880 => e.set_grand_master(Percent(70.0)),
        920 => e.set_control_level("Movers", 40.0),
        960 => e.set_mute(
            MuteTarget::Group {
                name: "Back bars".into(),
            },
            true,
        ),
        1000 => e.set_solo(MuteTarget::Fixture { id: pars[0] }, true),
        1040 => e.set_solo(MuteTarget::Fixture { id: pars[0] }, false),
        1080 => e
            .press_flash(
                1,
                FlashTarget::Scene {
                    name: "Walk-in".into(),
                },
            )
            .unwrap(),
        1140 => e.release_flashes(1),
        1160 => e
            .press_flash(
                1,
                FlashTarget::Fixtures {
                    fixtures: wash.clone(),
                },
            )
            .unwrap(),
        1200 => e.release_flashes(1),
        1240 => e.set_blackout(true),
        1280 => e.set_blackout(false),
        1320 => e.set_freeze(true, now),
        1380 => e.recall_scene("Warm stage", now).unwrap(),
        1420 => e.set_freeze(false, now),
        1500 => e.set_next_scene(1, Some("Blue mood"), now).unwrap(),
        1520..1600 => e
            .move_crossfader(1, Percent((i - 1520) as f32 * 1.25), now)
            .unwrap(),
        1640 => e.release_by_hand(&wash),
        1680 => e.release_channel(1, 500).unwrap(),
        1720 => e.launch_effect("Mover circle", now).unwrap(),
        1900 => e.release_effect("PAR chase", now).unwrap(),
        2000 => e.recall_scene("Blackout", now).unwrap(),
        2200 => e.recall_scene("Default", now).unwrap(),
        _ => {}
    });

    check("demo-venue.frames", &played);
}

/// 128 fixtures on 2 universes in 8 groups with effects, group channels with
/// processing and channels with rules of their own.
fn rig(base: Instant) -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type(
        "Par",
        &[
            Attribute::Intensity,
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
            Attribute::Pan,
        ],
    );
    let mut ids = Vec::new();
    for universe in 1..=2u16 {
        for i in 0..64u16 {
            ids.push(
                engine
                    .add_fixture(
                        &format!("P{}", ids.len()),
                        &par,
                        "Standard",
                        universe,
                        1 + 5 * i,
                    )
                    .unwrap(),
            );
        }
    }
    engine.set_effect_definition(sawtooth("Ramp", 1.7)).unwrap();
    for (g, members) in ids.chunks(16).enumerate() {
        let name = format!("G{g}");
        engine.save_group(&name, members).unwrap();
        engine
            .set_processing(
                &name,
                "Green",
                Processing {
                    limit: 80.0,
                    curve: ResponseCurve::SCurve,
                    strength: 60.0,
                    smooth_ms: 700,
                },
            )
            .unwrap();
        let mut instance = on_group(&format!("I{g}"), "Ramp", &name, Attribute::Intensity);
        instance.targets = vec![group(&name)];
        instance.channels = drives(&[("Level", [Attribute::Intensity, Attribute::Red][g % 2])]);
        instance.fade_ms = 400;
        engine.set_effect_instance(instance).unwrap();
    }
    engine.create_group_channel("G1", "Dim").unwrap();
    engine
        .add_master(Master {
            input: MasterInput::GroupChannel {
                group: "G1".into(),
                channel: "Dim".into(),
            },
            target: MasterTarget::Group { group: "G1".into() },
            attribute: Attribute::Intensity,
        })
        .unwrap();
    let rules = [
        ChannelRule::Top,
        ChannelRule::Latest,
        ChannelRule::Highest,
        ChannelRule::Lowest,
        ChannelRule::Add,
        ChannelRule::Average,
    ];
    engine.set(&ids, Attribute::Blue, Percent(30.0));
    for (i, &id) in ids.iter().enumerate() {
        engine
            .set_channel_rule(id, Attribute::Red, Some(rules[i % rules.len()]))
            .unwrap();
        engine
            .set_channel_rule(id, Attribute::Intensity, Some(rules[(i / 6) % rules.len()]))
            .unwrap();
    }
    engine.set_show_tempo(128.0, true, base);
    (engine, ids)
}

// @req US-670
#[test]
fn a_rig_with_effects_groups_and_mix_rules_gives_the_recorded_frames() {
    let base = Instant::now();
    let (mut engine, ids) = rig(base);
    let played = play(&mut engine, base, 600, |e, i, now| match i {
        10 => {
            for g in 0..8 {
                e.start_effect(&format!("I{g}"), now).unwrap();
            }
        }
        40 => e.set_from("Fader", &ids, Attribute::Intensity, Percent(45.0)),
        60 => e.set_from("Knob", &ids[..64], Attribute::Red, Percent(55.0)),
        80 => {
            for g in 0..8 {
                e.send_group_channel("Green fader", &format!("G{g}"), "Green", Percent(90.0), now)
                    .unwrap();
            }
        }
        120 => e
            .set_group_channel_by_hand("G3", "Blue", Percent(75.0), now)
            .unwrap(),
        160 => e.set_by_hand(&ids[10..30], Attribute::Pan, Percent(33.0)),
        200 => e
            .save_scene("Look", &ids[..40], Duration::from_secs(3))
            .map(|_| ())
            .unwrap(),
        220 => e.set(&ids, Attribute::Blue, Percent(90.0)),
        260 => e.recall_scene("Look", now).unwrap(),
        300 => e
            .set_group_channel_by_hand("G1", "Dim", Percent(50.0), now)
            .unwrap(),
        340 => e.set_speed_master(40.0, now),
        380 => e.release_group_channel("G3", "Blue").unwrap(),
        420 => e.release_effect("I2", now).unwrap(),
        440 => e.set_freeze(true, now),
        470 => e.set_freeze(false, now),
        500 => e.release_by_hand(&ids[10..30]),
        _ => {}
    });

    check("rig.frames", &played);
}

/// 96 fixtures with red, green, blue and white and no intensity in 6 groups.
fn rgbw_rig(base: Instant) -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type(
        "RGBW",
        &[
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
            Attribute::White,
        ],
    );
    let ids: Vec<FixtureId> = (0..96u16)
        .map(|i| {
            engine
                .add_fixture(&format!("P{i}"), &par, "Standard", 1, 1 + 4 * i)
                .unwrap()
        })
        .collect();
    engine.set_effect_definition(sawtooth("Ramp", 1.3)).unwrap();
    for (g, members) in ids.chunks(16).enumerate() {
        let name = format!("G{g}");
        engine.save_group(&name, members).unwrap();
        let colour = [Attribute::Red, Attribute::White][g % 2];
        let mut instance = on_group(&format!("I{g}"), "Ramp", &name, colour);
        instance.fade_ms = 400;
        engine.set_effect_instance(instance).unwrap();
    }
    engine.create_group_channel("G1", "Dim").unwrap();
    engine
        .add_master(Master {
            input: MasterInput::GroupChannel {
                group: "G1".into(),
                channel: "Dim".into(),
            },
            target: MasterTarget::Group { group: "G1".into() },
            attribute: Attribute::Red,
        })
        .unwrap();
    engine.set_show_tempo(128.0, true, base);
    (engine, ids)
}

// Recorded before the virtual Intensity was built: as long as nothing sends
// to it, the light of RGB fixtures does not change (R-54). Nothing in this
// script may set Intensity; amber, lime and UV are left out, as the grand
// master did not reach them before (FR-1606).
// @req US-897, FR-1605, NFR-100
#[test]
fn a_rig_without_intensity_gives_the_recorded_frames() {
    let base = Instant::now();
    let (mut engine, ids) = rgbw_rig(base);
    let played = play(&mut engine, base, 700, |e, i, now| match i {
        5 => {
            e.set(&ids, Attribute::Red, Percent(81.0));
            e.set(&ids, Attribute::Blue, Percent(37.0));
            e.save_scene("Warm", &ids, Duration::from_secs(2)).unwrap();
            e.set(&ids, Attribute::Red, Percent(12.0));
            e.set(&ids, Attribute::Green, Percent(95.0));
            e.save_scene("Cold", &ids[..60], Duration::from_secs(1))
                .unwrap();
        }
        20 => e.recall_scene("Warm", now).unwrap(),
        60 => e.recall_scene("Cold", now).unwrap(),
        120 => {
            for g in 0..6 {
                e.start_effect(&format!("I{g}"), now).unwrap();
            }
        }
        160 => e.set_from("Fader", &ids[20..50], Attribute::White, Percent(63.0)),
        180 => e
            .set_group_channel_by_hand("G3", "Blue", Percent(75.0), now)
            .unwrap(),
        200 => e.set_grand_master(Percent(70.0)),
        230 => e
            .set_group_channel_by_hand("G1", "Dim", Percent(45.0), now)
            .unwrap(),
        260 => e.set_mute(MuteTarget::Group { name: "G2".into() }, true),
        290 => e.set_solo(MuteTarget::Fixture { id: ids[0] }, true),
        310 => e.set_solo(MuteTarget::Fixture { id: ids[0] }, false),
        320 => e.set_mute(MuteTarget::Group { name: "G2".into() }, false),
        340 => e
            .press_flash(
                1,
                FlashTarget::Scene {
                    name: "Warm".into(),
                },
            )
            .unwrap(),
        360 => e.release_flashes(1),
        380 => e
            .press_flash(
                1,
                FlashTarget::Fixtures {
                    fixtures: ids[..30].to_vec(),
                },
            )
            .unwrap(),
        400 => e.release_flashes(1),
        420 => e.set_blackout(true),
        435 => e.set_blackout(false),
        450 => e.set_freeze(true, now),
        470 => e.recall_scene("Warm", now).unwrap(),
        480 => e.set_freeze(false, now),
        520 => e.locate(&ids[5..9]),
        540 => e.locate(&[]),
        560 => e.set_by_hand(&ids[40..70], Attribute::Green, Percent(21.0)),
        600 => e.release_by_hand(&ids[40..70]),
        620 => e.release_effect("I2", now).unwrap(),
        650 => e.set_grand_master(Percent(100.0)),
        _ => {}
    });

    check("rgbw.frames", &played);
}
