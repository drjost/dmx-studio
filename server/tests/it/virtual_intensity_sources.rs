// Recalls that move several sources of one Intensity at once, and values of an
// Intensity that no longer know their scene (US-897, FR-1633, FR-1634).

use std::time::{Duration, Instant};

use crate::common::temp_path;
use crate::virtual_intensity_unset::{
    Lamp::{self, Par, Spot},
    Rig, WAYS, Way, assert_none_wrong, colours, dim, layout, ms, near, scene_of, wrong_fade,
};

use dmx_studio::engine::Attribute::Intensity;
use dmx_studio::engine::{self, ChannelRule, Percent, Scene};
use dmx_studio::output::Output;
use dmx_studio::startup;
use dmx_studio::store::{ProjectStore, Saver};
use serde_json::{Value, json};

const RULES: [ChannelRule; 6] = [
    ChannelRule::Top,
    ChannelRule::Latest,
    ChannelRule::Highest,
    ChannelRule::Lowest,
    ChannelRule::Add,
    ChannelRule::Average,
];

// --- Several sources that start or end in one recall ---

/// What a scene holds for the faders "Dim" and "Dim 2"; `None` is not set.
type Dims = (Option<f32>, Option<f32>);

/// A free par, a spot, and a par that a fader of its own holds.
const LAMPS: [Lamp; 3] = [Par(None), Spot, Par(Some(20.0))];

/// The lamps with two faders for the Intensity of all of them.
fn two_dims(lamps: &[Lamp], rule: ChannelRule) -> Rig {
    let mut rig = crate::virtual_intensity_unset::rig(lamps, rule);
    let mut second = dim("Dim 2");
    second.x = 8;
    let mut controls = vec![dim("Dim"), second];
    controls.extend_from_slice(&rig.own);
    rig.engine.set_layout(layout(controls)).unwrap();
    rig
}

fn dims_scene(name: &str, fade_ms: u32, dims: Dims) -> Value {
    let mut scene = json!({"name": name, "fade_ms": fade_ms, "values": []});
    let (mut controls, mut unset) = (json!({}), Vec::new());
    for (control, level) in [("Dim", dims.0), ("Dim 2", dims.1)] {
        match level {
            Some(level) => controls[control] = json!(level),
            None => unset.push(control),
        }
    }
    scene["controls"] = controls;
    if !unset.is_empty() {
        scene["unset_controls"] = json!(unset);
    }
    scene
}

/// The light of `lamp` with these faders; `None` where the rule asks for the
/// order of two sources.
fn mixed(lamp: Lamp, dims: Dims, rule: ChannelRule) -> Option<f32> {
    let own = if let Par(held) = lamp { held } else { None };
    let sources: Vec<f32> = [own, dims.0, dims.1].into_iter().flatten().collect();
    let sum: f32 = sources.iter().sum();
    match (sources.as_slice(), rule) {
        ([], _) => Some(lamp.rest()),
        (&[one], _) => Some(one),
        (_, ChannelRule::Highest) => sources.iter().copied().reduce(f32::max),
        (_, ChannelRule::Lowest) => sources.iter().copied().reduce(f32::min),
        (_, ChannelRule::Add) => Some(sum.min(100.0)),
        (_, ChannelRule::Average) => Some(sum / f32::from(u8::try_from(sources.len()).unwrap())),
        (_, ChannelRule::Top | ChannelRule::Latest) => None,
    }
}

/// Recalls `from` at once and lets `to` come in over 2 s; what is wrong with
/// the light on the way.
fn fault(rig: &mut Rig, way: Way, from: Scene, to: Scene) -> Option<String> {
    let (first, next) = (from.name.clone(), to.name.clone());
    rig.engine.restore_scenes(vec![from, to]);
    let start = Instant::now();
    rig.engine.recall_scene(&first, start).unwrap();
    let before = rig.lights(start + ms(500));
    let film = way.film(rig, &next, start + ms(1000));
    let after = rig.lights(start + ms(9000));
    wrong_fade(&film, &before, &after)
}

fn several_sources(way: Way, cases: &[(Dims, Dims)]) {
    let mut wrong = Vec::new();
    for &(from, to) in cases {
        for rule in RULES {
            let what = format!("{way:?}, {rule:?}, {from:?} to {to:?}");
            let mut rig = two_dims(&LAMPS, rule);
            let scenes = [
                scene_of(dims_scene("A", 0, from)),
                scene_of(dims_scene("B", 2000, to)),
            ];
            let [a, b] = scenes;
            let found = fault(&mut rig, way, a, b);
            wrong.extend(found.map(|w| format!("{what}: {w}")));
            let end = rig.lights(Instant::now() + ms(20_000));
            for (i, &lamp) in LAMPS.iter().enumerate() {
                if let Some(light) = mixed(lamp, to, rule)
                    && !near(end[i], light)
                {
                    wrong.push(format!("{what}: lamp {i} ends at {}, not {light}", end[i]));
                }
            }
        }
    }
    assert_none_wrong(&wrong);
}

/// One fader ends while the other starts.
const SWAPS: [(Dims, Dims); 5] = [
    ((Some(40.0), None), (None, Some(40.0))),
    ((Some(20.0), None), (None, Some(20.0))),
    ((Some(0.0), None), (None, Some(0.0))),
    ((Some(20.0), None), (None, Some(80.0))),
    ((None, Some(80.0)), (Some(20.0), None)),
];
/// Both faders start; the other way round they both end.
const STARTS: [(Dims, Dims); 4] = [
    ((None, None), (Some(100.0), Some(0.0))),
    ((None, None), (Some(0.0), Some(100.0))),
    ((None, None), (Some(20.0), Some(60.0))),
    ((None, None), (Some(40.0), Some(60.0))),
];

// @req US-897, FR-1634, FR-1122
#[test]
fn a_recall_that_ends_one_fader_and_starts_another_keeps_to_the_range() {
    several_sources(Way::Recall, &SWAPS);
}

// @req US-897, FR-1634, FR-1145
#[test]
fn a_crossfader_that_ends_one_fader_and_starts_another_keeps_to_the_range() {
    several_sources(Way::Crossfader, &SWAPS);
}

// @req US-897, FR-1634, FR-1122
#[test]
fn a_recall_that_starts_two_faders_keeps_to_the_range() {
    several_sources(Way::Recall, &STARTS);
}

// @req US-897, FR-1634, FR-1145
#[test]
fn a_crossfader_that_starts_two_faders_keeps_to_the_range() {
    several_sources(Way::Crossfader, &STARTS);
}

// @req US-897, FR-1633, FR-1634, FR-1122
#[test]
fn a_recall_that_ends_two_faders_keeps_to_the_range() {
    several_sources(Way::Recall, &STARTS.map(|(from, to)| (to, from)));
}

// @req US-897, FR-1633, FR-1634, FR-1145
#[test]
fn a_crossfader_that_ends_two_faders_keeps_to_the_range() {
    several_sources(Way::Crossfader, &STARTS.map(|(from, to)| (to, from)));
}

/// The pars go from an Intensity of the look to a fader, and back.
// @req US-897, FR-1633, FR-1634, FR-1122, FR-1145
#[test]
fn a_look_that_ends_while_a_fader_starts_keeps_to_the_range() {
    let lamps = [Par(None), Par(Some(20.0))];
    let mut wrong = Vec::new();
    for way in WAYS {
        for rule in RULES {
            for (look, fader) in [(40.0, 40.0), (20.0, 20.0), (0.0, 0.0), (20.0, 80.0)] {
                for back in [false, true] {
                    let mut rig = two_dims(&lamps, rule);
                    let ids = rig.ids.clone();
                    let values: Vec<Value> = ids
                        .iter()
                        .map(|id| json!({"fixture": id, "attribute": "Intensity", "level": look}))
                        .collect();
                    let times = if back { (2000, 0) } else { (0, 2000) };
                    let mut a = dims_scene("Look", times.0, (None, None));
                    a["values"] = json!(values);
                    let mut b = dims_scene("Fader", times.1, (None, Some(fader)));
                    b["looks"] = json!(ids);
                    let (a, b) = (scene_of(a), scene_of(b));
                    let (from, to) = if back { (b, a) } else { (a, b) };
                    let found = fault(&mut rig, way, from, to);
                    let what = format!("{way:?}, {rule:?}, look {look}, fader {fader}, {back}");
                    wrong.extend(found.map(|w| format!("{what}: {w}")));
                }
            }
        }
    }
    assert_none_wrong(&wrong);
}

// @req US-897, FR-1634, FR-1122
#[test]
fn a_recall_that_interrupts_such_a_fade_starts_at_the_light() {
    let mut wrong = Vec::new();
    let fades = [
        ((Some(20.0), None), (None, Some(80.0))),
        ((None, None), (Some(20.0), Some(60.0))),
    ];
    for (from, to) in fades {
        for then in [(None, None), (Some(20.0), None), (Some(10.0), Some(40.0))] {
            for rule in RULES {
                let mut rig = two_dims(&LAMPS, rule);
                rig.engine.restore_scenes(vec![
                    scene_of(dims_scene("A", 0, from)),
                    scene_of(dims_scene("B", 2000, to)),
                    scene_of(dims_scene("C", 2000, then)),
                ]);
                let start = Instant::now();
                rig.engine.recall_scene("A", start).unwrap();
                rig.engine.recall_scene("B", start + ms(500)).unwrap();
                rig.film(start + ms(500), start + ms(1500));
                let light = rig.lights(start + ms(1500));

                let film = rig.recalled("C", start + ms(1500));

                let end = rig.lights(start + ms(9000));
                let found = wrong_fade(&film, &light, &end);
                let what = format!("{rule:?}, {from:?} to {to:?}, then {then:?}");
                wrong.extend(found.map(|w| format!("{what}: {w}")));
            }
        }
    }
    assert_none_wrong(&wrong);
}

// --- Values that no longer know their scene ---

/// "Colour" takes the Intensity of the first par only: the spot has a dimmer
/// of its own, and the scene does not hold the other par (FR-1121).
fn assert_colour_ends(mut make: impl FnMut() -> (Rig, Instant)) {
    let mut wrong = Vec::new();
    for way in WAYS {
        let (mut rig, now) = make();
        let before = rig.lights(now);
        assert!(before.iter().all(|&l| near(l, 40.0)), "before: {before:?}");
        let film = way.film(&mut rig, "Colour", now);
        let found = wrong_fade(&film, &[40.0; 3], &[100.0, 40.0, 40.0]);
        wrong.extend(found.map(|w| format!("{way:?}: {w}")));
    }
    assert_none_wrong(&wrong);
}

fn intensities(rig: &Rig, name: &str, level: f32) -> Scene {
    let value = |id| json!({"fixture": id, "attribute": "Intensity", "level": level});
    let values: Vec<Value> = rig.ids.iter().map(value).collect();
    scene_of(json!({"name": name, "fade_ms": 0, "values": values}))
}

// @req US-897, FR-1633, FR-1634, FR-459
#[test]
fn a_look_without_an_intensity_ends_one_that_a_stopped_clip_gave_back() {
    assert_colour_ends(|| {
        let mut rig = colours(None);
        let mut scenes = rig.engine.scenes().to_vec();
        scenes.push(intensities(&rig, "Clip", 70.0));
        rig.engine.restore_scenes(scenes);
        let start = Instant::now();
        rig.engine.recall_scene("Dimmed", start).unwrap();
        rig.engine
            .launch_clip("All", "Clip", start + ms(100))
            .unwrap();
        rig.assert_lights(start + ms(200), &[70.0; 3], "the clip plays");
        rig.engine.stop_column("All", start + ms(300)).unwrap();
        (rig, start + ms(400))
    });
}

// @req US-897, FR-1633, FR-1634, FR-1408
#[test]
fn a_look_without_an_intensity_ends_one_of_the_state_slot() {
    assert_colour_ends(|| {
        let mut rig = colours(None);
        let start = Instant::now();
        rig.engine.recall_scene("Dimmed", start).unwrap();
        rig.engine.save_state(start);
        rig.engine.leave_scene();
        let ids = rig.ids.clone();
        rig.engine.set(&ids, Intensity, Percent(70.0));
        rig.engine.recall_state(start + ms(100));
        assert_eq!(rig.engine.current_scene(), None);
        (rig, start + ms(200))
    });
}

/// The show as the server starts with it after a stop.
fn restarted(rig: Rig) -> Rig {
    let Rig {
        engine,
        lamps,
        ids,
        addresses,
        own,
    } = rig;
    let path = temp_path("virtual-intensity-restart").with_extension("db");
    ProjectStore::open(&path).unwrap();
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();
    let saver = Saver::start(&path, state.clone()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !state.borrow().scenes.iter().any(|s| s.name == "Colour") {
        assert!(Instant::now() < deadline, "the show is not published");
        std::thread::sleep(ms(10));
    }
    drop(saver);
    running.stop();
    let store = ProjectStore::open(&path).unwrap();
    let engine = startup::restore(&store).unwrap().engine;
    Rig {
        engine,
        lamps,
        ids,
        addresses,
        own,
    }
}

/// The show after a restart, with all lamps at 40 % before it: by a scene or
/// by the fader "Dim".
fn dimmed_before_restart(by_fader: bool) -> Rig {
    let mut rig = colours(None);
    if by_fader {
        rig.engine.set_control_level("Dim", 40.0);
    } else {
        rig.engine.recall_scene("Dimmed", Instant::now()).unwrap();
    }
    restarted(rig)
}

// @req US-897, FR-1633, FR-1634
#[test]
fn a_look_without_an_intensity_ends_one_from_before_a_restart() {
    assert_colour_ends(|| (dimmed_before_restart(false), Instant::now()));
}

// @req US-897, FR-1633, FR-1634
#[test]
fn a_look_without_an_intensity_ends_what_a_fader_sent_before_a_restart() {
    assert_colour_ends(|| (dimmed_before_restart(true), Instant::now()));
}

// @req US-897, FR-1633, FR-1127
#[test]
fn a_scene_with_a_fader_not_set_ends_the_intensity_from_before_a_restart() {
    let mut wrong = Vec::new();
    for scene in ["Scene 1", "Default"] {
        for way in WAYS {
            // A show without a Default scene gets one when it is loaded, here
            // with the fader not set (FR-1126).
            let mut rig = restarted(colours(None));
            let now = Instant::now();
            let saved = rig.engine.save_scene_as_new(now).unwrap();
            assert_eq!(saved, "Scene 1");
            rig.engine.set_control_level("Dim", 40.0);
            let mut rig = restarted(rig);
            rig.assert_lights(now, &[40.0; 3], "after the restart");
            let scenes = rig.engine.scenes();
            let held = scenes.iter().find(|s| s.name == scene).unwrap();
            let held = serde_json::to_value(held).unwrap();
            assert_eq!(held["unset_controls"], json!(["Dim"]), "{scene}");

            way.film(&mut rig, scene, now);

            let lights = rig.lights(now + ms(20_000));
            let pars = [lights[0], lights[2]];
            if !pars.iter().all(|&l| near(l, 100.0)) {
                wrong.push(format!("{way:?}, {scene}: {pars:?}"));
            }
        }
    }
    assert_none_wrong(&wrong);
}

// --- What stays ---

// @req US-897, FR-1633, FR-1605
#[test]
fn an_intensity_held_by_hand_stays() {
    for way in WAYS {
        let mut rig = colours(None);
        let start = Instant::now();
        rig.engine.recall_scene("Dimmed", start).unwrap();
        let ids = rig.ids.clone();
        rig.engine.set_by_hand(&ids, Intensity, Percent(60.0));

        let film = way.film(&mut rig, "Colour", start + ms(100));

        assert_eq!(wrong_fade(&film, &[60.0; 3], &[60.0; 3]), None, "{way:?}");
    }
}

// @req US-897, FR-1633
#[test]
fn an_intensity_set_since_the_last_recall_stays() {
    for way in WAYS {
        for restart in [false, true] {
            let mut rig = if restart {
                dimmed_before_restart(false)
            } else {
                colours(None)
            };
            let start = Instant::now();
            if !restart {
                rig.engine.recall_scene("Dimmed", start).unwrap();
            }
            let ids = rig.ids.clone();
            rig.engine.set(&ids, Intensity, Percent(60.0));

            let film = way.film(&mut rig, "Colour", start + ms(100));

            let found = wrong_fade(&film, &[60.0; 3], &[60.0; 3]);
            assert_eq!(found, None, "{way:?}, after a restart: {restart}");
        }
    }
}
