// The Script step and its formula language (ADR-0111, NFR-071).

use crate::common;

use common::effects::*;
use dmx_studio::effects::{EffectDefinition, LaneType, Runner, StepKind};
use dmx_studio::engine::Engine;
use dmx_studio::expression::{Vars, compile, compile_script};

fn lanes() -> Vec<String> {
    vec!["phase".into(), "size".into()]
}

fn eval(text: &str, beat: f64) -> f64 {
    let vars = Vars {
        beat,
        ..Vars::default()
    };
    compile_script(text, &lanes())
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .eval_with(&vars, &[0.25, 0.5])
}

// @req FR-833
#[test]
fn a_script_formula_reads_lanes_pi_comparisons_and_if() {
    let pan = eval("0.5 + size * 0.25 * cos(phase * 2 * pi)", 0.0);
    assert!((pan - 0.5).abs() < 1e-9, "{pan}");
    assert_eq!(eval("3 > 2 == 1", 0.0), 1.0);
    assert_eq!(eval("1 < 1", 0.0), 0.0);
    assert_eq!(eval("1 <= 1", 0.0), 1.0);
    assert_eq!(eval("1 >= 2", 0.0), 0.0);
    assert_eq!(eval("1 != 2", 0.0), 1.0);
    assert_eq!(eval("if(beat % 1 < 0.1, 1, 0)", 0.05), 1.0);
    assert_eq!(eval("if(beat % 1 < 0.1, 1, 0)", 0.5), 0.0);
    // Only the chosen branch counts.
    assert_eq!(eval("if(0, sqrt(-1), 2)", 0.0), 2.0);
}

// @req FR-833, NFR-071
#[test]
fn a_formula_cannot_name_anything_outside_the_language() {
    for text in [
        "open(\"/etc/passwd\")",
        "std::fs::read(1)",
        "import os",
        "system(1)",
        "size = 1",
        "size; 1",
        "while(1, 1)",
        "unknown",
        "other.size",
    ] {
        let error = compile_script(text, &lanes()).expect_err(text);
        assert!(!error.0.is_empty());
    }
    assert!(
        compile_script("nois(beat)", &lanes())
            .unwrap_err()
            .0
            .contains("nois")
    );
    // The expression device keeps its own words.
    assert!(compile("1 < 2").is_err());
    assert!(compile("pi").is_err());
    // Bounded like every formula.
    let long = "1+".repeat(200) + "1";
    assert!(compile_script(&long, &lanes()).is_err());
}

fn flash(text: &str) -> EffectDefinition {
    definition(
        "Flash",
        vec![input("phase", LaneType::UNIT, 0.25)],
        vec![step(
            1,
            StepKind::Script,
            &[],
            &[formula(add("Dimmer"), text)],
        )],
        &["Dimmer"],
    )
}

// @req FR-832
#[test]
fn a_script_step_maps_its_result_onto_the_lane_and_passes_a_lane_on_no_number() {
    let value = |definition: &EffectDefinition, seconds| {
        let mut runner = Runner::new(definition, 2, &[]).unwrap();
        runner.tempo(60.0);
        runner.step(seconds);
        runner.output(1, "Dimmer").unwrap()
    };
    let on_beat = flash("if(beat % 1 < 0.1, 1, 0)");
    assert_eq!(value(&on_beat, 0.05), 1.0);
    assert_eq!(value(&on_beat, 0.5), 0.0);
    assert_eq!(value(&flash("phase + i / n"), 0.0), 0.75);
    assert_eq!(value(&flash("sqrt(-1)"), 0.0), 0.0);
    // A DMX lane takes 0 to 1 of its range, a Number lane the result as it is.
    let mut dmx = flash("2 * phase");
    dmx.steps[0].writes[0].kind = Some(LaneType::Dmx8);
    assert_eq!(value(&dmx, 0.0), 127.5);
    assert_eq!(value(&flash("5"), 0.0), 5.0);
}

// @req FR-832
#[test]
fn a_refused_formula_keeps_the_last_valid_one_running_and_its_text() {
    let mut engine = Engine::new();
    engine.set_effect_definition(flash("0.5")).unwrap();
    engine
        .set_effect_definition(flash("0.5 * nois(1)"))
        .unwrap();
    let kept = engine.effects().definitions[0].clone();
    let stored = kept.steps[0].writes[0].formula.clone().unwrap();
    assert_eq!(stored.text, "0.5 * nois(1)");
    assert_eq!(stored.last_valid, "0.5");
    assert!(stored.error.unwrap().contains("nois"));
    let mut runner = Runner::new(&kept, 1, &[]).unwrap();
    runner.step(0.025);
    assert_eq!(runner.output(0, "Dimmer"), Some(0.5));
    engine.set_effect_definition(flash("1")).unwrap();
    let fixed = engine.effects().definitions[0].steps[0].writes[0]
        .formula
        .clone();
    assert_eq!(fixed.unwrap().error, None);
}
