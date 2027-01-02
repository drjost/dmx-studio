// An Intensity that is not set stays not set: in what a scene stores, in
// recalls, crossfaders and the project file (US-897, FR-1633, FR-1634).
//
// `unset_controls` of a scene, the names of the faders and knobs it holds as
// "not set", is read and written as JSON. Every fixture has its light on its
// first channel: the red of an RGB par at full red, or the dimmer of a spot.

use std::time::{Duration, Instant};

use crate::common;
use crate::masters::{control_master, start};

use common::fixture_type;
use dmx_studio::engine::Attribute::{Blue, Green, Intensity, Red};
use dmx_studio::engine::{
    Attribute, ChannelRule, Engine, FixtureCopy, FixtureId, FlashTarget, FlowQuery, MasterTarget,
    Percent, Quantise, Scene, ScenePart,
};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, Page, ROWS, RowDrive,
};
use dmx_studio::projects::{self, FORMAT_VERSION, Project};
use serde_json::{Value, json};

const RULES: [ChannelRule; 2] = [ChannelRule::Highest, ChannelRule::Latest];

/// A fixture of the group "All", with the level a fader of its own holds.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Lamp {
    /// RGB without a dimmer: full while nothing sends an Intensity.
    Par(Option<f32>),
    /// With a dimmer, and dark while nothing sends to it.
    Spot,
}
use Lamp::{Par, Spot};

impl Lamp {
    /// The light while the fader "Dim" sends nothing.
    pub(crate) fn rest(self) -> f32 {
        match self {
            Par(held) => held.unwrap_or(100.0),
            Spot => 0.0,
        }
    }

    /// The light while the fader "Dim" stands at `level`.
    fn at(self, level: f32, rule: ChannelRule) -> f32 {
        match (self, rule) {
            (Par(Some(held)), ChannelRule::Highest) => held.max(level),
            _ => level,
        }
    }
}

/// Mixed groups, the par first and the spot first, and pars with different
/// light.
const MIXES: [&[Lamp]; 6] = [
    &[Par(Some(20.0)), Par(Some(20.0)), Spot],
    &[Par(None), Spot],
    &[Spot, Par(Some(20.0))],
    &[Spot, Par(None)],
    &[Par(Some(20.0)), Par(None)],
    &[Par(None), Par(Some(20.0))],
];

pub(crate) struct Rig {
    pub(crate) engine: Engine,
    pub(crate) lamps: Vec<Lamp>,
    pub(crate) ids: Vec<FixtureId>,
    pub(crate) addresses: Vec<usize>,
    /// The faders that hold single lamps.
    pub(crate) own: Vec<Control>,
}

/// The lamps with full red, and the fader "Dim" for the Intensity of all of
/// them, which was never moved. "On" holds "Dim" at 40 %, "Off" holds it as
/// not set; both fade in 2 s.
pub(crate) fn rig(lamps: &[Lamp], rule: ChannelRule) -> Rig {
    let mut engine = Engine::new();
    engine.set_quantise(Quantise::None);
    let mut ids = Vec::new();
    let mut addresses = Vec::new();
    for (i, lamp) in (0u16..).zip(lamps) {
        let (kind, channels): (_, &[Attribute]) = match lamp {
            Par(_) => ("Par", &[Red, Green, Blue]),
            Spot => ("Spot", &[Intensity, Red, Green, Blue]),
        };
        let address = 1 + 10 * i;
        let kind = fixture_type(kind, channels);
        let id = engine
            .add_fixture(&format!("Lamp {i}"), &kind, "Standard", 1, address)
            .unwrap();
        ids.push(id);
        addresses.push(usize::from(address) - 1);
        engine.set_channel_rule(id, Intensity, Some(rule)).unwrap();
    }
    engine.set(&ids, Red, Percent(100.0));
    engine.save_group("All", &ids).unwrap();
    let mut own = Vec::new();
    for (i, (&lamp, &fixture)) in lamps.iter().zip(&ids).enumerate() {
        if let Par(Some(_)) = lamp {
            let mut control = dim(&format!("Own {i}"));
            control.x = 2 + u8::try_from(i).unwrap();
            control.rows[0].target = Link::Fixture { fixture };
            own.push(control);
        }
    }
    engine.set_layout(desk(&own)).unwrap();
    for (i, lamp) in lamps.iter().enumerate() {
        if let &Par(Some(held)) = lamp {
            engine.set_control_level(&format!("Own {i}"), held);
        }
    }
    engine.restore_scenes(vec![on(40.0), off()]);
    Rig {
        engine,
        lamps: lamps.to_vec(),
        ids,
        addresses,
        own,
    }
}

fn row(attribute: Attribute) -> LinkRow {
    LinkRow {
        target: Link::Group { name: "All".into() },
        drive: RowDrive::Attribute { attribute },
        send: 100.0,
    }
}

pub(crate) fn dim(name: &str) -> Control {
    let mut control = Control::new(name, ControlKind::Fader, 1, 1, 1, 3);
    control.rows = vec![row(Intensity)];
    control
}

pub(crate) fn layout(controls: Vec<Control>) -> Layout {
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            controls,
            left_out: Vec::new(),
        }],
    }
}

/// The fader "Dim" beside the `own` faders.
fn desk(own: &[Control]) -> Layout {
    let mut controls = vec![dim("Dim")];
    controls.extend_from_slice(own);
    layout(controls)
}

pub(crate) fn scene_of(json: Value) -> Scene {
    serde_json::from_value(json).unwrap()
}

fn on(level: f32) -> Scene {
    scene_of(json!({"name": "On", "fade_ms": 2000, "values": [], "controls": {"Dim": level}}))
}

fn off() -> Scene {
    scene_of(json!({"name": "Off", "fade_ms": 2000, "values": [], "unset_controls": ["Dim"]}))
}

fn scene(engine: &Engine, name: &str) -> Scene {
    let found = engine.scenes().iter().find(|s| s.name == name);
    found.unwrap_or_else(|| panic!("no scene {name}")).clone()
}

/// What the scene holds for a control.
#[derive(Debug, PartialEq)]
enum Held {
    No,
    Unset,
    At(f32),
}

fn held(engine: &Engine, name: &str, control: &str) -> Held {
    let scene = serde_json::to_value(scene(engine, name)).unwrap();
    let unset = scene["unset_controls"].as_array();
    assert!(
        unset.is_none_or(|u| !u.is_empty()),
        "left out while empty: {scene}"
    );
    let unset = unset.is_some_and(|u| u.contains(&json!(control)));
    #[allow(clippy::cast_possible_truncation)]
    match scene["controls"][control].as_f64() {
        Some(level) => {
            assert!(!unset, "{control} is in both lists: {scene}");
            Held::At(level as f32)
        }
        None if unset => Held::Unset,
        None => Held::No,
    }
}

fn part(name: &str) -> ScenePart {
    ScenePart::Control { name: name.into() }
}

pub(crate) fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

impl Rig {
    /// The light of every fixture at `now`, in percent.
    pub(crate) fn lights(&mut self, now: Instant) -> Vec<f32> {
        self.engine.tick(now);
        let frame = self.engine.frame_at(now);
        let data = frame.universe(1);
        let light = |&a: &usize| f32::from(data[a]) / 2.55;
        self.addresses.iter().map(light).collect()
    }

    /// The lights every 100 ms from `from` until before `until`.
    pub(crate) fn film(&mut self, from: Instant, until: Instant) -> Vec<Vec<f32>> {
        (0..)
            .map(|i| from + ms(100 * i))
            .take_while(|&t| t < until)
            .map(|t| self.lights(t))
            .collect()
    }

    /// The lights from a recall of `scene`, which fades in 2 s, until half a
    /// second after the fade.
    pub(crate) fn recalled(&mut self, scene: &str, start: Instant) -> Vec<Vec<f32>> {
        self.engine.recall_scene(scene, start).unwrap();
        self.film(start, start + ms(2501))
    }

    /// The lights while a crossfader moves to `scene`, in small steps.
    fn crossfaded(&mut self, scene: &str, start: Instant) -> Vec<Vec<f32>> {
        self.engine.set_next_scene(1, Some(scene), start).unwrap();
        let mut seen = vec![self.lights(start)];
        for i in 1..=20u16 {
            let now = start + ms(100 * u64::from(i));
            let to = Percent(f32::from(i) * 5.0);
            self.engine.move_crossfader(1, to, now).unwrap();
            seen.push(self.lights(now));
        }
        seen.extend(self.film(start + ms(2100), start + ms(2601)));
        seen
    }

    fn rest(&self) -> Vec<f32> {
        self.lamps.iter().map(|l| l.rest()).collect()
    }

    fn at(&self, level: f32, rule: ChannelRule) -> Vec<f32> {
        self.lamps.iter().map(|l| l.at(level, rule)).collect()
    }

    /// Why "Dim" is not as a fader that was never moved, if so.
    fn still_sends(&self) -> Option<String> {
        if let Some(level) = self.engine.control_level("Dim") {
            return Some(format!("the fader stands at {level} %"));
        }
        let query = FlowQuery::Fixtures {
            fixtures: self.ids.clone(),
        };
        let report = self.engine.flow(&query, Instant::now());
        let mut sources = report
            .fixtures
            .iter()
            .flat_map(|f| f.channels.iter().map(move |c| (f, c)))
            .flat_map(|(f, c)| c.sources.iter().map(move |s| (f, s)));
        sources
            .find(|(_, s)| s.name == "Dim" && s.changed.is_some())
            .map(|(f, _)| format!("the fader sends to {}", f.name))
    }

    #[track_caller]
    fn assert_not_set(&self, what: &str) {
        assert_eq!(self.still_sends(), None, "{what}");
    }

    #[track_caller]
    pub(crate) fn assert_lights(&mut self, now: Instant, expected: &[f32], what: &str) {
        let seen = self.lights(now);
        assert!(all_near(&seen, expected), "{what}: {seen:.0?}");
    }
}

pub(crate) fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.0
}

fn all_near(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(&a, &b)| near(a, b))
}

/// Why a fixture does not go from its light in `from` straight to that in
/// `to`, without a jump and without leaving the range between them.
pub(crate) fn wrong_fade(film: &[Vec<f32>], from: &[f32], to: &[f32]) -> Option<String> {
    (0..from.len()).find_map(|i| {
        let (from, to) = (from[i], to[i]);
        let seen: Vec<f32> = film.iter().map(|lights| lights[i]).collect();
        let step = (to - from).abs() / 20.0;
        let inside = |l: f32| l >= from.min(to) - 1.0 && l <= from.max(to) + 1.0;
        let wrong = if !near(seen[0], from) {
            "starts elsewhere"
        } else if !seen[seen.len() - 5..].iter().all(|&l| near(l, to)) {
            "ends elsewhere"
        } else if !seen.iter().all(|&l| inside(l)) {
            "leaves the range"
        } else if !seen
            .windows(2)
            .all(|w| (w[1] - w[0]) * (to - from) >= -0.5 * (to - from).abs())
        {
            "turns back"
        } else if !seen
            .windows(2)
            .all(|w| (w[1] - w[0]).abs() <= 4.0 * step + 1.0)
        {
            "jumps"
        } else {
            return None;
        };
        Some(format!("lamp {i}, {from} to {to} %, {wrong}: {seen:.0?}"))
    })
}

/// Fails with every case that is wrong, not only the first.
#[track_caller]
pub(crate) fn assert_none_wrong(wrong: &[String]) {
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// How a scene comes in.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Way {
    Recall,
    Crossfader,
}
pub(crate) const WAYS: [Way; 2] = [Way::Recall, Way::Crossfader];

impl Way {
    pub(crate) fn film(self, rig: &mut Rig, scene: &str, start: Instant) -> Vec<Vec<f32>> {
        match self {
            Way::Recall => rig.recalled(scene, start),
            Way::Crossfader => rig.crossfaded(scene, start),
        }
    }
}

// --- Fades between "not set" and a level ---

fn fades_up(way: Way) {
    let mut wrong = Vec::new();
    for lamps in MIXES {
        for rule in RULES {
            for level in [40.0, 80.0, 10.0] {
                let mut rig = rig(lamps, rule);
                rig.engine.restore_scenes(vec![on(level)]);
                let film = way.film(&mut rig, "On", Instant::now());
                let fault = wrong_fade(&film, &rig.rest(), &rig.at(level, rule));
                wrong.extend(fault.map(|w| format!("{lamps:?}, {rule:?}, to {level} %: {w}")));
                if rig.engine.control_level("Dim") != Some(level) {
                    wrong.push(format!(
                        "{lamps:?}, {rule:?}: the fader is not at {level} %"
                    ));
                }
            }
        }
    }
    assert_none_wrong(&wrong);
}

// @req US-897, FR-1634, FR-1122
#[test]
fn a_recall_of_a_level_moves_each_fixture_from_its_own_light() {
    fades_up(Way::Recall);
}

// @req US-897, FR-1634, FR-1145
#[test]
fn a_crossfader_to_a_level_moves_each_fixture_from_its_own_light() {
    fades_up(Way::Crossfader);
}

fn fades_to_not_set(way: Way) {
    let mut wrong = Vec::new();
    for lamps in MIXES {
        for rule in RULES {
            for level in [40.0, 80.0, 10.0] {
                let what = format!("{lamps:?}, {rule:?}, from {level} %");
                let mut rig = rig(lamps, rule);
                rig.engine.set_control_level("Dim", level);
                let film = way.film(&mut rig, "Off", Instant::now());
                let fault = wrong_fade(&film, &rig.at(level, rule), &rig.rest())
                    .or_else(|| rig.still_sends());
                wrong.extend(fault.map(|w| format!("{what}: {w}")));
            }
        }
    }
    assert_none_wrong(&wrong);
}

// @req US-897, FR-1633, FR-1634, FR-1122
#[test]
fn a_recall_of_not_set_moves_each_fixture_to_the_light_of_the_other_sources() {
    fades_to_not_set(Way::Recall);
}

// @req US-897, FR-1633, FR-1634, FR-1145
#[test]
fn a_crossfader_to_not_set_moves_each_fixture_to_the_light_of_the_other_sources() {
    fades_to_not_set(Way::Crossfader);
}

/// The example of FR-1634: a group fader holds the pars, and "Dim" reaches
/// them and a spot of another group through a row each.
// @req US-897, FR-1633, FR-1634
#[test]
fn pars_held_by_their_group_fader_and_a_dark_spot_each_keep_to_their_range() {
    let mut wrong = Vec::new();
    for way in WAYS {
        for spot_first in [false, true] {
            let lamps = [Par(None), Par(None), Spot];
            let mut rig = rig(&lamps, ChannelRule::Highest);
            let ids = rig.ids.clone();
            rig.engine.save_group("Pars", &ids[..2]).unwrap();
            rig.engine.save_group("Spots", &ids[2..]).unwrap();
            let mut control = dim("Dim");
            control.rows[0].target = Link::Group {
                name: "Pars".into(),
            };
            let mut spots = row(Intensity);
            spots.target = Link::Group {
                name: "Spots".into(),
            };
            control.rows.insert(usize::from(!spot_first), spots);
            rig.engine.set_layout(layout(vec![control])).unwrap();
            let start = Instant::now();
            rig.engine
                .set_group_channel_by_hand("Pars", "Intensity", Percent(20.0), start)
                .unwrap();
            let (rest, full) = ([20.0, 20.0, 0.0], [40.0; 3]);
            let what = format!("{way:?}, spot first: {spot_first}");

            let film = way.film(&mut rig, "On", start);
            let fault = wrong_fade(&film, &rest, &full);
            wrong.extend(fault.map(|w| format!("{what}: {w}")));

            rig.engine.set_control_level("Dim", 40.0);
            let film = rig.recalled("Off", start + ms(4000));
            let fault = wrong_fade(&film, &full, &rest).or_else(|| rig.still_sends());
            wrong.extend(fault.map(|w| format!("{what}, back: {w}")));
        }
    }
    assert_none_wrong(&wrong);
}

// @req US-897, FR-1634, FR-1145
#[test]
fn a_crossfader_moved_back_gives_each_fixture_its_light_again() {
    let lamps = [Par(Some(20.0)), Spot, Par(None)];
    for (next, before) in [("On", None), ("Off", Some(40.0))] {
        let mut rig = rig(&lamps, ChannelRule::Highest);
        if let Some(level) = before {
            rig.engine.set_control_level("Dim", level);
        }
        let now = Instant::now();
        let first = rig.lights(now);
        rig.engine.set_next_scene(1, Some(next), now).unwrap();
        rig.engine.move_crossfader(1, Percent(50.0), now).unwrap();
        let halfway = rig.lights(now);
        rig.engine.move_crossfader(1, Percent(0.0), now).unwrap();

        // 40 % and the light without the fader, half of each.
        let expected = [30.0, 20.0, 70.0];
        assert!(all_near(&halfway, &expected), "{next}: {halfway:.0?}");
        rig.assert_lights(now, &first, &format!("{next}, back at the start"));
    }
}

// @req US-897, FR-1633, FR-1634, FR-1122
#[test]
fn a_fade_that_another_recall_interrupts_goes_on_from_the_light() {
    let lamps = [Par(Some(20.0)), Spot, Par(None)];
    for rule in RULES {
        let mut rig = rig(&lamps, rule);
        let start = Instant::now();
        let mut film = vec![rig.lights(start)];
        // Each recall comes before the one before it has ended.
        for (scene, from, until) in [
            ("On", 0, 1000),
            ("Off", 1000, 1500),
            ("On", 1500, 2500),
            ("Off", 2500, 3500),
            ("On", 3500, 6000),
        ] {
            let at = start + ms(from);
            rig.engine.recall_scene(scene, at).unwrap();
            film.extend(rig.film(at, start + ms(until)));
        }
        rig.assert_lights(start + ms(6000), &[40.0; 3], "at the level");
        let (rest, full) = (rig.rest(), rig.at(40.0, rule));
        for i in 0..lamps.len() {
            let seen: Vec<f32> = film.iter().map(|l| l[i]).collect();
            let (low, high) = (rest[i].min(full[i]), rest[i].max(full[i]));
            assert!(
                seen.iter().all(|l| (low - 1.0..=high + 1.0).contains(l)),
                "{rule:?}, lamp {i} between {low} and {high} %: {seen:.0?}"
            );
            let most = (high - low) / 5.0 + 1.0;
            assert!(
                seen.windows(2).all(|w| (w[1] - w[0]).abs() <= most),
                "{rule:?}, lamp {i} without a jump: {seen:.0?}"
            );
            // Halfway to the level, then back towards the rest: the recall
            // of "not set" turns the light.
            let turned = (seen[15] - seen[10]) * (rest[i] - full[i]);
            assert!(turned > 0.0, "{rule:?}, lamp {i} turns: {seen:.0?}");
        }
        rig.engine.recall_scene("Off", start + ms(6000)).unwrap();
        rig.assert_lights(start + ms(8100), &rest, "not set");
        rig.assert_not_set("after the last recall");
    }
}

// @req US-897, FR-1634, FR-1122
#[test]
fn a_scene_recalled_again_during_its_fade_still_ends_at_its_level() {
    for (scene, before, end) in [
        ("On", None, [40.0; 3]),
        ("Off", Some(40.0), [20.0, 0.0, 100.0]),
    ] {
        let mut rig = rig(&[Par(Some(20.0)), Spot, Par(None)], ChannelRule::Highest);
        if let Some(level) = before {
            rig.engine.set_control_level("Dim", level);
        }
        let start = Instant::now();
        rig.engine.recall_scene(scene, start).unwrap();
        let halfway = rig.lights(start + ms(1000));

        let film = rig.recalled(scene, start + ms(1000));

        assert_eq!(wrong_fade(&film, &halfway, &end), None, "{scene}");
    }
}

// @req US-897, FR-1633, FR-1122
#[test]
fn a_fader_moved_while_it_fades_to_not_set_stays_at_the_hand_position() {
    let mut rig = rig(&[Par(Some(20.0)), Spot, Par(None)], ChannelRule::Highest);
    rig.engine.set_control_level("Dim", 40.0);
    let start = Instant::now();
    rig.engine.recall_scene("Off", start).unwrap();
    rig.assert_lights(start + ms(1000), &[30.0, 20.0, 70.0], "halfway");

    rig.engine.set_control_level("Dim", 60.0);

    for at in [1000, 1500, 2000, 3000] {
        rig.assert_lights(start + ms(at), &[60.0; 3], &format!("at {at} ms"));
    }
    assert_eq!(rig.engine.control_level("Dim"), Some(60.0));
}

// --- Scenes saved while the fader was never moved ---

/// "Scene 1" is saved as the show is, with the fader never moved. "Scene 2"
/// is the same with the fader at 40 %.
fn saved_twice(lamps: &[Lamp], rule: ChannelRule) -> Rig {
    let mut rig = rig(lamps, rule);
    let first = rig.engine.save_scene_as_new(Instant::now()).unwrap();
    assert_eq!(first, "Scene 1");
    let mut second = serde_json::to_value(scene(&rig.engine, "Scene 1")).unwrap();
    second["name"] = json!("Scene 2");
    second["controls"]["Dim"] = json!(40.0);
    second.as_object_mut().unwrap().remove("unset_controls");
    let scenes = [scene(&rig.engine, "Scene 1"), scene_of(second)];
    rig.engine.restore_scenes(scenes.to_vec());
    for name in ["Scene 1", "Scene 2"] {
        rig.engine.set_scene_fade(name, ms(2000)).unwrap();
    }
    rig
}

// @req US-897, FR-1633, FR-1120
#[test]
fn a_recall_of_a_fader_that_was_never_moved_leaves_it_not_set() {
    for lamps in MIXES {
        let mut rig = saved_twice(lamps, ChannelRule::Highest);
        assert_eq!(held(&rig.engine, "Scene 1", "Dim"), Held::Unset);

        let film = rig.recalled("Scene 1", Instant::now());

        let rest = rig.rest();
        assert_eq!(wrong_fade(&film, &rest, &rest), None, "{lamps:?}");
        rig.assert_not_set(&format!("{lamps:?}"));
    }
}

// @req US-897, FR-1633, FR-1634
#[test]
fn the_scene_after_one_with_a_fader_that_was_never_moved_starts_at_the_light() {
    let mut wrong = Vec::new();
    for way in WAYS {
        for lamps in MIXES {
            for rule in RULES {
                let mut rig = saved_twice(lamps, rule);
                let start = Instant::now();
                rig.recalled("Scene 1", start);

                let film = way.film(&mut rig, "Scene 2", start + ms(3000));

                let fault = wrong_fade(&film, &rig.rest(), &rig.at(40.0, rule));
                wrong.extend(fault.map(|w| format!("{way:?}, {lamps:?}, {rule:?}: {w}")));
            }
        }
    }
    assert_none_wrong(&wrong);
}

// @req US-897, FR-1633, FR-1634, FR-1126
#[test]
fn the_default_scene_leaves_a_fader_not_set_for_the_next_recall() {
    let mut wrong = Vec::new();
    for way in WAYS {
        for lamps in MIXES {
            let mut rig = rig(lamps, ChannelRule::Highest);
            let default = json!({"name": "Default", "fade_ms": 0, "values": [], "looks": rig.ids});
            rig.engine
                .restore_scenes(vec![scene_of(default), on(40.0), off()]);
            // The Default scene takes the parts it lacks (FR-1126).
            rig.engine.set_layout(desk(&rig.own)).unwrap();
            if held(&rig.engine, "Default", "Dim") != Held::Unset {
                wrong.push(format!("{lamps:?}: Default does not hold it as not set"));
            }
            let start = Instant::now();
            rig.engine.recall_scene("Default", start).unwrap();
            wrong.extend(
                rig.still_sends()
                    .map(|w| format!("{lamps:?}, Default: {w}")),
            );

            let film = way.film(&mut rig, "On", start + ms(100));

            let fault = wrong_fade(&film, &rig.rest(), &rig.at(40.0, ChannelRule::Highest));
            wrong.extend(fault.map(|w| format!("{way:?}, {lamps:?}: {w}")));

            rig.engine
                .recall_scene("Default", start + ms(5000))
                .unwrap();
            let seen = rig.lights(start + ms(5000));
            if !all_near(&seen, &rig.rest()) {
                wrong.push(format!("{way:?}, {lamps:?}: back to Default: {seen:.0?}"));
            }
            wrong.extend(rig.still_sends().map(|w| format!("{lamps:?}, again: {w}")));
        }
    }
    assert_none_wrong(&wrong);
}

// @req US-897, FR-1633, FR-712
#[test]
fn a_fixture_duplicated_after_the_recall_changes_no_light() {
    for scene in ["Scene 1", "Off"] {
        for lamps in MIXES {
            let mut rig = saved_twice(lamps, ChannelRule::Highest);
            let scenes = [self::scene(&rig.engine, "Scene 1"), off()];
            rig.engine.restore_scenes(scenes.to_vec());
            let start = Instant::now();
            rig.engine.set_scene_fade(scene, Duration::ZERO).unwrap();
            rig.engine.recall_scene(scene, start).unwrap();

            rig.engine
                .duplicate_fixtures(&[FixtureCopy {
                    of: rig.ids[0],
                    name: "Copy".into(),
                    universe: 1,
                    address: 101,
                }])
                .unwrap();

            let rest = rig.rest();
            rig.assert_lights(start, &rest, &format!("{scene}, {lamps:?}"));
            rig.assert_not_set(&format!("{scene}, {lamps:?}"));
        }
    }
}

// @req US-897, FR-1633, FR-1634, FR-1120
#[test]
fn a_fader_moved_after_saving_sends_nothing_after_the_recall() {
    let mut wrong = Vec::new();
    for way in WAYS {
        for lamps in MIXES {
            let mut rig = saved_twice(lamps, ChannelRule::Highest);
            rig.engine.set_control_level("Dim", 60.0);

            let film = way.film(&mut rig, "Scene 1", Instant::now());

            let from = rig.at(60.0, ChannelRule::Highest);
            let fault = wrong_fade(&film, &from, &rig.rest()).or_else(|| rig.still_sends());
            wrong.extend(fault.map(|w| format!("{way:?}, {lamps:?}: {w}")));
        }
    }
    assert_none_wrong(&wrong);
}

// @req US-897, FR-1633, FR-1407
#[test]
fn the_state_slot_keeps_a_fader_not_set() {
    let mut rig = rig(&[Par(Some(20.0)), Spot], ChannelRule::Highest);
    let now = Instant::now();
    rig.engine.save_state(now);
    rig.engine.set_control_level("Dim", 60.0);

    rig.engine.recall_state(now);

    rig.assert_lights(now + ms(100), &[20.0, 0.0], "as when it was saved");
    rig.assert_not_set("after the recall of the state");
}

// @req US-897, FR-1633
#[test]
fn a_knob_and_a_fader_with_intensity_in_a_later_row_are_not_set_too() {
    let mut rig = rig(&[Spot, Par(None)], ChannelRule::Highest);
    let mut knob = Control::new("Knob", ControlKind::Knob, 2, 1, 1, 1);
    knob.rows = vec![row(Intensity)];
    let mut both = Control::new("Both", ControlKind::Fader, 3, 1, 1, 3);
    both.rows = vec![row(Green), row(Intensity)];
    let mut green = Control::new("Green", ControlKind::Fader, 4, 1, 1, 3);
    green.rows = vec![row(Green)];
    rig.engine
        .set_layout(layout(vec![knob, both, green]))
        .unwrap();

    let name = rig.engine.save_scene_as_new(Instant::now()).unwrap();

    assert_eq!(held(&rig.engine, &name, "Knob"), Held::Unset);
    assert_eq!(held(&rig.engine, &name, "Both"), Held::Unset);
    assert_eq!(held(&rig.engine, &name, "Green"), Held::At(0.0));
}

// --- A look without an Intensity (Q-859) ---

/// Two pars and a spot. "Dimmed" sets the Intensity of all of them to 40 %,
/// "Colour" sets only the red of the first par and the spot, "Plain" holds
/// the look of the first par without a value.
pub(crate) fn colours(held: Option<f32>) -> Rig {
    let mut rig = rig(&[Par(held), Spot, Par(None)], ChannelRule::Latest);
    let ids = rig.ids.clone();
    let value = |id: FixtureId, attribute: &str, level: f32| json!({"fixture": id, "attribute": attribute, "level": level});
    let dimmed: Vec<Value> = ids.iter().map(|&i| value(i, "Intensity", 40.0)).collect();
    let red = [value(ids[0], "Red", 100.0), value(ids[1], "Red", 100.0)];
    rig.engine.restore_scenes(vec![
        scene_of(json!({"name": "Dimmed", "fade_ms": 0, "values": dimmed})),
        scene_of(json!({"name": "Colour", "fade_ms": 2000, "values": red})),
        scene_of(json!({"name": "Plain", "fade_ms": 2000, "values": [], "looks": [ids[0]]})),
    ]);
    rig
}

// @req US-897, FR-1633, FR-1634, FR-1121
#[test]
fn a_look_without_an_intensity_ends_the_virtual_one_of_the_scene_before() {
    let mut wrong = Vec::new();
    for way in WAYS {
        for scene in ["Colour", "Plain"] {
            for held in [None, Some(20.0)] {
                let what = format!("{way:?}, {scene}, held {held:?}");
                let mut rig = colours(held);
                let start = Instant::now();
                rig.engine.recall_scene("Dimmed", start).unwrap();
                rig.assert_lights(start, &[40.0; 3], "dimmed");

                let film = way.film(&mut rig, scene, start + ms(100));

                // The dimmer of the spot and the par that the scene does not
                // hold stay (FR-1121).
                let to = [held.unwrap_or(100.0), 40.0, 40.0];
                let fault = wrong_fade(&film, &[40.0; 3], &to);
                wrong.extend(fault.map(|w| format!("{what}: {w}")));
                let saved = rig.engine.save_scene_as_new(Instant::now()).unwrap();
                let saved = self::scene(&rig.engine, &saved);
                let stored: Vec<FixtureId> = saved
                    .values
                    .iter()
                    .filter(|v| v.attribute == Intensity)
                    .map(|v| v.fixture)
                    .collect();
                if stored.contains(&rig.ids[0]) {
                    wrong.push(format!("{what}: a scene saved now stores an Intensity"));
                }
            }
        }
    }
    assert_none_wrong(&wrong);
}

// @req US-897, FR-1633, FR-1634
#[test]
fn a_look_without_an_intensity_interrupts_the_fade_of_the_scene_before() {
    for held in [None, Some(20.0)] {
        let mut rig = colours(held);
        rig.engine.set_scene_fade("Dimmed", ms(2000)).unwrap();
        let start = Instant::now();
        rig.engine.recall_scene("Dimmed", start).unwrap();
        let from = rig.lights(start + ms(1000))[0];
        let rest = held.unwrap_or(100.0);
        assert!(near(from, f32::midpoint(rest, 40.0)), "halfway: {from}");

        let film = rig.recalled("Colour", start + ms(1000));

        let first: Vec<Vec<f32>> = film.iter().map(|l| vec![l[0]]).collect();
        assert_eq!(wrong_fade(&first, &[from], &[rest]), None, "{held:?}");
    }
}

// @req US-897, FR-1633, FR-1121
#[test]
fn a_look_without_an_intensity_leaves_a_fader_it_does_not_hold() {
    let mut rig = colours(None);
    let start = Instant::now();
    rig.engine.recall_scene("Dimmed", start).unwrap();
    rig.engine.set_control_level("Dim", 60.0);

    rig.recalled("Colour", start);

    assert_eq!(rig.engine.control_level("Dim"), Some(60.0));
    rig.assert_lights(start + ms(2600), &[60.0; 3], "the fader");
    let values = &self::scene(&rig.engine, "Dimmed").values;
    assert_eq!(values.len(), 3, "the other scene is not changed");
}

// @req US-897, FR-1633, FR-1606
#[test]
fn a_flash_of_a_look_without_an_intensity_shows_full() {
    let mut rig = colours(None);
    let now = Instant::now();
    rig.engine.recall_scene("Dimmed", now).unwrap();
    let target = FlashTarget::Scene {
        name: "Colour".into(),
    };

    rig.engine.press_flash(1, target.clone()).unwrap();
    assert!(near(rig.lights(now)[0], 100.0), "the par flashes at full");
    rig.engine.release_flash(1, &target);

    rig.assert_lights(now, &[40.0; 3], "released");
}

// --- The part of a scene ---

// @req US-897, FR-1633, FR-1125, FR-1129
#[test]
fn modified_and_save_follow_a_fader_that_is_not_set() {
    let mut rig = rig(&[Par(None)], ChannelRule::Highest);
    let now = Instant::now();
    rig.engine.save_state(now);
    let name = rig.engine.save_scene_as_new(now).unwrap();
    assert_eq!(held(&rig.engine, &name, "Dim"), Held::Unset, "saved");
    rig.engine.set_scene_fade(&name, Duration::ZERO).unwrap();
    rig.engine.recall_scene(&name, now).unwrap();
    assert!(!rig.engine.scene_modified(), "just recalled");

    rig.engine.set_control_level("Dim", 60.0);
    assert!(rig.engine.scene_modified(), "the fader was moved");
    assert!(rig.engine.changed_parts().contains(&part("Dim")));
    rig.engine.recall_scene(&name, now).unwrap();
    assert!(!rig.engine.scene_modified(), "recalled again");

    rig.engine.set_control_level("Dim", 60.0);
    rig.engine.save_current_scene(&[], now).unwrap();
    assert_eq!(held(&rig.engine, &name, "Dim"), Held::At(60.0));
    assert!(!rig.engine.scene_modified(), "saved with the level");

    // The slot takes the fader back to not set; the scene holds 60 %.
    rig.engine.recall_state(now);
    rig.engine.tick(now + ms(5000));
    rig.assert_not_set("the state slot");
    assert!(rig.engine.scene_modified(), "the fader was released");
    assert!(rig.engine.changed_parts().contains(&part("Dim")));
    rig.engine.save_current_scene(&[], now).unwrap();
    assert_eq!(held(&rig.engine, &name, "Dim"), Held::Unset, "saved again");
    assert!(!rig.engine.scene_modified(), "saved as not set");
}

// @req US-897, FR-1633, FR-1134, FR-1147, FR-1121
#[test]
fn a_fader_that_is_not_set_is_added_to_and_removed_from_a_scene() {
    let mut rig = rig(&[Par(None)], ChannelRule::Highest);
    let now = Instant::now();
    let name = rig.engine.save_scene_as_new(now).unwrap();
    rig.engine.set_scene_fade(&name, Duration::ZERO).unwrap();
    assert_eq!(held(&rig.engine, &name, "Dim"), Held::Unset, "saved");

    let dim = part("Dim");
    rig.engine.set_scene_part(&name, &dim, false, now).unwrap();
    assert_eq!(held(&rig.engine, &name, "Dim"), Held::No, "removed");
    rig.engine.set_control_level("Dim", 60.0);
    rig.engine.recall_scene(&name, now).unwrap();
    assert_eq!(rig.engine.control_level("Dim"), Some(60.0), "it stays");

    rig.engine.set_scene_part(&name, &dim, true, now).unwrap();
    assert_eq!(held(&rig.engine, &name, "Dim"), Held::At(60.0), "added");
    rig.engine.set_scene_fade("Off", Duration::ZERO).unwrap();
    rig.engine.recall_scene("Off", now).unwrap();
    rig.engine.set_scene_part(&name, &dim, true, now).unwrap();
    assert_eq!(held(&rig.engine, &name, "Dim"), Held::Unset, "added");

    let ids = rig.ids.clone();
    rig.engine.keep_only_fixtures(&name, &ids).unwrap();
    assert_eq!(held(&rig.engine, &name, "Dim"), Held::No, "only the looks");
}

// @req US-897, FR-1633, FR-1126, FR-1603
#[test]
fn a_renamed_or_deleted_fader_that_is_not_set_is_treated_like_one_with_a_level() {
    for master in [false, true] {
        let mut rig = rig(&[Par(None), Spot], ChannelRule::Highest);
        let mut dims = dim("Dim");
        dims.rows[0].target = Link::Fixture {
            fixture: rig.ids[0],
        };
        rig.engine.set_layout(layout(vec![dims.clone()])).unwrap();
        if master {
            let target = MasterTarget::Fixture {
                fixture: rig.ids[1],
            };
            rig.engine
                .add_master(control_master("Dim", target))
                .unwrap();
        }
        assert_eq!(held(&rig.engine, "Off", "Dim"), Held::Unset, "before");

        dims.name = "Front".into();
        rig.engine.set_layout(layout(vec![dims])).unwrap();

        for scene in ["On", "Off"] {
            assert_eq!(held(&rig.engine, scene, "Dim"), Held::No, "{scene}");
        }
        // What happens to a stored level happens to "not set".
        let level = held(&rig.engine, "On", "Front") != Held::No;
        let unset = held(&rig.engine, "Off", "Front") == Held::Unset;
        assert_eq!(unset, level, "as a master: {master}");

        rig.engine.set_layout(layout(Vec::new())).unwrap();
        for scene in ["On", "Off"] {
            assert_eq!(held(&rig.engine, scene, "Front"), Held::No, "{scene}");
        }
    }
    let mut rig = rig(&[Par(None)], ChannelRule::Highest);
    assert_eq!(held(&rig.engine, "Off", "Dim"), Held::Unset);
    rig.engine.set_layout(layout(Vec::new())).unwrap();
    assert_eq!(held(&rig.engine, "Off", "Dim"), Held::No, "deleted");
}

// --- The project file ---

fn file_of(rig: Rig) -> Vec<u8> {
    let desk = start(rig.engine);
    let state = desk.published("the scenes", |s| s.scenes.iter().any(|s| s.name == "On"));
    projects::to_file(&Project::from_state("Gala", &state)).unwrap()
}

/// The engine of `bytes`; the lamps keep their addresses.
fn opened(bytes: &[u8], lamps: &[Lamp]) -> Rig {
    let project = projects::from_file(bytes).unwrap();
    let mut engine = Engine::new();
    engine
        .open_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();
    Rig {
        ids: engine.fixtures().iter().map(|f| f.id).collect(),
        engine,
        lamps: lamps.to_vec(),
        addresses: (0..lamps.len()).map(|i| 10 * i).collect(),
        own: Vec::new(),
    }
}

// @req US-897, FR-1633, FR-1634
#[test]
fn a_project_keeps_not_set_in_format_6() {
    let lamps = [Par(None), Spot];
    let mut rig = rig(&lamps, ChannelRule::Highest);
    let name = rig.engine.save_scene_as_new(Instant::now()).unwrap();

    let bytes = file_of(rig);

    let file: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!((&file["version"], FORMAT_VERSION), (&json!(6), 6));
    let in_file = |name: &str| {
        let scenes = file["scenes"].as_array().unwrap();
        scenes.iter().find(|s| s["name"] == name).unwrap()
    };
    assert_eq!(in_file(&name)["unset_controls"], json!(["Dim"]));
    assert_eq!(in_file("On").get("unset_controls"), None, "left out");

    // Opening recalls the Default scene, which the show gets with the fader
    // as it is: not set.
    let mut rig = opened(&bytes, &lamps);
    for scene in ["Default", &name, "Off"] {
        assert_eq!(held(&rig.engine, scene, "Dim"), Held::Unset, "{scene}");
    }
    rig.assert_not_set("the opened project");
    let film = rig.recalled("On", Instant::now());
    assert_eq!(wrong_fade(&film, &[100.0, 0.0], &[40.0; 2]), None);
}

/// A scene that 0.2.0 stored with the fader at full acts as stored (Q-860):
/// the fader goes to full and sends it, also to the spot.
// @req US-897, FR-1633
#[test]
fn a_project_without_the_field_keeps_its_stored_levels() {
    let lamps = [Par(None), Spot];
    let mut old = rig(&lamps, ChannelRule::Highest);
    let stored = json!({"name": "Old", "fade_ms": 0, "values": [], "controls": {"Dim": 100.0}});
    old.engine.restore_scenes(vec![on(40.0), scene_of(stored)]);
    let bytes = file_of(old);
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(!text.contains("unset_controls"), "left out while empty");
    // 0.2.0 wrote format 5, whose pages have no size of their own.
    let mut file: Value = serde_json::from_str(&text).unwrap();
    file["version"] = json!(5);
    let bytes = serde_json::to_vec(&file).unwrap();

    let mut rig = opened(&bytes, &lamps);

    assert_eq!(held(&rig.engine, "Old", "Dim"), Held::At(100.0));
    assert_eq!(held(&rig.engine, "On", "Dim"), Held::At(40.0));
    let now = Instant::now();
    rig.engine.recall_scene("Old", now).unwrap();
    assert_eq!(rig.engine.control_level("Dim"), Some(100.0));
    rig.assert_lights(now, &[100.0; 2], "the stored level is sent");
}

// --- Faders that reach only real Intensity channels ---

// @req US-897, FR-1633, FR-1120, FR-1122
#[test]
fn a_fader_of_real_intensities_only_is_stored_and_fades_as_before() {
    for way in WAYS {
        let mut rig = saved_twice(&[Spot, Spot], ChannelRule::Highest);
        assert_eq!(held(&rig.engine, "Scene 1", "Dim"), Held::At(0.0));
        let start = Instant::now();
        rig.recalled("Scene 1", start);
        assert_eq!(rig.engine.control_level("Dim"), Some(0.0), "as stored");

        let up = way.film(&mut rig, "Scene 2", start + ms(3000));
        assert_eq!(wrong_fade(&up, &[0.0; 2], &[40.0; 2]), None, "{way:?}");
        assert!(near(up[10][0], 20.0), "{way:?}, halfway: {up:.0?}");

        rig.engine.set_control_level("Dim", 60.0);
        rig.engine.set_next_scene(1, None, start).unwrap();
        let down = way.film(&mut rig, "Scene 1", start + ms(6000));
        assert_eq!(wrong_fade(&down, &[60.0; 2], &[0.0; 2]), None, "{way:?}");
        assert!(near(down[10][0], 30.0), "{way:?}, halfway: {down:.0?}");
        assert_eq!(rig.engine.control_level("Dim"), Some(0.0), "{way:?}");
    }
}
