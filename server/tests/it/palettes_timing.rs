// NFR-091: a cut of the master palette reaches every channel of 4 universes
// running effects with colour names in the next frame, and each universe is
// still sent 40 times per second with no gap longer than 50 ms. The
// measurement on a Raspberry Pi 4 is still to be done; this checks the build
// machine.

use crate::common;

use std::collections::HashMap;
use std::thread;
use std::time::{Duration, Instant};

use common::effects::*;
use common::{fixture_type, node, receive_art_dmx};
use dmx_studio::effects::{EffectTarget, StepKind};
use dmx_studio::engine::{
    self, Attribute, Command, Engine, PaletteChange, PaletteColour, Rgb, Step,
};
use dmx_studio::output::{Output, Route};

const UNIVERSES: u16 = 4;

/// 32 RGB pars on each of 4 universes with a colour list of "Accent", red in
/// the master palette "Warm" and blue in "Cold".
fn rig() -> Engine {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Red, Attribute::Green, Attribute::Blue]);
    let ids: Vec<_> = (0..32 * UNIVERSES)
        .map(|i| {
            engine
                .add_fixture(
                    &format!("P{i}"),
                    &par,
                    "Standard",
                    1 + i / 32,
                    1 + 3 * (i % 32),
                )
                .unwrap()
        })
        .collect();
    engine.save_group("Wash", &ids).unwrap();
    for (name, red, blue) in [("Warm", 100.0, 0.0), ("Cold", 0.0, 100.0)] {
        let accent = PaletteColour {
            name: "Accent".into(),
            colour: Rgb {
                red,
                green: 0.0,
                blue,
            },
        };
        engine.save_palette(name, &[accent]).unwrap();
    }
    let mut list = step(
        1,
        StepKind::ColourList,
        &[],
        &[add("R"), add("G"), add("B")],
    );
    list.colours = vec![Step::Name("Accent".into())];
    engine
        .set_effect_definition(definition("Glow", Vec::new(), vec![list], &["R", "G", "B"]))
        .unwrap();
    let mut instance = on_group("Glow", "Glow", "Wash", Attribute::Red);
    instance.outputs = [
        ("R", Attribute::Red),
        ("G", Attribute::Green),
        ("B", Attribute::Blue),
    ]
    .map(|(name, attribute)| (name.to_string(), EffectTarget::Attribute { attribute }))
    .into();
    engine.set_effect_instance(instance).unwrap();
    engine.start_effect("Glow", Instant::now()).unwrap();
    engine
}

// @req US-620, NFR-091
#[test]
#[ignore = "real-time test: needs an idle CPU; run it with --ignored"]
fn a_cut_reaches_four_universes_in_the_next_frame() {
    let (socket, target) = node();
    let mut output = Output::new().unwrap();
    for universe in 1..=UNIVERSES {
        output.assign(
            universe,
            Route::ArtNet {
                target,
                port_address: universe - 1,
            },
        );
    }
    let running = engine::spawn(rig(), output);
    let receiver = thread::spawn(move || {
        let mut frames: HashMap<u16, Vec<(Instant, bool)>> = HashMap::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            if let Some((port_address, data)) = receive_art_dmx(&socket) {
                let blue = data[2] == 255 && data[95] == 255 && data[0] == 0;
                frames
                    .entry(port_address)
                    .or_default()
                    .push((Instant::now(), blue));
            }
        }
        frames
    });

    thread::sleep(Duration::from_secs(1));
    let sent = Instant::now();
    running.send(Command::SwitchMasterPalette {
        palette: "Cold".into(),
        change: Some(PaletteChange {
            fade: false,
            fade_ms: 2000,
        }),
    });
    let frames = receiver.join().unwrap();
    running.stop();

    for port_address in 0..UNIVERSES {
        let seen = &frames[&port_address];
        let first = seen.iter().find(|(_, blue)| *blue).expect("switched").0;
        let delay = first.saturating_duration_since(sent);
        let gap = seen.windows(2).map(|w| w[1].0 - w[0].0).max().unwrap();
        println!("universe {port_address}: {delay:?}, longest gap {gap:?}");
        assert!(delay <= Duration::from_millis(50), "{delay:?}");
        assert!(gap <= Duration::from_millis(50), "{gap:?}");
        assert!(seen.len() >= 110, "{} frames", seen.len());
    }
}
