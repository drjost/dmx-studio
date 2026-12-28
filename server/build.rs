//! Copies the fixture library to embed into the build folder (ADR-0138): the
//! committed one, or the local one that `DMX_STUDIO_LIBRARY` names.

use std::path::PathBuf;

#[path = "library_source.rs"]
mod library_source;

// @req FR-1313
fn main() {
    let server = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by Cargo"));
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by Cargo"));
    let file = library_source::library_file(std::env::var_os("DMX_STUDIO_LIBRARY"), &server);
    println!("cargo:rerun-if-env-changed=DMX_STUDIO_LIBRARY");
    println!("cargo:rerun-if-changed=library_source.rs");
    println!("cargo:rerun-if-changed={}", file.display());
    let bytes = std::fs::read(&file)
        .unwrap_or_else(|error| panic!("fixture library {}: {error}", file.display()));
    std::fs::write(out.join("builtin.json.gz"), bytes).expect("write the library to embed");
}
