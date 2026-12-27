// The converted fixture library stays on the maintainer's computer: the
// committed library holds only dmx-studio's own types (US-710, ADR-0138).

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

use dmx_studio::engine::{FixtureType, Source};
use dmx_studio::library;
use dmx_studio::library_build;
use flate2::Compression;
use flate2::write::GzEncoder;

use crate::common::temp_dir;
use crate::licences::{repository, repository_file};

#[path = "../../library_source.rs"]
mod library_source;

/// The committed built-in library.
const COMMITTED: &str = "server/library/builtin.json.gz";
/// Its largest size (FR-1311).
const MAX_COMMITTED: usize = 64 * 1024;

/// Why `bytes` must not be committed as the built-in library.
fn guard(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_COMMITTED {
        return Err(format!("{COMMITTED} has {} bytes, over 64 KB", bytes.len()));
    }
    for t in library::unpack(bytes)? {
        match &t.source {
            Source::Builtin { library, .. } if library == "dmx-studio" => {}
            source => {
                return Err(format!(
                    "{COMMITTED} holds '{} {}' of {source:?}: only dmx-studio's own types \
                     may be committed",
                    t.manufacturer, t.name
                ));
            }
        }
    }
    Ok(())
}

fn packed(types: &[FixtureType]) -> Vec<u8> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::best());
    gz.write_all(&serde_json::to_vec(types).unwrap()).unwrap();
    gz.finish().unwrap()
}

// @req US-710, FR-1310, FR-1311
#[test]
fn the_committed_library_holds_only_the_types_of_dmx_studio() {
    let bytes = std::fs::read(repository().join(COMMITTED)).unwrap();

    guard(&bytes).unwrap();
}

// @req US-710, FR-1311
#[test]
fn a_converted_type_or_a_large_file_is_refused_by_name() {
    let foreign = FixtureType {
        manufacturer: "Lumo".into(),
        name: "PAR 7".into(),
        source: Source::Builtin {
            library: "Open Fixture Library".into(),
            licence: "MIT".into(),
        },
        ..Default::default()
    };

    let error = guard(&packed(&[foreign])).unwrap_err();

    assert!(error.contains("builtin.json.gz"), "{error}");
    assert!(error.contains("Lumo PAR 7"), "{error}");
    assert!(guard(&vec![0; MAX_COMMITTED + 1]).is_err());
}

// @req US-710, FR-1312
#[test]
fn the_library_build_writes_only_outside_the_repository() {
    let repository = repository();

    for inside in [
        None,
        Some(repository.join("server/library/builtin.json.gz")),
        Some(repository.join("new-folder/library.json.gz")),
        // From `server`, where `cargo test` runs.
        Some(PathBuf::from("library/builtin.json.gz")),
        Some(PathBuf::from("../library.json.gz")),
    ] {
        let refused = library_build::output_path(inside.clone(), &repository);
        assert!(refused.is_err(), "{inside:?} was accepted");
    }

    let outside = temp_dir("library-out").join("new/library.json.gz");
    assert_eq!(
        library_build::output_path(Some(outside.clone()), &repository),
        Ok(outside)
    );
}

// @req US-710, FR-1313
#[test]
fn the_build_embeds_the_file_the_variable_names_else_the_committed_one() {
    let server = Path::new("repo/server");
    let committed = server.join("library/builtin.json.gz");
    let chosen =
        |value: Option<&str>| library_source::library_file(value.map(OsString::from), server);

    assert_eq!(chosen(None), committed);
    assert_eq!(chosen(Some("")), committed);
    assert_eq!(
        chosen(Some("/elsewhere/full.json.gz")),
        Path::new("/elsewhere/full.json.gz")
    );
}

// @req US-710, FR-1313
#[test]
fn the_program_holds_the_library_its_build_was_given() {
    let file = library_source::library_file(
        option_env!("DMX_STUDIO_LIBRARY").map(OsString::from),
        Path::new(env!("CARGO_MANIFEST_DIR")),
    );

    assert!(
        library::BUILTIN_LIBRARY == std::fs::read(&file).unwrap(),
        "{file:?}"
    );
}

// @req FR-1313
#[test]
fn neither_ci_nor_the_release_sets_the_library_variable() {
    for workflow in [".github/workflows/ci.yml", ".github/workflows/release.yml"] {
        assert!(!repository_file(workflow).contains("DMX_STUDIO_LIBRARY"));
    }
}
