//! Builds a full fixture library for local use (ADR-0094, ADR-0138). It
//! never downloads anything: check out the sources at the tags that
//! `server/library/sources.json` names first.
//!
//! ```text
//! git clone --depth 1 --branch <tag> https://github.com/OpenLightingProject/open-fixture-library <dir>/ofl
//! git clone --depth 1 --branch <tag> https://github.com/mcallegari/qlcplus <dir>/qlcplus
//! cargo run --release --manifest-path server/Cargo.toml --example build_library -- \
//!     --ofl <dir>/ofl --qlc <dir>/qlcplus --out <dir>/builtin.json.gz
//! ```
//!
//! `--out <file>` is required and must lie outside the repository; `REPORT.md`
//! with the refused files goes beside the library. A local build embeds the
//! file when `DMX_STUDIO_LIBRARY` names it. `--unpinned` takes the checkouts as
//! they are.

use std::path::{Path, PathBuf};

use dmx_studio::library_build::{self, Sources};

const USAGE: &str =
    "usage: build_library --ofl <checkout> --qlc <checkout> --out <file> [--unpinned]";

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut ofl = None;
    let mut qlc = None;
    let mut out = None;
    let mut unpinned = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let mut folder = || args.next().map(PathBuf::from).ok_or(USAGE);
        match arg.to_str() {
            Some("--ofl") => ofl = Some(folder()?),
            Some("--qlc") => qlc = Some(folder()?),
            Some("--out") => out = Some(folder()?),
            Some("--unpinned") => unpinned = true,
            _ => return Err(USAGE.into()),
        }
    }
    let (Some(ofl), Some(qlc)) = (ofl, qlc) else {
        return Err(USAGE.into());
    };
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let out = library_build::output_path(out, &repository)?;
    let mut sources = Sources::pinned();
    if unpinned {
        sources.ofl.tag = None;
        sources.qlc.tag = None;
    } else {
        sources.ofl.check_tag(&ofl)?;
        sources.qlc.check_tag(&qlc)?;
    }
    let built = library_build::build(&sources, &ofl, &qlc)?;
    let size = library_build::write(&built, &out)?;
    println!(
        "wrote {} ({} types, {size} bytes)",
        out.display(),
        built.types.len()
    );
    Ok(())
}
