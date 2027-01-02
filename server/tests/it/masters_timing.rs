// Time limits of commands and frames while masters are connected (US-894,
// US-895; NFR-001, NFR-058).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{
    Attribute, Engine, FixtureId, Master, MasterInput, MasterTarget, Percent,
};
use dmx_studio::layouts::{COLUMNS, Control, ControlKind, Layout, Page, ROWS};

const GROUPS: usize = 10;

fn group(g: usize) -> String {
    format!("Group {g}")
}

/// A master of the fader `n` on the intensity of the group `n` modulo 10.
fn master(n: usize) -> Master {
    Master {
        input: MasterInput::Control {
            control: format!("Master {n}"),
        },
        target: MasterTarget::Group {
            group: group(n % GROUPS),
        },
        attribute: Attribute::Intensity,
    }
}

/// `per_group` pars with intensity, red, green and blue in each of 10 groups,
/// 125 in a universe, and `faders` faders "Master n" at 50 % on two pages.
fn rig(per_group: usize, faders: usize) -> (Engine, Layout) {
    let mut engine = Engine::new();
    let par = fixture_type(
        "Par",
        &[
            Attribute::Intensity,
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
        ],
    );
    let ids: Vec<FixtureId> = (0..per_group * GROUPS)
        .map(|i| {
            engine
                .add_fixture(
                    &format!("Par {}", i + 1),
                    &par,
                    "Standard",
                    1 + (i / 125) as u16,
                    1 + 4 * (i % 125) as u16,
                )
                .unwrap()
        })
        .collect();
    for (g, fixtures) in ids.chunks(per_group).enumerate() {
        engine.save_group(&group(g), fixtures).unwrap();
    }
    let layout = Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: (0..faders.div_ceil(8))
            .map(|page| Page {
                columns: None,
                rows: None,
                name: format!("P{}", page + 1),
                controls: (page * 8..faders.min(page * 8 + 8))
                    .map(|n| {
                        let x = 1 + (n % 8) as u8;
                        Control::new(&format!("Master {n}"), ControlKind::Fader, x, 1, 1, 3)
                    })
                    .collect(),
                left_out: Vec::new(),
            })
            .collect(),
    };
    engine.set_layout(layout.clone()).unwrap();
    for n in 0..faders {
        engine.set_control_level(&format!("Master {n}"), 50.0);
    }
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    (engine, layout)
}

fn timed(work: impl FnOnce()) -> Duration {
    let start = Instant::now();
    work();
    start.elapsed()
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

/// The fastest of several additions of one more master, with `before` others.
fn add_time(before: usize) -> Duration {
    let (mut engine, _) = rig(10, 41);
    for n in 0..before {
        engine.add_master(master(n)).unwrap();
    }
    let now = Instant::now();
    engine.tick(now);
    (0..7)
        .map(|_| {
            // The tick is the step that resolves the masters.
            let time = timed(|| {
                engine.add_master(master(40)).unwrap();
                engine.tick(now);
            });
            engine.remove_master(&master(40)).unwrap();
            engine.tick(now);
            time
        })
        .min()
        .unwrap()
}

// A comparison on the same machine, so it holds in any build: the work that
// does not depend on the number of masters is done once, whatever their
// number. Done again for each master and fixture it takes some 40 times as
// long with 40 masters.
// @req US-894, FR-1597, NFR-001
#[test]
fn forty_masters_do_not_multiply_the_time_of_a_command() {
    add_time(0);
    let alone = add_time(0);
    let among_forty = add_time(40);

    println!("add_master: alone {alone:?}, with 40 others {among_forty:?}");
    assert!(
        among_forty < alone * 12,
        "add_master took {among_forty:?} with 40 masters, {alone:?} without"
    );
}

// @req US-894, US-895, FR-1597, FR-1599, NFR-001, NFR-058
#[test]
#[ignore = "real-time test: cargo test --release --test it masters_timing:: -- --ignored, on an idle CPU"]
fn commands_and_frames_of_500_fixtures_with_20_masters_keep_their_time() {
    let (mut engine, layout) = rig(50, 20);
    for n in 0..20 {
        engine.add_master(master(n)).unwrap();
    }
    let now = Instant::now();
    let mut over = Vec::new();
    let mut check = |what: &str, time: Duration, limit: Duration| {
        println!("{what}: {time:?} (limit {limit:?})");
        if time >= limit {
            over.push(format!("{what} {time:?}"));
        }
    };
    let period = Duration::from_millis(25);
    let recall = Duration::from_millis(100);

    let frames = (0..5)
        .map(|_| {
            timed(|| {
                for _ in 0..8 {
                    engine.tick(now);
                    assert_eq!(
                        engine.frame_at(now).universe(4)[0],
                        51,
                        "80 % at 50 % at 50 %"
                    );
                }
            }) / 8
        })
        .collect();
    check("frame", median(frames), Duration::from_micros(12_500));

    let mut moves = Vec::new();
    let mut releases = Vec::new();
    for _ in 0..3 {
        moves.push(timed(|| {
            engine
                .set_group_channel_by_hand(&group(0), "Red", Percent(50.0), now)
                .unwrap();
            engine.tick(now);
        }));
        releases.push(timed(|| {
            engine.release_group_channel(&group(0), "Red").unwrap();
            engine.tick(now);
        }));
    }
    check("first move of a group fader", median(moves), period);
    check("release of a group fader", median(releases), period);

    let adds = (0..3)
        .map(|_| {
            let extra = Master {
                attribute: Attribute::Red,
                ..master(0)
            };
            let time = timed(|| {
                engine.add_master(extra.clone()).unwrap();
                engine.tick(now);
            });
            engine.remove_master(&extra).unwrap();
            engine.tick(now);
            time
        })
        .collect();
    check("add_master", median(adds), period);

    let layouts = (0..3)
        .map(|_| {
            timed(|| {
                engine.set_layout(layout.clone()).unwrap();
                engine.tick(now);
            })
        })
        .collect();
    check("set_layout", median(layouts), recall);

    for g in 0..GROUPS {
        engine
            .set_group_channel_by_hand(&group(g), "Red", Percent(50.0), now)
            .unwrap();
    }
    let scene = engine.save_scene_as_new(now).unwrap();
    let recalls = (0..3)
        .map(|_| {
            for g in 0..GROUPS {
                engine.release_group_channel(&group(g), "Red").unwrap();
            }
            let time = timed(|| {
                engine.recall_scene(&scene, now).unwrap();
                engine.tick(now);
            });
            engine.tick(now + Duration::from_secs(60));
            assert_eq!(engine.group_channels_by_hand().len(), GROUPS);
            time
        })
        .collect();
    check(
        "recall that starts 10 group faders",
        median(recalls),
        recall,
    );

    assert!(over.is_empty(), "over the limit: {over:?}");
}
