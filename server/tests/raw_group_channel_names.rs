// Group channels of raw channels are named after the fixture definition
// (FR-714, refines FR-350); links and stored settings made under the former
// name "Raw(n)" keep working.

use std::time::{Duration, Instant};

use dmx_studio::engine::{
    Attribute, Attribute::*, ChannelDetail, ChannelRoute, Engine, FixtureId, FixtureType,
    GroupChannelKind, Mode, Percent,
};
use dmx_studio::projects::{self, Project};

/// A fixture type with one mode; each channel has the name the file gives it.
fn typed(name: &str, channels: &[(Attribute, &str)]) -> FixtureType {
    FixtureType {
        name: name.into(),
        modes: vec![Mode {
            name: "Standard".into(),
            channels: channels.iter().map(|(a, _)| *a).collect(),
            details: channels
                .iter()
                .map(|(_, n)| ChannelDetail {
                    name: (*n).into(),
                    ..Default::default()
                })
                .collect(),
        }],
        ..Default::default()
    }
}

fn strobe_par() -> FixtureType {
    typed(
        "Strobe par",
        &[(Intensity, ""), (Raw(2), "Strobe"), (Red, "")],
    )
}

/// The name and the shown name of each group channel of `group`.
fn labels(engine: &Engine, group: &str) -> Vec<(String, String)> {
    engine
        .group_channels(group)
        .unwrap()
        .into_iter()
        .map(|c| {
            let shown = c.label.clone().unwrap_or_else(|| c.name.clone());
            (c.name, shown)
        })
        .collect()
}

fn label_of(engine: &Engine, group: &str, attribute: Attribute) -> String {
    engine
        .group_channels(group)
        .unwrap()
        .into_iter()
        .find(|c| c.attribute == Some(attribute))
        .map(|c| c.label.unwrap_or(c.name))
        .unwrap()
}

fn patch(engine: &mut Engine, types: &[(&FixtureType, u16)]) -> Vec<FixtureId> {
    types
        .iter()
        .enumerate()
        .map(|(i, (t, address))| {
            engine
                .add_fixture(&format!("F{i}"), t, "Standard", 1, *address)
                .unwrap()
        })
        .collect()
}

// @req FR-714, FR-560
#[test]
fn a_shared_raw_channel_is_named_after_the_fixture_definition() {
    let mut engine = Engine::new();
    let par = strobe_par();
    let ids = patch(&mut engine, &[(&par, 1), (&par, 4)]);
    engine.save_group("Front", &ids).unwrap();

    assert_eq!(
        labels(&engine, "Front"),
        vec![
            ("Intensity".to_string(), "Intensity".to_string()),
            ("Raw(2)".to_string(), "Strobe".to_string()),
            ("Red".to_string(), "Red".to_string()),
        ],
        "the name stays the key; the shown name comes from the definition"
    );
    let channels = engine.group_channels("Front").unwrap();
    assert_eq!(channels[0].label, None, "other channels need no shown name");
}

// @req FR-714
#[test]
fn different_names_of_the_same_raw_channel_are_joined() {
    let mut engine = Engine::new();
    let par = strobe_par();
    let other = typed("Shutter par", &[(Intensity, ""), (Raw(2), "Shutter")]);
    let ids = patch(&mut engine, &[(&par, 1), (&other, 4), (&par, 6)]);
    engine.save_group("Front", &ids).unwrap();

    assert_eq!(label_of(&engine, "Front", Raw(2)), "Strobe / Shutter");
}

// @req FR-714
#[test]
fn a_name_taken_by_another_group_channel_gets_its_channel_number() {
    let mut engine = Engine::new();
    let twin = typed(
        "Twin strobe",
        &[
            (Intensity, ""),
            (Raw(2), "Strobe"),
            (Red, ""),
            (Raw(4), "Strobe"),
            (Raw(5), "Red"),
            (Raw(6), "Macro"),
        ],
    );
    let ids = patch(&mut engine, &[(&twin, 1), (&twin, 10)]);
    engine.save_group("Front", &ids).unwrap();

    assert_eq!(label_of(&engine, "Front", Raw(2)), "Strobe (2)");
    assert_eq!(label_of(&engine, "Front", Raw(4)), "Strobe (4)");
    assert_eq!(label_of(&engine, "Front", Raw(5)), "Red (5)");
    assert_eq!(label_of(&engine, "Front", Red), "Red");
    assert_eq!(label_of(&engine, "Front", Raw(6)), "Macro");

    engine.create_group_channel("Front", "Macro").unwrap();
    assert_eq!(
        label_of(&engine, "Front", Raw(6)),
        "Macro (6)",
        "an own channel of that name takes it"
    );
}

// @req FR-714, FR-352, FR-353
#[test]
fn an_offered_raw_channel_has_the_same_name_and_keeps_it_when_added() {
    let mut engine = Engine::new();
    let par = strobe_par();
    let plain = typed("Plain par", &[(Intensity, ""), (Red, "")]);
    let ids = patch(&mut engine, &[(&par, 1), (&plain, 4)]);
    engine.save_group("Front", &ids).unwrap();

    let offered = engine.offered_attributes("Front").unwrap();
    let strobe = offered.iter().find(|o| o.attribute == Raw(2)).unwrap();
    assert_eq!(strobe.label.as_deref(), Some("Strobe"));

    engine.add_group_channel("Front", Raw(2)).unwrap();
    let channels = engine.group_channels("Front").unwrap();
    let added = channels
        .iter()
        .find(|c| c.attribute == Some(Raw(2)))
        .unwrap();
    assert_eq!(added.kind, GroupChannelKind::Added);
    assert_eq!(added.label.as_deref(), Some("Strobe"));
}

// @req FR-714, FR-358, FR-360
#[test]
fn links_and_stored_settings_under_the_former_name_keep_working() {
    let par = strobe_par();
    // A show file written before FR-714: the group channel of the strobe
    // channel is stored under its former name with a changed route.
    let group = serde_json::json!({
        "name": "Front",
        "fixtures": [1, 2],
        "channels": [{
            "name": "Raw(2)",
            "attribute": "Raw:2",
            "routes": [
                {"fixture": 1, "attribute": "Raw:2", "scale": 50.0, "invert": false},
                {"fixture": 2, "attribute": "Raw:2", "scale": 100.0, "invert": false}
            ]
        }]
    });
    let mut source = Engine::new();
    patch(&mut source, &[(&par, 1), (&par, 4)]);
    let project = Project {
        name: "Old show".into(),
        fixture_types: vec![par.clone()],
        fixtures: source.fixtures().to_vec(),
        groups: vec![serde_json::from_value(group).unwrap()],
        ..Project::default()
    };
    let read = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();

    let mut engine = Engine::new();
    engine
        .load_project(&read, Instant::now(), Duration::ZERO)
        .unwrap();
    let channels = engine.group_channels("Front").unwrap();
    let strobe = channels
        .iter()
        .find(|c| c.attribute == Some(Raw(2)))
        .unwrap();
    assert_eq!(strobe.name, "Raw(2)", "the stored name stays the key");
    assert_eq!(strobe.label.as_deref(), Some("Strobe"));
    assert!(strobe.changed, "the stored route is kept");
    assert_eq!(
        strobe.routes[0],
        ChannelRoute {
            fixture: FixtureId(1),
            attribute: Some(Raw(2)),
            scale: 50.0,
            invert: false
        }
    );

    // A control linked to {group: "Front", channel: "Raw(2)"} sends under
    // the former name and still reaches the fixtures through the route.
    let now = Instant::now();
    engine
        .send_group_channel("Fader", "Front", "Raw(2)", Percent(100.0), now)
        .unwrap();
    let universe = engine.frame_at(now).universe(1);
    assert_eq!(universe[4], 255, "strobe of the second par at full");
    assert_eq!(
        universe[1],
        Percent(50.0).to_dmx(),
        "first par scaled to 50 %"
    );
}

// @req FR-714, FR-701
#[test]
fn a_raw_channel_named_like_an_attribute_channel_gets_its_channel_number() {
    let mut engine = Engine::new();
    let wash = typed(
        "Shutter wash",
        &[
            (Intensity, ""),
            (Shutter, ""),
            (Raw(3), "Shutter"),
            (Amber, ""),
        ],
    );
    let ids = patch(&mut engine, &[(&wash, 1), (&wash, 5)]);
    engine.save_group("Front", &ids).unwrap();

    assert_eq!(label_of(&engine, "Front", Shutter), "Shutter");
    assert_eq!(label_of(&engine, "Front", Raw(3)), "Shutter (3)");
    assert_eq!(label_of(&engine, "Front", Amber), "Amber");
}
