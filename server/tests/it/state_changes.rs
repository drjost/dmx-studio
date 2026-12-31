// State updates as numbered changes (FR-1500 to FR-1504, ADR-0170): TC-350
// (bytes and delay during a fader sweep) and TC-352 (every device ends at the
// server's state). The client side of TC-352 is in
// client/tests/state-changes.test.ts, which applies the cases written here.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dmx_studio::changes::{self, Change, Seg};
use dmx_studio::engine::{self, Engine, Running};
use dmx_studio::output::Output;
use dmx_studio::projects;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// The subprotocol a device asks for to get changes (ADR-0170).
const CHANGES: &str = "dmx-changes";

/// The demo show on a server of its own, without any output.
fn demo() -> (WebServer, Running) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/demo-venue.dmxstudio.json");
    let project = projects::from_file(&std::fs::read(path).unwrap()).unwrap();
    let mut engine = Engine::new();
    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();
    let running = engine::spawn(engine, Output::new().unwrap());
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    (server, running)
}

/// Applies `changes` as the client does.
fn apply(value: &mut Value, changes: &[Value]) {
    for change in changes {
        let change = change.as_array().expect("a change is a list");
        let path = change[0].as_array().expect("a path is a list");
        let (last, parents) = path.split_last().expect("a path is not empty");
        let mut at = &mut *value;
        for seg in parents {
            at = match seg {
                Value::String(key) => at.get_mut(key.as_str()),
                _ => at.get_mut(seg.as_u64().unwrap() as usize),
            }
            .expect("the path exists");
        }
        match (change.get(1), last) {
            (Some(new), Value::String(key)) => {
                at.as_object_mut().unwrap().insert(key.clone(), new.clone());
            }
            (Some(new), index) => at[index.as_u64().unwrap() as usize] = new.clone(),
            (None, Value::String(key)) => {
                at.as_object_mut().unwrap().remove(key);
            }
            (None, _) => panic!("list entries are not removed"),
        }
    }
}

/// A device: what it holds and what it received.
struct Device {
    socket: Socket,
    state: Value,
    run: Value,
    seq: u64,
    bytes: usize,
    updates: usize,
    fulls: usize,
}

impl Device {
    async fn connect(server: &WebServer, changes: bool) -> Device {
        let addr = server.local_addr();
        let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
        request
            .headers_mut()
            .insert("Origin", format!("http://{addr}").parse().unwrap());
        if changes {
            request
                .headers_mut()
                .insert("Sec-WebSocket-Protocol", CHANGES.parse().unwrap());
        }
        let socket = tokio_tungstenite::connect_async(request).await.unwrap().0;
        let mut device = Device {
            socket,
            state: Value::Null,
            run: Value::Null,
            seq: 0,
            bytes: 0,
            updates: 0,
            fulls: 0,
        };
        let first = device.next().await;
        assert_eq!(first["type"], "State", "the full state comes first");
        device
    }

    async fn send(&mut self, message: Value) {
        self.socket
            .send(Message::Text(message.to_string().into()))
            .await
            .unwrap();
    }

    /// The next message, applied to the state it holds.
    async fn next(&mut self) -> Value {
        loop {
            let message = self.socket.next().await.expect("open").expect("message");
            if let Message::Text(text) = message {
                return self.take(&text);
            }
        }
    }

    fn take(&mut self, text: &str) -> Value {
        self.bytes += text.len();
        let value: Value = serde_json::from_str(text).unwrap();
        match value["type"].as_str() {
            Some("State") => {
                self.state = value["state"].clone();
                self.run = value["run"].clone();
                self.seq = value["seq"].as_u64().unwrap_or(0);
                self.updates += 1;
                self.fulls += 1;
            }
            Some("StateChanges") => {
                assert_eq!(value["run"], self.run, "the run of the held state");
                assert_eq!(value["from"].as_u64(), Some(self.seq), "no gap");
                apply(&mut self.state, value["changes"].as_array().unwrap());
                self.seq = value["to"].as_u64().unwrap();
                assert!(self.seq > value["from"].as_u64().unwrap());
                self.updates += 1;
            }
            _ => {}
        }
        value
    }

    /// Reads until nothing has come for `quiet`.
    async fn settle(&mut self, quiet: Duration) {
        while let Ok(Some(Ok(message))) = tokio::time::timeout(quiet, self.socket.next()).await {
            if let Message::Text(text) = message {
                self.take(&text);
            }
        }
    }

    /// Reads for `time`, also while messages keep coming.
    async fn listen(&mut self, time: Duration) {
        let end = tokio::time::Instant::now() + time;
        while let Ok(Some(Ok(message))) = tokio::time::timeout_at(end, self.socket.next()).await {
            if let Message::Text(text) = message {
                self.take(&text);
            }
        }
    }

    /// Asks for the full state and returns it.
    async fn full(&mut self) -> Value {
        self.send(json!({"type": "SendState"})).await;
        loop {
            if self.next().await["type"] == "State" {
                return self.state.clone();
            }
        }
    }
}

fn master(level: f64) -> Value {
    json!({"type": "SetGrandMaster", "level": level})
}

// @req FR-1501
#[tokio::test(flavor = "multi_thread")]
async fn a_device_gets_the_full_state_on_connect_and_on_request() {
    let (server, running) = demo();
    let mut device = Device::connect(&server, true).await;
    assert!(device.run.is_u64(), "the state carries the run");
    assert!(device.seq > 0, "the state carries its number");
    assert!(device.state["fixtures"].as_array().unwrap().len() > 1);

    let held = device.state.clone();
    let full = device.full().await;

    assert_eq!(full, held);
    let (other, other_running) = demo();
    let again = Device::connect(&other, true).await;
    assert_ne!(again.run, device.run, "a new server has a new run");
    running.stop();
    other_running.stop();
}

// @req FR-1500, NFR-132
#[tokio::test(flavor = "multi_thread")]
async fn a_change_arrives_as_the_parts_that_differ() {
    let (server, running) = demo();
    let mut device = Device::connect(&server, true).await;
    device.settle(Duration::from_millis(200)).await;
    let from = device.seq;

    device.send(master(40.0)).await;
    let message = device.next().await;

    assert_eq!(message["type"], "StateChanges");
    assert_eq!(message["from"].as_u64(), Some(from));
    assert!(message.to_string().len() < 2000, "only the changed parts");
    assert_eq!(device.state["grand_master"], 40.0);
    device.settle(Duration::from_millis(200)).await;
    let held = device.state.clone();
    assert_eq!(device.full().await, held);
    running.stop();
}

// @req FR-1500
#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_cannot_apply_changes_still_gets_full_states() {
    let (server, running) = demo();
    let mut device = Device::connect(&server, false).await;

    device.send(master(40.0)).await;
    let message = device.next().await;

    assert_eq!(message["type"], "State");
    assert_eq!(message["state"]["grand_master"], 40.0);
    running.stop();
}

// @req FR-1503
#[tokio::test(flavor = "multi_thread")]
async fn the_full_state_comes_again_after_10_seconds() {
    let (server, running) = demo();
    let mut device = Device::connect(&server, true).await;
    let start = Instant::now();

    // Generous: a loaded CI machine may deliver it late, never early.
    let deadline = start + Duration::from_secs(25);
    while device.fulls < 2 && Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok(Some(Ok(message))) = tokio::time::timeout(left, device.socket.next()).await else {
            break;
        };
        if let Message::Text(text) = message {
            device.take(&text);
        }
    }

    assert_eq!(device.fulls, 2, "the second full state within 25 s");
    // The server's 10 s start a little before the device's clock does.
    assert!(
        start.elapsed() >= Duration::from_millis(9_500),
        "not before 10 s: {:?}",
        start.elapsed()
    );
    running.stop();
}

// @req FR-1504
#[tokio::test(flavor = "multi_thread")]
async fn a_device_gets_at_most_one_update_in_50_ms_and_the_last_one_arrives() {
    let (server, running) = demo();
    let mut mover = Device::connect(&server, true).await;
    let mut other = Device::connect(&server, true).await;
    other.settle(Duration::from_millis(200)).await;
    let before = other.updates;

    let start = Instant::now();
    let sender = tokio::spawn(async move {
        for i in 1..=60 {
            mover.send(master(f64::from(i))).await;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        mover
    });
    while other.state["grand_master"] != 60.0 {
        other.next().await;
    }
    let windows = start.elapsed().as_millis() as usize / 50 + 2;
    let updates = other.updates - before;

    assert!(updates <= windows, "{updates} updates in {windows} windows");
    drop(sender.await.unwrap());
    running.stop();
}

// @req FR-1507
#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_watches_the_traffic_gets_it_once_per_second() {
    let (server, running) = demo();
    let mut watcher = Device::connect(&server, true).await;
    let mut other = Device::connect(&server, true).await;
    other
        .send(json!({"type": "Hello", "device_id": "abc"}))
        .await;

    watcher
        .send(json!({"type": "WatchTraffic", "on": true}))
        .await;
    let start = Instant::now();
    let mut reports = Vec::new();
    while reports.len() < 3 {
        let message = watcher.next().await;
        if message["type"] == "Traffic" {
            reports.push(message["devices"].as_array().unwrap().clone());
        }
    }

    assert!(start.elapsed() >= Duration::from_millis(1800));
    let devices = &reports[2];
    assert_eq!(devices.len(), 2);
    assert_eq!(devices.iter().filter(|d| d["own"] == true).count(), 1);
    assert!(devices.iter().any(|d| d["name"] == "abc"), "{devices:?}");
    for device in devices {
        assert!(device["bytes_per_s"].as_u64().unwrap() > 0, "{device}");
        assert_eq!(device["full_states"], 1, "{device}");
    }
    watcher
        .send(json!({"type": "WatchTraffic", "on": false}))
        .await;
    watcher.listen(Duration::from_millis(1500)).await;
    running.stop();
}

/// TC-350: the bytes each device of the sweep received before FR-1500, measured
/// with this test on main (commit 479dbea) on the dev PC.
const BASELINE_BYTES: usize = 45_068_535;

// @req NFR-130, NFR-131, FR-1500, FR-1504
#[tokio::test(flavor = "multi_thread")]
#[ignore = "real-time test: cargo test --test it a_fader_sweep -- --ignored, on an idle CPU"]
async fn a_fader_sweep_costs_little_and_reaches_the_other_devices_quickly() {
    const SECONDS: usize = 30;
    const PER_SECOND: usize = 40;
    let (server, running) = demo();
    let changes = std::env::var_os("SWEEP_BASELINE").is_none();
    let mut mover = Device::connect(&server, changes).await;
    let mut listeners = Vec::new();
    for _ in 0..4 {
        listeners.push(Device::connect(&server, changes).await);
    }
    // Position i is unique, so that a state names the position it holds.
    let position = |i: usize| {
        let phase = i % PER_SECOND;
        let half = PER_SECOND / 2;
        let up = phase.min(PER_SECOND - phase);
        (up as f64 / half as f64) * 98.0 + i as f64 * 0.001
    };
    let index_of =
        move |level: f64| (0..SECONDS * PER_SECOND).find(|&i| (position(i) - level).abs() < 0.0004);
    let start = Instant::now();
    let end = start + Duration::from_secs(SECONDS as u64);

    let tasks: Vec<_> = listeners
        .into_iter()
        .map(|mut device| {
            tokio::spawn(async move {
                let mut shown = Vec::new();
                let before = (device.bytes, device.updates);
                while Instant::now() < end + Duration::from_millis(500) {
                    let next = tokio::time::timeout(Duration::from_millis(200), device.next());
                    if next.await.is_err() {
                        continue;
                    }
                    let level = device.state["control_levels"]
                        .as_array()
                        .and_then(|l| l.iter().find(|c| c["control"] == "Front PARs"))
                        .and_then(|c| c["level"].as_f64());
                    if let Some(i) = level.and_then(index_of) {
                        shown.push((i, Instant::now()));
                    }
                }
                (shown, device.bytes - before.0, device.updates - before.1)
            })
        })
        .collect();

    let mut ticks = tokio::time::interval(Duration::from_millis(1000 / PER_SECOND as u64));
    let mut sent = Vec::new();
    let mover_before = mover.bytes;
    for i in 0..SECONDS * PER_SECOND {
        loop {
            tokio::select! {
                _ = ticks.tick() => break,
                message = mover.socket.next() => {
                    if let Some(Ok(Message::Text(text))) = message {
                        mover.take(&text);
                    }
                }
            }
        }
        let level = position(i);
        sent.push(Instant::now());
        // One batch per frame period, as the client of FR-1505 sends it.
        mover
            .send(json!({"type": "Batch", "messages": [
                {"type": "SetControlLevel", "control": "Front PARs", "level": level},
                {"type": "SetControlLevel", "control": "Front PARs", "level": level},
            ]}))
            .await;
    }
    mover.settle(Duration::from_millis(500)).await;
    let elapsed = start.elapsed().as_secs_f64();

    let mut delays = Vec::new();
    let mut bytes = vec![mover.bytes - mover_before];
    for task in tasks {
        let (shown, received, updates) = task.await.unwrap();
        bytes.push(received);
        assert!(
            !changes || updates as f64 <= elapsed / 0.05 + 2.0,
            "{updates} updates in {elapsed} s"
        );
        let mut next = 0;
        for (i, at) in shown {
            // A later position stands for the ones it replaced (FR-1504).
            while next <= i && next < sent.len() {
                delays.push(at.duration_since(sent[next]));
                next += 1;
            }
        }
        for unseen in &sent[next..] {
            delays.push(unseen.elapsed());
        }
    }
    running.stop();
    delays.sort();
    let p95 = delays[delays.len() * 95 / 100];
    println!("bytes per device {bytes:?}, p95 {p95:?}, {elapsed} s");
    if !changes {
        return;
    }
    assert!(p95 <= Duration::from_millis(150), "95th percentile {p95:?}");
    for received in bytes {
        assert!(
            received as f64 / elapsed <= 64_000.0,
            "{received} bytes in {elapsed} s"
        );
        assert!(
            received * 20 <= BASELINE_BYTES,
            "{received} of {BASELINE_BYTES} bytes"
        );
    }
}

// --- TC-352 ---

/// A small repeatable random number generator (xorshift).
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn value(&mut self, depth: usize) -> Value {
        match self.below(if depth > 2 { 4 } else { 6 }) {
            0 => json!(self.below(100)),
            1 => json!(format!("s{}", self.below(20))),
            2 => json!(self.below(2) == 0),
            3 => Value::Null,
            4 => (0..self.below(6)).map(|_| self.value(depth + 1)).collect(),
            _ => Value::Object(
                (0..self.below(6))
                    .map(|_| (format!("k{}", self.below(8)), self.value(depth + 1)))
                    .collect(),
            ),
        }
    }

    /// Changes `value` somewhere: an entry, or a list that grows, shrinks or
    /// is reordered.
    fn change(&mut self, value: &mut Value, depth: usize) {
        match value {
            Value::Object(map) if !map.is_empty() && self.below(5) > 0 => {
                let key = map.keys().nth(self.below(map.len())).unwrap().clone();
                match self.below(5) {
                    0 => drop(map.remove(&key)),
                    1 => drop(map.insert(format!("n{}", self.below(5)), self.value(depth + 1))),
                    _ => self.change(&mut map[&key], depth + 1),
                }
            }
            Value::Array(list) if !list.is_empty() && self.below(5) > 0 => {
                let at = self.below(list.len());
                match self.below(6) {
                    0 => drop(list.remove(at)),
                    1 => list.insert(at, self.value(depth + 1)),
                    2 => list.reverse(),
                    _ => self.change(&mut list[at], depth + 1),
                }
            }
            _ => *value = self.value(depth),
        }
    }
}

fn wire(changes: &[Change]) -> Vec<Value> {
    serde_json::to_value(changes)
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../client/tests/fixtures/state-changes.json")
}

// @req FR-1500, NFR-132
#[test]
fn building_and_applying_changes_gives_the_new_state() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let mut cases = Vec::new();
    for round in 0..3000 {
        // A state is always an object; what it holds changes freely.
        let mut old = json!({"s": {"a": random.value(0), "b": random.value(0),
                                   "list": [1, 2, 3, {"values": vec![0; 64]}]}});
        for _ in 0..3 {
            random.change(&mut old["s"], 0);
        }
        let mut new = old.clone();
        for _ in 0..=random.below(5) {
            random.change(&mut new["s"], 0);
        }
        let Some(changes) = changes::changes(&old, &new) else {
            continue;
        };
        let mut held = old.clone();
        apply(&mut held, &wire(&changes));
        assert_eq!(held, new, "round {round}: {old} -> {new}");
        assert!(
            serde_json::to_string(&changes).unwrap().len() < new.to_string().len(),
            "round {round}: the changes are shorter than the state"
        );
        if round % 25 == 0 {
            cases.push(json!({"old": old, "new": new, "changes": wire(&changes)}));
        }
    }
    let cases = Value::Array(cases);
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::write(fixture_path(), format!("{cases}\n")).unwrap();
    }
    let committed: Value = serde_json::from_slice(&std::fs::read(fixture_path()).unwrap()).unwrap();
    assert_eq!(committed, cases, "run with UPDATE_FIXTURES=1");
}

// @req FR-1500
#[test]
fn a_path_names_fields_and_list_positions() {
    let long = "x".repeat(100);
    let old = json!({"a": [1, 2], "b": long, "gone": 1});
    let new = json!({"a": [1, 3], "b": long});

    let changes = changes::changes(&old, &new).unwrap();

    assert_eq!(wire(&changes), [json!([["a", 1], 3]), json!([["gone"]])]);
    assert!(matches!(
        &changes[0],
        Change::Set(path, _) if path == &[Seg::Key("a".into()), Seg::Index(1)]
    ));
}

// @req FR-1500
#[test]
fn a_list_that_changes_its_length_goes_whole_and_a_new_state_in_full() {
    let pad = "x".repeat(100);
    let grown = changes::changes(
        &json!({"a": [1], "pad": pad}),
        &json!({"a": [1, 2], "pad": pad}),
    )
    .unwrap();
    assert_eq!(wire(&grown), [json!([["a"], [1, 2]])]);

    assert_eq!(changes::changes(&json!({"a": 1}), &json!({"a": 2})), None);
}

// @req FR-1501, FR-1502, FR-1503, NFR-132
#[tokio::test(flavor = "multi_thread")]
async fn devices_end_at_the_server_state_after_random_commands() {
    let (server, running) = demo();
    let mut sender = Device::connect(&server, true).await;
    let mut slow = Device::connect(&server, true).await;
    let mut late = Device::connect(&server, true).await;
    let groups: Vec<Value> = sender.state["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["name"].clone())
        .collect();
    let mut random = Random(42);

    for i in 0..400 {
        let level = random.below(101);
        let group = groups[random.below(groups.len())].clone();
        let message = match random.below(8) {
            0 => master(level as f64),
            1 => {
                json!({"type": "SetGroupChannelByHand", "group": group, "channel": "Intensity", "level": level})
            }
            2 => json!({"type": "SaveGroup", "name": format!("G{}", i % 7), "fixtures": [1, 2]}),
            3 => json!({"type": "DeleteGroup", "name": format!("G{}", i % 7), "confirmed": true}),
            4 => json!({"type": "RenameGroup", "from": format!("G{}", i % 7),
                        "to": format!("H{}", i % 5)}),
            5 => json!({"type": "SetBlackout", "active": level.is_multiple_of(2)}),
            6 => json!({"type": "SaveScene", "name": format!("S{}", i % 9),
                        "fixtures": [1, 3], "fade_ms": 0}),
            _ => json!({"type": "SetControlLevel", "control": format!("C{}", i % 4),
                        "level": level}),
        };
        sender.send(message).await;
        if random.below(10) == 0 {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        // A device that reconnects starts again from a full state (FR-1501).
        if i == 200 {
            late = Device::connect(&server, true).await;
        }
        if i == 300 {
            slow.full().await;
        }
    }
    // A last change marks the end: the server is still working through the
    // commands when the loop ends.
    sender.send(master(33.5)).await;
    for device in [&mut sender, &mut slow, &mut late] {
        while device.state["grand_master"] != 33.5 {
            device.next().await;
        }
        device.settle(Duration::from_millis(200)).await;
    }
    for device in [&mut sender, &mut slow, &mut late] {
        let held = device.state.clone();
        let mut server_state = device.full().await;
        // The wall clock of the Session page, which every state reads anew.
        server_state["session"]["at_ms"] = held["session"]["at_ms"].clone();
        assert_eq!(held, server_state);
    }
    running.stop();
}
