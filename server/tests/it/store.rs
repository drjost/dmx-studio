// Saved scenes survive a power cut (US-006, NFR-006).

use crate::common;

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Command, Engine, Percent};
use dmx_studio::output::Output;
use dmx_studio::store::{self, Saver};

/// A file name in the temporary folder that no other test uses.
fn show_file() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("dmx-studio-test-{}-{nanos}.db", std::process::id()))
}

// @req US-006, NFR-006
#[test]
fn a_scene_saved_more_than_a_second_ago_survives_a_power_cut() {
    let path = show_file();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine.add_fixture("D", &dimmer, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(80.0));
    let running = engine::spawn(engine, Output::new().unwrap());
    let saver = Saver::start(&path, running.handle().state()).expect("saver started");

    running.send(Command::SaveScene {
        name: "Ballad".into(),
        fixtures: vec![id],
        fade: Duration::ZERO,
    });
    std::thread::sleep(Duration::from_millis(1100));

    // A power cut: neither the saver nor the engine gets the chance to stop.
    std::mem::forget(saver);
    std::mem::forget(running);
    let saved = store::load(&path).expect("show file readable");
    let names: Vec<_> = saved.scenes.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["Ballad"]);
    assert_eq!(saved.scenes[0].values[0].level, 80.0);
}

// @req US-006, NFR-006
#[test]
fn saved_scenes_can_be_recalled_after_a_restart() {
    let path = show_file();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine.add_fixture("D", &dimmer, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(80.0));
    let running = engine::spawn(engine, Output::new().unwrap());
    let saver = Saver::start(&path, running.handle().state()).unwrap();
    running.send(Command::SaveScene {
        name: "Ballad".into(),
        fixtures: vec![id],
        fade: Duration::ZERO,
    });
    std::thread::sleep(Duration::from_millis(100));
    drop(saver);
    running.stop();

    let mut restarted = Engine::new();
    restarted
        .add_fixture("D", &dimmer, "Standard", 1, 1)
        .unwrap();
    restarted.restore_scenes(store::load(&path).unwrap().scenes);
    restarted
        .recall_scene("Ballad", std::time::Instant::now())
        .unwrap();

    assert_eq!(restarted.frame().universe(1)[0], 204);
}

// @req NFR-006
#[test]
fn a_missing_show_file_is_an_empty_show() {
    let saved = store::load(&show_file()).unwrap();

    assert!(saved.scenes.is_empty());
}
