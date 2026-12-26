// Accents with flash buttons (US-091).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Engine, FixtureId, FlashTarget, Percent};
use dmx_studio::output::Output;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

/// Two front pars with intensity, red and white at addresses 1 and 4 and a
/// back par at address 7. "Warm wash" holds all three at 60 % intensity,
/// 80 % red and no white and is active; "Strobe white" holds the front pars
/// at full intensity, no red and full white; "Dark front" holds the front
/// pars at 0 % intensity.
fn show() -> (Engine, Vec<FixtureId>, FixtureId) {
    let mut engine = Engine::new();
    let par = fixture_type(
        "Par",
        &[Attribute::Intensity, Attribute::Red, Attribute::White],
    );
    let front: Vec<FixtureId> = (0..2u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Front {}", i + 1), &par, "Standard", 1, 1 + i * 3)
                .unwrap()
        })
        .collect();
    let back = engine.add_fixture("Back", &par, "Standard", 1, 7).unwrap();
    let all = [front[0], front[1], back];
    engine.set(&front, Attribute::Intensity, Percent(100.0));
    engine.set(&front, Attribute::White, Percent(100.0));
    engine
        .save_scene("Strobe white", &front, Duration::ZERO)
        .unwrap();
    engine.set(&front, Attribute::Intensity, Percent(0.0));
    engine
        .save_scene("Dark front", &front, Duration::ZERO)
        .unwrap();
    engine.set(&all, Attribute::Intensity, Percent(60.0));
    engine.set(&all, Attribute::Red, Percent(80.0));
    engine.set(&all, Attribute::White, Percent(0.0));
    engine
        .save_scene("Warm wash", &all, Duration::ZERO)
        .unwrap();
    engine.recall_scene("Warm wash", Instant::now()).unwrap();
    (engine, front, back)
}

/// Intensity, red and white of the fixture at `address`.
fn par(engine: &Engine, address: usize) -> [u8; 3] {
    par_at(engine, address, Instant::now())
}

fn par_at(engine: &Engine, address: usize, at: Instant) -> [u8; 3] {
    let data = engine.frame_at(at).universe(1);
    [data[address - 1], data[address], data[address + 1]]
}

fn warm() -> [u8; 3] {
    [Percent(60.0).to_dmx(), Percent(80.0).to_dmx(), 0]
}

fn scene(name: &str) -> FlashTarget {
    FlashTarget::Scene { name: name.into() }
}

fn fixtures(ids: &[FixtureId]) -> FlashTarget {
    FlashTarget::Fixtures {
        fixtures: ids.to_vec(),
    }
}

// @req US-091, FR-206, FR-208
#[test]
fn a_held_scene_flash_outputs_the_stored_values_until_it_is_released() {
    let (mut engine, _, _) = show();

    engine.press_flash(1, scene("Strobe white")).unwrap();
    assert_eq!(par(&engine, 1), [255, 0, 255], "front 1 as stored");
    assert_eq!(par(&engine, 4), [255, 0, 255], "front 2 as stored");
    assert_eq!(par(&engine, 7), warm(), "back is not in the scene");
    engine.release_flash(1, &scene("Strobe white"));

    assert_eq!(par(&engine, 1), warm());
}

// @req US-091, FR-206, FR-208
#[test]
fn a_change_made_while_a_flash_is_held_shows_when_it_is_released() {
    let (mut engine, front, _) = show();
    engine.press_flash(1, scene("Strobe white")).unwrap();

    engine.set(&front, Attribute::Red, Percent(20.0));
    assert_eq!(par(&engine, 1), [255, 0, 255], "the flash wins");
    engine.release_flash(1, &scene("Strobe white"));

    assert_eq!(par(&engine, 1)[1], Percent(20.0).to_dmx());
}

// @req US-091, FR-206
#[test]
fn a_flash_of_a_missing_scene_is_refused_with_its_name() {
    let (mut engine, _, _) = show();

    let error = engine.press_flash(1, scene("No such scene")).unwrap_err();

    assert!(
        error.0.contains("No such scene"),
        "names the scene: {error}"
    );
    assert_eq!(par(&engine, 1), warm());
}

// @req US-091, FR-207, FR-208
#[test]
fn a_held_fixture_flash_outputs_full_intensity_and_keeps_the_other_attributes() {
    let (mut engine, front, _) = show();
    engine.set(&front, Attribute::Intensity, Percent(20.0));

    engine.press_flash(1, fixtures(&front)).unwrap();
    assert_eq!(par(&engine, 1), [255, Percent(80.0).to_dmx(), 0]);
    assert_eq!(par(&engine, 4), [255, Percent(80.0).to_dmx(), 0]);
    engine.release_flash(1, &fixtures(&front));

    assert_eq!(par(&engine, 1)[0], Percent(20.0).to_dmx());
}

// @req US-091, FR-208
#[test]
fn releasing_a_flash_shows_a_running_fade_at_its_current_state() {
    let (mut engine, front, _) = show();
    engine.set(&front, Attribute::Intensity, Percent(100.0));
    engine
        .save_scene("Bright", &front, Duration::from_secs(1))
        .unwrap();
    // Back to the 60 % of "Warm wash", so that "Bright" fades from there.
    engine.set(&front, Attribute::Intensity, Percent(60.0));
    let start = Instant::now();
    engine.recall_scene("Bright", start).unwrap();
    engine.press_flash(1, scene("Dark front")).unwrap();
    assert_eq!(par_at(&engine, 1, start)[0], 0, "dark while held");

    engine.release_flash(1, &scene("Dark front"));

    let half_way = par_at(&engine, 1, start + Duration::from_millis(500))[0];
    assert_eq!(
        half_way,
        Percent(80.0).to_dmx(),
        "half way from 60 % to 100 %"
    );
}

// @req US-091, FR-209
#[test]
fn of_two_held_flashes_the_one_pressed_last_wins() {
    let (mut engine, front, _) = show();

    engine.press_flash(1, fixtures(&front)).unwrap();
    assert_eq!(par(&engine, 1)[0], 255);
    engine.press_flash(1, scene("Dark front")).unwrap();
    assert_eq!(par(&engine, 1)[0], 0, "Dark front pressed last");
    engine.release_flash(1, &scene("Dark front"));

    assert_eq!(par(&engine, 1)[0], 255, "Front still held");
}

// @req US-091, FR-208, FR-210
#[test]
fn a_flash_held_on_two_devices_lasts_until_both_release_it() {
    let (mut engine, front, _) = show();
    engine.press_flash(1, fixtures(&front)).unwrap();
    engine.press_flash(2, fixtures(&front)).unwrap();

    engine.release_flash(1, &fixtures(&front));
    assert_eq!(par(&engine, 1)[0], 255, "still held on device 2");
    engine.release_flash(2, &fixtures(&front));

    assert_eq!(par(&engine, 1), warm());
}

// @req US-091, FR-211
#[test]
fn blackout_darkens_a_held_flash() {
    let (mut engine, front, _) = show();
    engine.press_flash(1, fixtures(&front)).unwrap();
    assert_eq!(par(&engine, 1)[0], 255);

    engine.set_blackout(true);
    assert_eq!(par(&engine, 1)[0], 0, "dark during blackout");
    engine.set_blackout(false);

    assert_eq!(par(&engine, 1)[0], 255, "still held after blackout");
}

// @req US-091, FR-212
#[test]
fn freeze_holds_the_output_while_a_flash_is_pressed() {
    let (mut engine, front, _) = show();
    engine.set_freeze(true, Instant::now());

    engine.press_flash(1, fixtures(&front)).unwrap();
    assert_eq!(par(&engine, 1), warm(), "held by freeze");
    engine.set_freeze(false, Instant::now());

    assert_eq!(par(&engine, 1)[0], 255, "the flash after freeze");
}

// @req US-091, FR-207
#[test]
fn a_fixture_flash_without_intensity_outputs_full_red_green_and_blue() {
    let mut engine = Engine::new();
    let led = fixture_type(
        "LED",
        &[
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
            Attribute::Zoom,
        ],
    );
    let id = engine.add_fixture("LED 1", &led, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Red, Percent(20.0));
    engine.set(&[id], Attribute::Zoom, Percent(40.0));

    engine.press_flash(1, fixtures(&[id])).unwrap();
    let data = engine.frame_at(Instant::now()).universe(1);
    assert_eq!(&data[..3], &[255, 255, 255], "full red, green and blue");
    assert_eq!(data[3], Percent(40.0).to_dmx(), "zoom unchanged");
    engine.release_flash(1, &fixtures(&[id]));

    let data = engine.frame_at(Instant::now()).universe(1);
    assert_eq!(&data[..3], &[Percent(20.0).to_dmx(), 0, 0]);
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(server: &WebServer) -> Socket {
    let url = format!("ws://{}/ws", server.local_addr());
    tokio_tungstenite::connect_async(url).await.unwrap().0
}

/// Waits for a state that fulfils `check`.
async fn state_where(socket: &mut Socket, check: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let message: Value = serde_json::from_str(&text).unwrap();
                if message["type"] == "State" && check(&message["state"]) {
                    return message["state"].clone();
                }
            }
        }
    })
    .await
    .expect("state in time")
}

/// The output value of channel 1 of universe 1 in a published state.
fn first_channel(state: &Value) -> Option<u64> {
    state["universes"]
        .as_array()?
        .iter()
        .find(|u| u["universe"] == 1)?["values"][0]
        .as_u64()
}

// @req US-091, FR-210
#[tokio::test(flavor = "multi_thread")]
async fn a_flash_ends_when_its_device_loses_the_connection() {
    let (engine, front, _) = show();
    let running = engine::spawn(engine, Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let mut phone = connect(&server).await;
    let mut laptop = connect(&server).await;
    let warm = u64::from(Percent(60.0).to_dmx());
    state_where(&mut laptop, |s| first_channel(s) == Some(warm)).await;
    phone
        .send(Message::Text(
            json!({"type": "PressFlash", "target": {"type": "Fixtures", "fixtures": front}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    state_where(&mut laptop, |s| first_channel(s) == Some(255)).await;

    // The phone vanishes without a WebSocket close handshake.
    drop(phone);

    state_where(&mut laptop, |s| first_channel(s) == Some(warm)).await;
    drop(server);
    running.stop();
}

// @req US-091, FR-210
#[tokio::test(flavor = "multi_thread")]
async fn a_flash_ends_when_its_device_sends_no_ping_for_five_seconds() {
    let (engine, front, _) = show();
    let running = engine::spawn(engine, Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let mut phone = connect(&server).await;
    let mut laptop = connect(&server).await;
    let warm = u64::from(Percent(60.0).to_dmx());
    state_where(&mut laptop, |s| first_channel(s) == Some(warm)).await;
    phone
        .send(Message::Text(
            json!({"type": "PressFlash", "target": {"type": "Fixtures", "fixtures": front}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    state_where(&mut laptop, |s| first_channel(s) == Some(255)).await;
    let pressed = std::time::Instant::now();

    // The phone stays connected but no longer reads, so it answers no ping;
    // the laptop keeps reading and answering.
    tokio::time::timeout(Duration::from_secs(9), async {
        loop {
            if let Message::Text(text) = laptop.next().await.unwrap().unwrap() {
                let message: Value = serde_json::from_str(&text).unwrap();
                if message["type"] == "State" && first_channel(&message["state"]) == Some(warm) {
                    return;
                }
            }
        }
    })
    .await
    .expect("the flash ends");

    let after = pressed.elapsed();
    assert!(
        after >= Duration::from_secs(4),
        "not before about 5 s of silence: {after:?}"
    );
    drop(phone);
    drop(server);
    running.stop();
}
