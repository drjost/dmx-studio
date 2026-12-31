// The fallback look when the master device is lost (US-032).

use crate::common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{fixture_type, temp_dir};
use dmx_studio::engine::{self, Attribute, Engine, FixtureId, Percent, Running, State};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Folder, Project};
use dmx_studio::store::ProjectStore;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// The shortest master timeout the operator can set (FR-078).
const SHORTEST_TIMEOUT_S: u64 = 5;

/// A dimmer at `level` with the scenes "Work light" (80 %, fading over
/// `fade`) and "House" (40 %, no fade); "Work light" is the fallback look.
fn show(level: f32, fade: Duration) -> (Engine, FixtureId) {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine.add_fixture("D", &dimmer, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(80.0));
    engine.save_scene("Work light", &[id], fade).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(40.0));
    engine.save_scene("House", &[id], Duration::ZERO).unwrap();
    engine.set_fallback(Some("Work light")).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(level));
    (engine, id)
}

fn dmx(level: f32) -> u8 {
    Percent(level).to_dmx()
}

fn channel_1(engine: &Engine, at: Instant) -> u8 {
    engine.frame_at(at).universe(1)[0]
}

// @req US-032, FR-082
#[test]
fn a_new_show_has_a_master_timeout_of_30_seconds() {
    assert_eq!(
        Engine::new().master_timeout(),
        Some(Duration::from_secs(30))
    );
}

// @req US-032, FR-078
#[test]
fn master_timeouts_from_5_seconds_to_10_minutes_and_off_are_used() {
    let mut engine = Engine::new();
    for timeout in [
        Some(Duration::from_secs(5)),
        Some(Duration::from_secs(600)),
        Some(Duration::from_secs(90)),
        None,
    ] {
        engine.set_master_timeout(timeout).unwrap();
        assert_eq!(engine.master_timeout(), timeout);
    }
}

// @req US-032, FR-078
#[test]
fn master_timeouts_outside_the_range_are_rejected_with_the_range() {
    let mut engine = Engine::new();
    let before = engine.master_timeout();

    for seconds in [4, 660, 0] {
        let error = engine
            .set_master_timeout(Some(Duration::from_secs(seconds)))
            .expect_err(&format!("{seconds} s is outside the range"));
        assert!(
            error.0.contains("5 seconds") && error.0.contains("10 minutes"),
            "{error}"
        );
    }
    assert_eq!(engine.master_timeout(), before);
    assert_eq!(before, Some(Duration::from_secs(30)));
}

// @req US-032, FR-075
#[test]
fn the_fallback_look_fades_in_over_the_fade_time_of_its_scene() {
    let (mut engine, _) = show(20.0, Duration::from_secs(2));
    let now = Instant::now();

    engine.activate_fallback(now).unwrap();

    assert!(engine.fallback_active());
    assert_eq!(channel_1(&engine, now), dmx(20.0));
    let halfway = i16::from(channel_1(&engine, now + Duration::from_secs(1)));
    assert!(
        (i16::from(dmx(50.0)) - halfway).abs() <= 2,
        "halfway {halfway}"
    );
    assert_eq!(channel_1(&engine, now + Duration::from_secs(2)), dmx(80.0));
}

// @req US-032, FR-075
#[test]
fn the_fallback_look_overrides_blackout_and_freeze() {
    let (mut engine, _) = show(20.0, Duration::ZERO);
    let now = Instant::now();
    engine.set_blackout(true);
    engine.set_freeze(true, now);

    engine.activate_fallback(now).unwrap();

    assert_eq!(
        channel_1(&engine, now + Duration::from_millis(50)),
        dmx(80.0)
    );
}

// @req US-032, FR-077
#[test]
fn blackout_applies_again_when_the_operator_ends_the_fallback_look() {
    let (mut engine, id) = show(20.0, Duration::ZERO);
    let now = Instant::now();
    engine.set_blackout(true);
    engine.activate_fallback(now).unwrap();
    assert_eq!(
        channel_1(&engine, now + Duration::from_millis(50)),
        dmx(80.0)
    );

    engine.set(&[id], Attribute::Intensity, Percent(10.0));

    assert!(!engine.fallback_active());
    assert!(engine.blackout(), "the blackout flag stays set");
    assert_eq!(channel_1(&engine, Instant::now()), 0);
}

// @req US-032, FR-077
#[test]
fn freeze_applies_again_when_the_operator_ends_the_fallback_look() {
    let (mut engine, id) = show(20.0, Duration::ZERO);
    let now = Instant::now();
    engine.set_freeze(true, now);
    engine.activate_fallback(now).unwrap();
    assert_eq!(
        channel_1(&engine, now + Duration::from_millis(50)),
        dmx(80.0)
    );

    engine.set(&[id], Attribute::Intensity, Percent(10.0));

    assert!(!engine.fallback_active());
    assert!(engine.frozen(), "the freeze flag stays set");
    assert_eq!(
        channel_1(&engine, Instant::now()),
        dmx(20.0),
        "the frozen look"
    );
}

// @req US-032, FR-077
#[test]
fn switching_blackout_or_freeze_during_the_fallback_look_does_not_end_it() {
    let (mut engine, id) = show(20.0, Duration::ZERO);
    let now = Instant::now();
    engine.activate_fallback(now).unwrap();
    let later = now + Duration::from_millis(50);

    engine.set_blackout(true);
    engine.set_freeze(true, later);
    engine.set_freeze(false, later);
    engine.set_blackout(false);
    engine.set_blackout(true);

    assert!(engine.fallback_active(), "the fallback look stays");
    assert_eq!(channel_1(&engine, later), dmx(80.0));
    engine.set(&[id], Attribute::Intensity, Percent(10.0));
    assert!(!engine.fallback_active());
    assert_eq!(
        channel_1(&engine, Instant::now()),
        0,
        "the blackout set during the fallback look applies"
    );
}

// @req US-032, FR-077
#[test]
fn the_fallback_look_stays_until_the_operator_changes_a_value() {
    let (mut engine, id) = show(20.0, Duration::ZERO);
    let now = Instant::now();
    engine.activate_fallback(now).unwrap();
    assert_eq!(
        channel_1(&engine, now + Duration::from_secs(600)),
        dmx(80.0)
    );
    assert!(engine.fallback_active());

    engine.set(&[id], Attribute::Intensity, Percent(10.0));

    assert!(!engine.fallback_active());
    assert_eq!(channel_1(&engine, Instant::now()), dmx(10.0));
}

// @req US-032, FR-077
#[test]
fn recalling_a_scene_ends_the_fallback_look() {
    let (mut engine, _) = show(20.0, Duration::ZERO);
    let now = Instant::now();
    engine.activate_fallback(now).unwrap();
    assert!(engine.fallback_active());

    engine.recall_scene("House", now).unwrap();

    assert!(!engine.fallback_active());
    assert_eq!(channel_1(&engine, now), dmx(40.0));
}

fn assets() -> Assets {
    Assets::Dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client"))
}

fn start(engine: Engine) -> (WebServer, Running) {
    let running = engine::spawn(engine, Output::new().unwrap());
    let server =
        WebServer::start("127.0.0.1:0".parse().unwrap(), assets(), running.handle()).unwrap();
    (server, running)
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

async fn connect(server: &WebServer) -> Socket {
    let addr = server.local_addr();
    let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Origin", format!("http://{addr}").parse().unwrap());
    tokio_tungstenite::connect_async(request).await.unwrap().0
}

/// Connects and names the device by its device ID.
async fn device(server: &WebServer, device_id: &str) -> Socket {
    let mut socket = connect(server).await;
    send(
        &mut socket,
        json!({"type": "Hello", "device_id": device_id}),
    )
    .await;
    socket
}

/// The next message within `wait`.
async fn next_within(socket: &mut Socket, wait: Duration) -> Option<Value> {
    tokio::time::timeout(wait, async {
        loop {
            let Some(Ok(message)) = socket.next().await else {
                return None;
            };
            if let Message::Text(text) = message {
                return Some(serde_json::from_str::<Value>(&text).unwrap());
            }
        }
    })
    .await
    .ok()
    .flatten()
}

/// The first message within `wait` that fulfils `check`.
async fn message_where(
    socket: &mut Socket,
    wait: Duration,
    check: impl Fn(&Value) -> bool,
) -> Option<Value> {
    let end = Instant::now() + wait;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let message = next_within(socket, left).await?;
        if check(&message) {
            return Some(message);
        }
    }
}

/// The first state within `wait` that fulfils `check`.
async fn state_where(
    socket: &mut Socket,
    wait: Duration,
    check: impl Fn(&Value) -> bool,
) -> Option<Value> {
    message_where(socket, wait, |m| m["type"] == "State" && check(&m["state"]))
        .await
        .map(|m| m["state"].clone())
}

fn master_is(message: &Value, wanted: bool) -> bool {
    message["type"] == "Master" && message["master"] == wanted
}

fn value_1(state: &Value) -> Value {
    state["universes"]
        .as_array()
        .and_then(|u| u.iter().find(|u| u["universe"] == 1))
        .map(|u| u["values"][0].clone())
        .unwrap_or(Value::Null)
}

/// A phone that is the master device and a tablet that is not, with the
/// master timeout set to `timeout_s` on the phone and shown on the tablet.
async fn phone_and_tablet(server: &WebServer, timeout_s: Option<u64>) -> (Socket, Socket) {
    let wait = Duration::from_secs(3);
    let mut phone = device(server, "phone").await;
    assert!(
        message_where(&mut phone, wait, |m| master_is(m, true))
            .await
            .is_some(),
        "the phone is the master device"
    );
    let mut tablet = device(server, "tablet").await;
    assert!(
        message_where(&mut tablet, wait, |m| master_is(m, false))
            .await
            .is_some(),
        "the tablet is not"
    );
    // A real timeout first, so that "off" is a change the tablet must see.
    send(
        &mut phone,
        json!({"type": "SetMasterTimeout", "timeout_s": 60}),
    )
    .await;
    assert!(
        state_where(&mut tablet, wait, |s| s["master_timeout_s"] == 60)
            .await
            .is_some()
    );
    send(
        &mut phone,
        json!({"type": "SetMasterTimeout", "timeout_s": timeout_s}),
    )
    .await;
    assert!(
        state_where(&mut tablet, wait, |s| s["master_timeout_s"]
            == json!(timeout_s))
        .await
        .is_some(),
        "the tablet shows the master timeout {timeout_s:?}"
    );
    (phone, tablet)
}

/// Closes the connection of the phone, as a lost device does.
async fn lose(phone: Socket) -> Instant {
    let mut phone = phone;
    let lost = Instant::now();
    let _ = phone.close(None).await;
    drop(phone);
    lost
}

// @req US-032, FR-075, FR-076, FR-078
#[tokio::test(flavor = "multi_thread")]
async fn the_fallback_look_appears_when_the_master_device_is_gone_longer_than_the_timeout() {
    let (engine, _) = show(0.0, Duration::ZERO);
    let (server, running) = start(engine);
    let (mut phone, mut tablet) = phone_and_tablet(&server, Some(SHORTEST_TIMEOUT_S)).await;
    send(&mut phone, json!({"type": "SetBlackout", "active": true})).await;
    assert!(
        state_where(&mut tablet, Duration::from_secs(3), |s| s["blackout"]
            == true)
        .await
        .is_some()
    );

    let lost = lose(phone).await;

    let countdown = message_where(&mut tablet, Duration::from_secs(3), |m| {
        m["type"] == "Master" && m["fallback_in_ms"].is_u64()
    })
    .await
    .expect("the tablet shows the time left");
    let left = countdown["fallback_in_ms"].as_u64().unwrap();
    assert!(
        left > 0 && left <= SHORTEST_TIMEOUT_S * 1000,
        "{left} ms left"
    );
    let state = state_where(&mut tablet, Duration::from_secs(15), |s| {
        s["fallback_active"] == true && value_1(s) == dmx(80.0)
    })
    .await
    .expect("the fallback look, despite the blackout");
    assert!(
        lost.elapsed() >= Duration::from_millis(SHORTEST_TIMEOUT_S * 1000 - 500),
        "after {:?}",
        lost.elapsed()
    );
    assert_eq!(state["blackout"], true);
    running.stop();
}

// @req US-032, FR-076, FR-074
#[tokio::test(flavor = "multi_thread")]
async fn taking_over_during_the_countdown_ends_it_and_keeps_the_look() {
    let (engine, _) = show(0.0, Duration::ZERO);
    let (server, running) = start(engine);
    let (phone, mut tablet) = phone_and_tablet(&server, Some(SHORTEST_TIMEOUT_S)).await;
    lose(phone).await;
    assert!(
        message_where(&mut tablet, Duration::from_secs(3), |m| {
            m["type"] == "Master" && m["fallback_in_ms"].is_u64()
        })
        .await
        .is_some(),
        "the countdown runs"
    );

    send(&mut tablet, json!({"type": "TakeMaster"})).await;

    let master = message_where(&mut tablet, Duration::from_secs(3), |m| master_is(m, true))
        .await
        .expect("the tablet is the master device");
    assert!(master["fallback_in_ms"].is_null(), "{master}");
    let fallback = message_where(
        &mut tablet,
        Duration::from_secs(SHORTEST_TIMEOUT_S + 3),
        |m| m["type"] == "State" && m["state"]["fallback_active"] == true,
    )
    .await;
    assert_eq!(fallback, None, "the look did not change");
    running.stop();
}

// @req US-032, FR-077
#[tokio::test(flavor = "multi_thread")]
async fn the_fallback_look_stays_when_the_master_device_reconnects() {
    let (engine, id) = show(0.0, Duration::ZERO);
    let (server, running) = start(engine);
    let (phone, mut tablet) = phone_and_tablet(&server, Some(SHORTEST_TIMEOUT_S)).await;
    lose(phone).await;
    assert!(
        state_where(
            &mut tablet,
            Duration::from_secs(15),
            |s| s["fallback_active"] == true
        )
        .await
        .is_some(),
        "the fallback look is active"
    );

    let mut phone = device(&server, "phone").await;
    assert!(
        message_where(&mut phone, Duration::from_secs(3), |m| master_is(m, true))
            .await
            .is_some()
    );
    let still = message_where(&mut tablet, Duration::from_secs(1), |m| {
        m["type"] == "State" && m["state"]["fallback_active"] == false
    })
    .await;
    assert_eq!(still, None, "the fallback look stays after the reconnect");

    send(
        &mut phone,
        json!({"type": "Set", "fixtures": [id.0], "attribute": "Intensity", "level": 10.0}),
    )
    .await;
    let state = state_where(&mut tablet, Duration::from_secs(3), |s| {
        s["fallback_active"] == false
    })
    .await
    .expect("a change ends the fallback look");
    assert_eq!(value_1(&state), dmx(10.0));
    running.stop();
}

// @req US-032, FR-075, FR-078
#[tokio::test(flavor = "multi_thread")]
async fn with_the_master_timeout_off_the_look_does_not_change() {
    let (engine, _) = show(0.0, Duration::ZERO);
    let (server, running) = start(engine);
    let (phone, mut tablet) = phone_and_tablet(&server, None).await;

    lose(phone).await;

    let change = message_where(
        &mut tablet,
        Duration::from_secs(SHORTEST_TIMEOUT_S + 2),
        |m| {
            (m["type"] == "Master" && !m["fallback_in_ms"].is_null())
                || (m["type"] == "State" && m["state"]["fallback_active"] == true)
        },
    )
    .await;
    assert_eq!(change, None, "no countdown and no fallback look");
    running.stop();
}

// @req US-032, FR-078
#[tokio::test(flavor = "multi_thread")]
async fn a_master_timeout_outside_the_range_is_rejected_and_names_the_range() {
    let (engine, _) = show(0.0, Duration::ZERO);
    let (server, running) = start(engine);
    let mut laptop = connect(&server).await;
    let mut phone = connect(&server).await;

    for seconds in [4, 660] {
        send(
            &mut laptop,
            json!({"type": "SetMasterTimeout", "timeout_s": seconds}),
        )
        .await;
        let error = message_where(&mut laptop, Duration::from_secs(3), |m| {
            m["type"] == "Error"
        })
        .await
        .expect("an error");
        let text = error["message"].as_str().unwrap();
        assert!(
            text.contains("5 seconds") && text.contains("10 minutes"),
            "{text}"
        );
    }
    send(
        &mut laptop,
        json!({"type": "SetMasterTimeout", "timeout_s": 600}),
    )
    .await;
    assert!(
        state_where(
            &mut phone,
            Duration::from_secs(3),
            |s| s["master_timeout_s"] == 600
        )
        .await
        .is_some(),
        "every device shows the new timeout"
    );
    running.stop();
}

// @req US-032, FR-082
#[tokio::test(flavor = "multi_thread")]
async fn a_created_project_starts_with_a_master_timeout_of_30_seconds() {
    let folder = temp_dir("master-timeout-default");
    let show_file = folder.join("show.db");
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let server = WebServer::start_with_projects(
        "127.0.0.1:0".parse().unwrap(),
        assets(),
        running.handle(),
        ProjectStore::open(&show_file).unwrap(),
        Folder::new(folder.join("projects")),
    )
    .unwrap();
    let mut laptop = connect(&server).await;
    let wait = Duration::from_secs(3);
    assert!(
        state_where(&mut laptop, wait, |s| s["master_timeout_s"] == 30)
            .await
            .is_some(),
        "the first show"
    );
    send(
        &mut laptop,
        json!({"type": "SetMasterTimeout", "timeout_s": 120}),
    )
    .await;
    assert!(
        state_where(&mut laptop, wait, |s| s["master_timeout_s"] == 120)
            .await
            .is_some()
    );

    send(&mut laptop, json!({"type": "CreateProject", "name": "Gig"})).await;
    send(&mut laptop, json!({"type": "SwitchProject", "name": "Gig"})).await;

    assert!(
        state_where(&mut laptop, wait, |s| s["project"] == "Gig"
            && s["master_timeout_s"] == 30)
        .await
        .is_some(),
        "the created project"
    );
    drop(server);
    running.stop();
    let _ = std::fs::remove_dir_all(folder);
}

// @req US-032, FR-075, FR-079
#[tokio::test(flavor = "multi_thread")]
async fn after_a_server_start_the_countdown_runs_while_the_known_master_device_is_away() {
    let folder = temp_dir("master-countdown-start");
    let show_file = folder.join("show.db");
    ProjectStore::open(&show_file)
        .unwrap()
        .set_master_device("phone")
        .unwrap();
    let (mut engine, _) = show(0.0, Duration::ZERO);
    engine
        .set_master_timeout(Some(Duration::from_secs(SHORTEST_TIMEOUT_S)))
        .unwrap();
    let started = Instant::now();
    let running = engine::spawn(engine, Output::new().unwrap());
    let server = WebServer::start_with_projects(
        "127.0.0.1:0".parse().unwrap(),
        assets(),
        running.handle(),
        ProjectStore::open(&show_file).unwrap(),
        Folder::new(folder.join("projects")),
    )
    .unwrap();

    let mut tablet = device(&server, "tablet").await;

    let status = message_where(&mut tablet, Duration::from_secs(3), |m| {
        master_is(m, false) && m["fallback_in_ms"].is_u64()
    })
    .await
    .expect("the tablet shows the time left");
    let left = status["fallback_in_ms"].as_u64().unwrap();
    assert!(left <= SHORTEST_TIMEOUT_S * 1000, "{left} ms left");
    assert!(
        state_where(&mut tablet, Duration::from_secs(15), |s| {
            s["fallback_active"] == true && value_1(s) == dmx(80.0)
        })
        .await
        .is_some(),
        "the fallback look"
    );
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(SHORTEST_TIMEOUT_S * 1000 - 500)
            && elapsed < Duration::from_secs(SHORTEST_TIMEOUT_S + 3),
        "counted from the server start: {elapsed:?}"
    );
    drop(server);
    running.stop();
    let _ = std::fs::remove_dir_all(folder);
}

/// Pings the server every second for `duration`, as the client does
/// (FR-210), reads every message meanwhile and gives the socket back.
async fn ping_for(mut socket: Socket, duration: Duration) -> Socket {
    let end = tokio::time::Instant::now() + duration;
    let mut pings = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            () = tokio::time::sleep_until(end) => return socket,
            _ = pings.tick() => send(&mut socket, json!({"type": "Ping"})).await,
            message = socket.next() => {
                if !matches!(message, Some(Ok(_))) {
                    return socket;
                }
            }
        }
    }
}

// A lost master device is found with the app-level ping of FR-210, not
// with WebSocket ping/pong (ADR-0051 addendum 2026-12-23).
// @req US-032, FR-075, FR-076
#[tokio::test(flavor = "multi_thread")]
async fn a_master_device_that_stops_pinging_counts_as_without_connection() {
    let (engine, _) = show(0.0, Duration::ZERO);
    let (server, running) = start(engine);
    let (phone, mut tablet) = phone_and_tablet(&server, Some(SHORTEST_TIMEOUT_S)).await;
    let countdown = |m: &Value| m["type"] == "Master" && m["fallback_in_ms"].is_u64();

    // The phone pings but sends nothing else, as an idle device does.
    let (phone, early) = tokio::join!(
        ping_for(phone, Duration::from_secs(8)),
        message_where(&mut tablet, Duration::from_secs(8), countdown),
    );
    assert_eq!(early, None, "a pinging device is connected");

    // The phone stays connected but sends nothing, as a locked phone.
    let silent = Instant::now();
    let status = message_where(&mut tablet, Duration::from_secs(11), countdown)
        .await
        .expect("the tablet shows the time left within 10 seconds");
    assert!(
        silent.elapsed() <= Duration::from_secs(10),
        "after {:?}",
        silent.elapsed()
    );
    let left = status["fallback_in_ms"].as_u64().unwrap();
    assert!(left <= SHORTEST_TIMEOUT_S * 1000, "{left} ms left");
    drop(phone);
    running.stop();
}

// @req US-032, FR-078, FR-082
#[test]
fn the_master_timeout_is_kept_with_the_project_and_its_file() {
    let mut engine = Engine::new();
    for timeout_s in [Some(90), None] {
        let state = State {
            master_timeout_s: timeout_s,
            ..State::default()
        };
        let bytes = projects::to_file(&Project::from_state("Gala", &state)).unwrap();
        let file: Value = serde_json::from_slice(&bytes).unwrap();
        if let Some(seconds) = timeout_s {
            assert_eq!(file["master_timeout_s"], json!(seconds), "{file}");
        }

        let project = projects::from_file(&bytes).unwrap();
        engine
            .load_project(&project, Instant::now(), Duration::ZERO)
            .unwrap();

        assert_eq!(
            engine.master_timeout(),
            timeout_s.map(|s| Duration::from_secs(u64::from(s))),
            "{timeout_s:?}"
        );
    }
}

// @req US-032, FR-082
#[test]
fn a_project_file_without_a_master_timeout_has_30_seconds() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/projects/v5-gala.dmxstudio.json");
    let project = projects::from_file(&std::fs::read(path).unwrap()).unwrap();
    let mut engine = Engine::new();
    engine
        .set_master_timeout(Some(Duration::from_secs(120)))
        .unwrap();

    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    assert_eq!(engine.master_timeout(), Some(Duration::from_secs(30)));
}
