// The fixture library file next to the program or in the data folder
// (FR-1580, FR-1581).

use std::io::Write;
use std::path::Path;

use dmx_studio::engine::{FixtureType, Mode, Source};
use dmx_studio::library::{self, LIBRARY_FILE};
use dmx_studio::store::ProjectStore;
use flate2::Compression;
use flate2::write::GzEncoder;

use crate::common::temp_dir;

fn fixture_type(manufacturer: &str, name: &str, mode: &str) -> FixtureType {
    FixtureType {
        manufacturer: manufacturer.into(),
        name: name.into(),
        modes: vec![Mode {
            name: mode.into(),
            channels: vec![dmx_studio::engine::Attribute::Intensity],
            ..Default::default()
        }],
        source: Source::Builtin {
            library: "Open Fixture Library".into(),
            licence: "MIT".into(),
        },
        ..Default::default()
    }
}

/// Writes a library file as `build_library` does into `folder`.
fn write_library(folder: &Path, types: &[FixtureType]) {
    let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
    gz.write_all(&serde_json::to_vec(types).unwrap()).unwrap();
    std::fs::write(folder.join(LIBRARY_FILE), gz.finish().unwrap()).unwrap();
}

fn names(types: &[FixtureType]) -> Vec<&str> {
    types.iter().map(|t| t.name.as_str()).collect()
}

// @req US-881, FR-1580
#[test]
fn the_file_in_the_program_folder_or_the_data_folder_adds_its_types() {
    for in_program in [true, false] {
        let program = temp_dir("lib-program");
        let data = temp_dir("lib-data");
        let folder = if in_program { &program } else { &data };
        write_library(folder, &[fixture_type("Lumo", "PAR 7", "1 channel")]);

        let (types, line) = library::read_file(&program, &data).expect("readable");

        assert_eq!(names(&types), ["PAR 7"]);
        let file = folder.join(LIBRARY_FILE);
        assert_eq!(
            line,
            format!("Fixture library: loaded {} (1 type)", file.display())
        );
    }
}

// @req US-881, FR-1580
#[test]
fn the_program_folder_wins() {
    let program = temp_dir("lib-program");
    let data = temp_dir("lib-data");
    write_library(&program, &[fixture_type("Lumo", "Program", "1 channel")]);
    write_library(&data, &[fixture_type("Lumo", "Data", "1 channel")]);

    let (types, _) = library::read_file(&program, &data).expect("readable");

    assert_eq!(names(&types), ["Program"]);
}

// @req US-881, FR-1580
#[test]
fn without_a_file_the_library_is_built_in_only_and_none_is_created() {
    let program = temp_dir("lib-program");
    let data = temp_dir("lib-data");

    let (types, line) = library::read_file(&program, &data).expect("no error");

    assert!(types.is_empty());
    assert_eq!(
        line,
        format!(
            "Fixture library: built-in only (no fixture-library.json.gz in {} or {})",
            program.display(),
            data.display()
        )
    );
    assert!(!program.join(LIBRARY_FILE).exists());
    assert!(!data.join(LIBRARY_FILE).exists());
}

// @req US-881, FR-1580
#[test]
fn invalid_types_of_the_file_are_left_out_and_counted() {
    let program = temp_dir("lib-program");
    let data = temp_dir("lib-data");
    let mut no_channels = fixture_type("Lumo", "Empty", "0 channels");
    no_channels.modes[0].channels.clear();
    write_library(
        &program,
        &[fixture_type("Lumo", "PAR 7", "1 channel"), no_channels],
    );

    let (types, line) = library::read_file(&program, &data).expect("readable");

    assert_eq!(names(&types), ["PAR 7"]);
    let file = program.join(LIBRARY_FILE);
    assert_eq!(
        line,
        format!(
            "Fixture library: loaded {} (1 type, 1 invalid left out)",
            file.display()
        )
    );
}

// @req US-881, FR-1581
#[test]
fn a_damaged_file_is_named_with_the_reason() {
    let program = temp_dir("lib-program");
    let data = temp_dir("lib-data");
    std::fs::write(data.join(LIBRARY_FILE), b"not a library").unwrap();

    let line = library::read_file(&program, &data).expect_err("damaged");

    let file = data.join(LIBRARY_FILE);
    let reason = library::unpack(b"not a library").unwrap_err();
    assert_eq!(
        line,
        format!(
            "Fixture library: built-in only ({} cannot be read: {reason})",
            file.display()
        )
    );
}

// @req US-881, FR-1580
#[test]
fn the_types_of_the_file_are_listed_once_beside_the_built_in_ones() {
    let builtin = library::builtin();
    let mut twice = builtin[0].clone();
    twice.modes[0].name = "from the file".into();
    let added = fixture_type("Lumo", "PAR 7", "1 channel");
    let mut store = ProjectStore::open(&temp_dir("lib-show").join("show.db")).unwrap();

    store.set_library_file(vec![twice, added.clone(), added.clone()]);
    let types = store.library();

    assert_eq!(types.len(), builtin.len() + 1);
    assert_eq!(types[..builtin.len()], builtin[..]);
    assert_eq!(types[builtin.len()], added);
}

// @req US-881, FR-1580
#[test]
fn the_types_of_the_file_are_read_only_and_not_kept_in_the_show() {
    let show = temp_dir("lib-show").join("show.db");
    let added = fixture_type("Lumo", "PAR 7", "1 channel");
    let mut store = ProjectStore::open(&show).unwrap();
    store.set_library_file(vec![added.clone()]);

    assert!(store.delete_fixture_type(&added.key()).is_err());
    drop(store);

    let store = ProjectStore::open(&show).unwrap();
    assert!(!store.library().contains(&added));
}
