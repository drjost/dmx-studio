// Mute and solo of groups, fixtures and controls (US-116, US-117, US-889;
// ADR-0060).
use crate::common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{fixture_type, temp_path};
use dmx_studio::engine::{
    self, Attribute, Command, Engine, FixtureId, FlashTarget, MuteSolo, MuteTarget, Percent,
    Running, State,
};
use dmx_studio::output::Output;
use dmx_studio::projects::Project;
use dmx_studio::store::{ProjectStore, Saver};

/// Two pars with intensity and red at 1 and 3 in the group "Front", two at 5
/// and 7 in "Back", and an RGB batten without intensity at 9 in "Back"; the
/// scene "Look" stores every par at 80 % intensity and 30 % red and the
/// batten at 80 % red, and is recalled.
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let batten = fixture_type(
        "Batten",
        &[Attribute::Red, Attribute::Green, Attribute::Blue],
    );
    let mut ids: Vec<FixtureId> = (0..4u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Par {}", i + 1), &par, "Standard", 1, 1 + i * 2)
                .unwrap()
        })
        .collect();
    ids.push(
        engine
            .add_fixture("Batten", &batten, "Standard", 1, 9)
            .unwrap(),
    );
    engine.save_group("Front", &ids[..2]).unwrap();
    engine.save_group("Back", &ids[2..]).unwrap();
    engine.set(&ids[..4], Attribute::Intensity, Percent(80.0));
    engine.set(&ids[..4], Attribute::Red, Percent(30.0));
    engine.set(&ids[4..], Attribute::Red, Percent(80.0));
    engine.save_scene("Look", &ids, Duration::ZERO).unwrap();
    engine.recall_scene("Look", Instant::now()).unwrap();
    (engine, ids)
}

fn output(engine: &Engine, channel: usize) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[channel - 1]
}

fn dmx(level: f32) -> u8 {
    Percent(level).to_dmx()
}

fn group(name: &str) -> MuteTarget {
    MuteTarget::Group { name: name.into() }
}

// @req US-116, FR-366, FR-369
#[test]
fn a_muted_group_gives_no_light_and_keeps_its_programming() {
    let (mut engine, ids) = rig();

    engine.set_mute(group("Front"), true);

    assert_eq!(output(&engine, 1), 0, "intensity of Par 1");
    assert_eq!(output(&engine, 3), 0, "intensity of Par 2");
    assert_eq!(output(&engine, 2), dmx(30.0), "red stays");
    assert_eq!(output(&engine, 5), dmx(80.0), "Back unchanged");
    engine.set(&ids[..1], Attribute::Intensity, Percent(90.0));
    engine.set_mute(group("Front"), false);
    assert_eq!(output(&engine, 1), dmx(90.0), "what the sources give now");
    assert_eq!(output(&engine, 3), dmx(80.0));
}

// @req US-116, FR-366
#[test]
fn a_muted_fixture_without_intensity_outputs_zero_colour() {
    let (mut engine, ids) = rig();

    engine.set_mute(MuteTarget::Fixture { id: ids[4] }, true);

    assert_eq!(output(&engine, 9), 0, "red of the batten");
    assert_eq!(output(&engine, 5), dmx(80.0), "Par 3 in the same group");
}

// @req US-116, FR-367
#[test]
fn solo_darkens_every_fixture_that_is_not_soloed() {
    let (mut engine, ids) = rig();

    engine.set_solo(group("Front"), true);
    engine.set_solo(MuteTarget::Fixture { id: ids[2] }, true);

    assert_eq!(output(&engine, 1), dmx(80.0), "in the soloed group");
    assert_eq!(output(&engine, 5), dmx(80.0), "soloed itself");
    assert_eq!(output(&engine, 7), 0, "not soloed");
    assert_eq!(output(&engine, 9), 0, "batten not soloed");
    assert_eq!(output(&engine, 8), dmx(30.0), "red of a dark par stays");
    engine.set_solo(group("Front"), false);
    engine.set_solo(MuteTarget::Fixture { id: ids[2] }, false);
    assert_eq!(output(&engine, 7), dmx(80.0), "last solo ended");
}

// @req US-116, FR-368
#[test]
fn mute_wins_over_solo() {
    let (mut engine, ids) = rig();

    engine.set_solo(group("Front"), true);
    engine.set_mute(MuteTarget::Fixture { id: ids[0] }, true);

    assert_eq!(output(&engine, 1), 0);
    assert_eq!(output(&engine, 3), dmx(80.0));
}

// @req US-116, FR-370
#[test]
fn the_mute_and_solo_settings_are_published() {
    let (mut engine, ids) = rig();

    engine.set_mute(group("Back"), true);
    engine.set_solo(MuteTarget::Fixture { id: ids[0] }, true);

    assert_eq!(
        engine.mute_solo(),
        MuteSolo {
            muted: vec![group("Back")],
            soloed: vec![MuteTarget::Fixture { id: ids[0] }],
        }
    );
}

// @req US-117, FR-537
#[test]
fn a_held_flash_does_not_light_a_muted_fixture() {
    let (mut engine, ids) = rig();
    engine.set_mute(MuteTarget::Fixture { id: ids[0] }, true);

    engine
        .press_flash(
            1,
            FlashTarget::Fixtures {
                fixtures: ids[..2].to_vec(),
            },
        )
        .unwrap();

    assert_eq!(output(&engine, 1), 0, "muted");
    assert_eq!(output(&engine, 3), 255, "flashed");
}

// @req US-117, FR-538
#[test]
fn locate_lights_a_muted_or_not_soloed_fixture() {
    let (mut engine, ids) = rig();
    engine.set_mute(MuteTarget::Fixture { id: ids[0] }, true);
    engine.set_solo(MuteTarget::Fixture { id: ids[1] }, true);

    engine.locate(&[ids[0], ids[2]]);

    assert_eq!(output(&engine, 1), 255, "muted, located");
    assert_eq!(output(&engine, 5), 255, "not soloed, located");
    assert_eq!(output(&engine, 7), 0, "not soloed");
}

// @req US-117, FR-539
#[test]
fn freeze_holds_the_output_when_mute_or_solo_change() {
    let (mut engine, ids) = rig();
    engine.set_freeze(true, Instant::now());

    engine.set_mute(group("Front"), true);
    engine.set_solo(MuteTarget::Fixture { id: ids[2] }, true);

    assert_eq!(output(&engine, 1), dmx(80.0));
    assert_eq!(output(&engine, 7), dmx(80.0));
    engine.set_freeze(false, Instant::now());
    assert_eq!(output(&engine, 1), 0);
    assert_eq!(output(&engine, 7), 0);
}

/// Intensity and red of the four pars and red of the batten.
fn lights(engine: &Engine) -> [u8; 9] {
    [1, 2, 3, 4, 5, 6, 7, 8, 9].map(|channel| output(engine, channel))
}

// @req US-116, FR-1609
#[test]
fn a_soloed_group_without_fixtures_has_no_effect() {
    let (mut engine, _) = rig();
    engine.set_group_fixtures("Front", &[]).unwrap();
    let without_solo = lights(&engine);

    engine.set_solo(group("Front"), true);

    assert_eq!(lights(&engine), without_solo);
}

// @req US-116, FR-1609
#[test]
fn a_soloed_group_whose_last_fixture_moved_out_has_no_effect() {
    let (mut engine, ids) = rig();
    engine.set_solo(group("Front"), true);
    engine.set_group_fixtures("Back", &ids).unwrap();

    assert_eq!(output(&engine, 1), dmx(80.0), "Par 1, moved out of Front");
    assert_eq!(output(&engine, 5), dmx(80.0), "Par 3");
    assert_eq!(output(&engine, 9), dmx(80.0), "batten without intensity");
}

// @req US-116, FR-1609, FR-367
#[test]
fn a_soloed_empty_group_changes_nothing_beside_another_solo() {
    let (mut engine, ids) = rig();
    engine.set_group_fixtures("Front", &[]).unwrap();
    for other in [MuteTarget::Fixture { id: ids[2] }, group("Back")] {
        engine.set_solo(other.clone(), true);
        let alone = lights(&engine);

        engine.set_solo(group("Front"), true);

        assert_eq!(lights(&engine), alone, "beside {other:?}");
        assert_eq!(output(&engine, 1), 0, "Par 1 is not soloed");
        engine.set_solo(group("Front"), false);
        engine.set_solo(other, false);
    }
}

// @req US-116, FR-1609
#[test]
fn the_solo_of_an_empty_group_stays_and_works_once_a_fixture_joins() {
    let (mut engine, ids) = rig();
    engine.set_group_fixtures("Front", &[]).unwrap();
    engine.set_solo(group("Front"), true);
    assert_eq!(output(&engine, 5), dmx(80.0), "no effect while empty");
    assert_eq!(engine.mute_solo().soloed, vec![group("Front")]);

    engine.set_group_fixtures("Front", &ids[..1]).unwrap();

    assert_eq!(output(&engine, 1), dmx(80.0), "joined the soloed group");
    assert_eq!(output(&engine, 5), 0, "not soloed");
}

/// Waits until the engine publishes a state that fulfils `check`.
fn published(running: &Running, check: impl Fn(&State) -> bool) -> Arc<State> {
    let state = running.handle().state();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let current = state.borrow().clone();
        if check(&current) {
            return current;
        }
        assert!(Instant::now() < deadline, "state not published in time");
        std::thread::sleep(Duration::from_millis(10));
    }
}

// @req US-117, FR-540
#[test]
fn mute_and_solo_are_kept_over_a_restart() {
    let path = temp_path("mute-solo").with_extension("db");
    let (engine, ids) = rig();
    let running = engine::spawn(engine, Output::new().unwrap());
    let saver = Saver::start(&path, running.handle().state()).unwrap();

    running.send(Command::SetMute {
        target: group("Back"),
        on: true,
    });
    running.send(Command::SetSolo {
        target: MuteTarget::Fixture { id: ids[0] },
        on: true,
    });
    published(&running, |s| s.mute_solo.soloed.len() == 1);
    drop(saver);
    running.stop();

    let store = ProjectStore::open(&path).unwrap();
    let kept = store.mute_solo();
    assert_eq!(kept.muted, vec![group("Back")]);
    assert_eq!(kept.soloed, vec![MuteTarget::Fixture { id: ids[0] }]);
    let (mut restarted, _) = rig();
    restarted.restore_mute_solo(kept);
    assert_eq!(output(&restarted, 5), 0, "Back muted after the restart");
    assert_eq!(
        output(&restarted, 3),
        0,
        "Par 2 not soloed after the restart"
    );
}

// @req US-117, FR-540
#[test]
fn opening_a_project_clears_mute_and_solo() {
    let (mut engine, ids) = rig();
    engine.set_mute(group("Back"), true);
    engine.set_solo(MuteTarget::Fixture { id: ids[0] }, true);
    let project = Project {
        name: "Other".into(),
        ..Project::default()
    };

    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    assert_eq!(engine.mute_solo(), MuteSolo::default());
}

// @req US-117, FR-540
#[test]
fn scenes_do_not_store_mute_and_solo() {
    let (mut engine, ids) = rig();
    engine.set_mute(group("Front"), true);

    engine.save_scene("Muted", &ids, Duration::ZERO).unwrap();

    let scene = engine.scenes().iter().find(|s| s.name == "Muted").unwrap();
    let level = scene
        .values
        .iter()
        .find(|v| v.fixture == ids[0] && v.attribute == Attribute::Intensity)
        .unwrap()
        .level;
    assert_eq!(level, 80.0);
}
