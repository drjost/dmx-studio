// The formula language of the expression device (ADR-0062): the shared table
// of formulas that the client runs too, hostile input, and the budget of
// NFR-055 for evaluations.

use std::time::{Duration, Instant};

use dmx_studio::expression::{Formula, MAX_DEPTH, MAX_LENGTH, Vars, compile};
use serde_json::Value;

fn table() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tests/data/expression-cases.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("shared table")).unwrap()
}

fn vars_of(value: &Value) -> Vars {
    let get = |name: &str, default: f64| value.get(name).and_then(Value::as_f64).unwrap_or(default);
    Vars {
        t: get("t", 0.0),
        beat: get("beat", 0.0),
        i: get("i", 0.0),
        n: get("n", 1.0),
        value: get("value", 0.0),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

/// @req FR-491, FR-492, FR-493, FR-496
#[test]
fn every_valid_formula_of_the_shared_table_gives_its_value() {
    let table = table();
    let cases = table["valid"].as_array().unwrap();
    assert!(cases.len() > 100);
    for case in cases {
        let text = case["formula"].as_str().unwrap();
        let formula = compile(text).unwrap_or_else(|e| panic!("{text:?} was refused: {e}"));
        let result = formula.eval(&vars_of(&case["vars"]));
        match case["expected"].as_f64() {
            Some(want) => assert!(close(result, want), "{text:?} gave {result}, not {want}"),
            None => assert!(!result.is_finite(), "{text:?} gave {result}, not no number"),
        }
    }
}

/// @req FR-494
#[test]
fn every_invalid_formula_of_the_shared_table_gives_its_message() {
    let table = table();
    let cases = table["invalid"].as_array().unwrap();
    assert!(cases.len() > 40);
    for case in cases {
        let text = case["formula"].as_str().unwrap();
        let want = case["error"].as_str().unwrap();
        match compile(text) {
            Ok(_) => panic!("{text:?} was accepted"),
            Err(error) => assert_eq!(error.to_string(), want, "for {text:?}"),
        }
    }
}

/// @req FR-493
#[test]
fn power_binds_tighter_than_a_sign_and_groups_from_the_right() {
    let at = |text: &str| compile(text).unwrap().eval(&Vars::default());
    assert_eq!(at("-2^2"), -4.0);
    assert_eq!(at("2^3^2"), 512.0);
    assert_eq!(at("-2*3"), -6.0);
    assert_eq!(at("1+2*3"), 7.0);
}

/// @req FR-494
#[test]
fn the_limits_are_256_characters_and_32_bracket_levels() {
    assert!(compile(&"0".repeat(MAX_LENGTH)).is_ok());
    assert!(compile(&"0".repeat(MAX_LENGTH + 1)).is_err());
    let nested = |n: usize| format!("{}1{}", "(".repeat(n), ")".repeat(n));
    assert!(compile(&nested(MAX_DEPTH)).is_ok());
    assert!(compile(&nested(MAX_DEPTH + 1)).is_err());
}

/// @req FR-496
#[test]
fn a_formula_without_a_number_gives_no_level_and_others_are_limited() {
    let level = |text: &str| compile(text).unwrap().level(&Vars::default());
    assert_eq!(level("1/0"), None);
    assert_eq!(level("sqrt(-1)"), None);
    assert_eq!(level("2"), Some(1.0));
    assert_eq!(level("-3"), Some(0.0));
    assert_eq!(level("0.25"), Some(0.25));
}

/// @req FR-494, FR-499, NFR-054
#[test]
fn hostile_text_never_panics_and_stays_within_time() {
    // A deterministic stream of strings from the alphabet of the language
    // and from signs outside it.
    let alphabet: Vec<char> = "0123456789.+-*/%^(),  tbeatinvlsPUAOcosqrfmxpwdyz#é\n"
        .chars()
        .collect();
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let start = Instant::now();
    let mut compiled = 0;
    for _ in 0..20_000 {
        let length = (next() % 300) as usize;
        let text: String = (0..length)
            .map(|_| alphabet[(next() % alphabet.len() as u64) as usize])
            .collect();
        if let Ok(formula) = compile(&text) {
            compiled += 1;
            let _ = formula.eval(&Vars {
                t: 1e300,
                beat: f64::NAN,
                i: -1.0,
                n: 0.0,
                value: f64::INFINITY,
            });
        }
    }
    // Real formulas from pieces: they must compile and not panic.
    let pieces = [
        "sin(t)",
        "cos(beat)",
        "noise(t*4)",
        "pow(i,n)",
        "t%0",
        "1/0",
        "sqrt(-1)",
        "clamp(t,1,0)",
        "min(i,n)",
        "abs(value)",
        "floor(t)",
        "2^t",
        "-t^2",
    ];
    for _ in 0..5_000 {
        let mut text = String::new();
        for _ in 0..(next() % 8 + 1) {
            if !text.is_empty() {
                text.push(['+', '-', '*', '/', '%', '^'][(next() % 6) as usize]);
            }
            text.push_str(pieces[(next() % pieces.len() as u64) as usize]);
        }
        if let Ok(formula) = compile(&text) {
            compiled += 1;
            for t in [0.0, 1e300, -1e300, f64::NAN, f64::INFINITY] {
                let _ = formula.level(&Vars {
                    t,
                    beat: t,
                    i: t,
                    n: t,
                    value: t,
                });
            }
        }
    }
    assert!(compiled > 1_000);
    assert!(start.elapsed() < Duration::from_secs(20));
}

/// @req NFR-055
#[test]
fn evaluating_a_formula_for_every_channel_of_four_universes_fits_the_budget() {
    // 2,048 channels at 40 frames per second, ADR-0062: about 82,000
    // evaluations per second. A debug build must do one second's worth in
    // well under one second; a Raspberry Pi 4 in release does it in a
    // small share of that.
    let formula: Formula = compile("0.5 + 0.5*sin(beat/4*TAU + i/n*TAU) * noise(t*4)").unwrap();
    let start = Instant::now();
    let mut sum = 0.0;
    for frame in 0..40 {
        for channel in 0..2_048 {
            let vars = Vars {
                t: f64::from(frame) / 40.0,
                beat: f64::from(frame) / 20.0,
                i: f64::from(channel),
                n: 2_048.0,
                value: 0.5,
            };
            sum += formula.level(&vars).unwrap_or(0.0);
        }
    }
    assert!(sum > 0.0);
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "82,000 evaluations took {:?}",
        start.elapsed()
    );
}
