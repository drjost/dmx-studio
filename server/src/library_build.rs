//! Builds a fixture library from checkouts of Open Fixture Library and QLC+
//! through the server's importers (ADR-0094). The result stays on the
//! maintainer's computer: it never goes into git or a release (ADR-0138). The
//! server itself never calls this; `examples/build_library.rs` does.

use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::Compression;
use flate2::write::GzEncoder;
use serde::Deserialize;

use crate::engine::{Attribute, FixtureType, Source};
use crate::import;

/// NFR-031: the built-in library adds at most 50 MB to the installed server.
const MAX_BYTES: usize = 50 * 1024 * 1024;

/// One source of the built-in library, as `library/sources.json` lists it.
#[derive(Clone, Debug, Deserialize)]
pub struct SourceList {
    pub library: String,
    pub repository: String,
    pub licence: String,
    /// The release tag, pinned before a release build.
    pub tag: Option<String>,
}

impl SourceList {
    /// Whether the checkout in `folder` is at the pinned tag.
    pub fn check_tag(&self, folder: &Path) -> Result<(), String> {
        let Some(tag) = &self.tag else {
            return Err(format!(
                "server/library/sources.json pins no tag for {}",
                self.library
            ));
        };
        let output = Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(["tag", "--points-at", "HEAD"])
            .output()
            .map_err(|e| format!("cannot run git: {e}"))?;
        let tags = String::from_utf8_lossy(&output.stdout);
        if output.status.success() && tags.lines().any(|t| t == tag) {
            Ok(())
        } else {
            Err(format!(
                "{} is not a checkout of {} at the tag {tag}",
                folder.display(),
                self.library
            ))
        }
    }
}

/// The checked-in list of the sources.
#[derive(Clone, Debug, Deserialize)]
pub struct Sources {
    pub ofl: SourceList,
    pub qlc: SourceList,
}

impl Sources {
    /// The list of `library/sources.json`.
    pub fn pinned() -> Sources {
        serde_json::from_str(include_str!("../library/sources.json"))
            .expect("library/sources.json is checked in and valid")
    }
}

/// A built library and the report of the build.
#[derive(Debug)]
pub struct Built {
    pub types: Vec<FixtureType>,
    pub report: String,
}

/// Imports every fixture file of the checkouts `ofl` and `qlc`. One type per
/// manufacturer and name is kept, the one of Open Fixture Library first.
// @req FR-175
pub fn build(sources: &Sources, ofl: &Path, qlc: &Path) -> Result<Built, String> {
    let ofl_root = ofl.join("fixtures");
    let ofl_files = fixture_files(&ofl_root, "json")?;
    let manufacturers = manufacturers(&ofl_root)?;
    let qlc_root = qlc.join("resources").join("fixtures");
    let qlc_files = fixture_files(&qlc_root, "qxf")?;

    let mut types = Vec::new();
    let mut seen = HashSet::new();
    let mut sections = String::new();
    let tally = import_all(
        &ofl_root,
        &ofl_files,
        &sources.ofl,
        &mut seen,
        &mut types,
        |p| {
            let key = folder_name(p)?;
            let name = manufacturers[key]["name"].as_str().unwrap_or(key);
            Some(name.to_string())
        },
    );
    tally.report(&sources.ofl, &mut sections);
    let tally = import_all(
        &qlc_root,
        &qlc_files,
        &sources.qlc,
        &mut seen,
        &mut types,
        |p| Some(folder_name(p)?.replace('_', " ")),
    );
    tally.report(&sources.qlc, &mut sections);

    types.sort_by(|a, b| (&a.manufacturer, &a.name).cmp(&(&b.manufacturer, &b.name)));
    let report = format!(
        "# Built-in fixture library: build report\n\n{} fixture types (Open Fixture Library \
         first; a QLC+ type with the same manufacturer and name is left out).\n{sections}",
        types.len()
    );
    Ok(Built { types, report })
}

/// Where the library build may write: `out` if it is given and lies outside
/// the working tree `repository`, so that no converted library is committed.
// @req FR-1312
pub fn output_path(out: Option<PathBuf>, repository: &Path) -> Result<PathBuf, String> {
    let Some(out) = out else {
        return Err("give the file to write with --out, outside the repository".into());
    };
    let failed = |e: std::io::Error| format!("cannot resolve {}: {e}", out.display());
    let absolute = std::path::absolute(&out).map_err(failed)?;
    // The deepest folder that exists is resolved, the rest does not exist yet.
    let existing = absolute
        .ancestors()
        .find(|p| p.exists())
        .ok_or_else(|| format!("cannot resolve {}", out.display()))?;
    let resolved = existing.canonicalize().map_err(failed)?;
    if resolved.starts_with(repository.canonicalize().map_err(failed)?) {
        return Err(format!(
            "{} is inside the repository; a converted library must not be committed",
            out.display()
        ));
    }
    Ok(out)
}

/// Writes the library as gzip JSON to `out` and the report as `REPORT.md`
/// beside it, and gives the size of the library in bytes.
// @req NFR-031
pub fn write(built: &Built, out: &Path) -> Result<usize, String> {
    let failed = |e: std::io::Error| format!("cannot write {}: {e}", out.display());
    let json = serde_json::to_vec(&built.types).map_err(|e| e.to_string())?;
    // The header carries no time, so equal input gives an equal file.
    let mut gz = GzEncoder::new(Vec::new(), Compression::best());
    gz.write_all(&json).map_err(failed)?;
    let bytes = gz.finish().map_err(failed)?;
    if bytes.len() > MAX_BYTES {
        return Err(format!(
            "the library has {} bytes, more than NFR-031 allows ({MAX_BYTES})",
            bytes.len()
        ));
    }
    if let Some(folder) = out.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    std::fs::write(out, &bytes).map_err(failed)?;
    std::fs::write(out.with_file_name("REPORT.md"), &built.report).map_err(failed)?;
    Ok(bytes.len())
}

/// The fixture files under `root`, sorted. Without any the sources are
/// incomplete.
fn fixture_files(root: &Path, extension: &str) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let failed = |e: std::io::Error| format!("cannot read {}: {e}", folder.display());
        for entry in std::fs::read_dir(&folder).map_err(failed)? {
            let path = entry.map_err(failed)?.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == extension)
                // Fixtures are in the folders of their manufacturers.
                && folder != root
                && !is_redirect(&path)
            {
                files.push(path);
            }
        }
    }
    if files.is_empty() {
        return Err(format!(
            "no .{extension} fixture file under {}",
            root.display()
        ));
    }
    files.sort();
    Ok(files)
}

/// An Open Fixture Library file that only names the fixture a renamed one
/// moved to.
fn is_redirect(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "json")
        && std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .is_some_and(|v| v.get("redirectTo").is_some())
}

/// The manufacturer names of Open Fixture Library by their folder.
fn manufacturers(root: &Path) -> Result<serde_json::Value, String> {
    let path = root.join("manufacturers.json");
    let failed = |e: String| format!("cannot read {}: {e}", path.display());
    let text = std::fs::read_to_string(&path).map_err(|e| failed(e.to_string()))?;
    serde_json::from_str(&text).map_err(|e| failed(e.to_string()))
}

fn folder_name(path: &Path) -> Option<&str> {
    path.parent()?.file_name()?.to_str()
}

/// What happened to the files of one source.
#[derive(Default)]
struct Tally {
    files: usize,
    imported: usize,
    duplicates: usize,
    /// File and reason.
    refused: Vec<(String, String)>,
    with_raw: usize,
    /// Function of a raw channel to its channels and fixtures.
    raw: BTreeMap<String, (usize, HashSet<String>)>,
}

fn import_all(
    root: &Path,
    paths: &[PathBuf],
    from: &SourceList,
    seen: &mut HashSet<(String, String)>,
    types: &mut Vec<FixtureType>,
    manufacturer_of: impl Fn(&Path) -> Option<String>,
) -> Tally {
    let mut tally = Tally {
        files: paths.len(),
        ..Tally::default()
    };
    for path in paths {
        let name = path
            .strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string()
            .replace('\\', "/");
        let read = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| import::read(&name, &bytes).map_err(|refused| refused.reason));
        let mut fixture_type = match read {
            Ok(fixture_type) => fixture_type,
            Err(reason) => {
                tally.refused.push((name, reason));
                continue;
            }
        };
        if fixture_type.manufacturer.is_empty() {
            fixture_type.manufacturer = manufacturer_of(path).unwrap_or_default();
        }
        let key = (
            fixture_type.manufacturer.to_lowercase(),
            fixture_type.name.to_lowercase(),
        );
        if !seen.insert(key) {
            tally.duplicates += 1;
            continue;
        }
        tally.imported += 1;
        tally.count_raw(&name, &fixture_type);
        fixture_type.source = Source::Builtin {
            library: from.library.clone(),
            licence: from.licence.clone(),
        };
        types.push(fixture_type);
    }
    tally
}

/// A raw channel name reduced to its function: lower case, without
/// numbers, "fine" and punctuation, so that "Strobe 1" and "strobe" count once.
fn function(name: &str) -> String {
    let lower = name.to_lowercase().replace("fine", "");
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        "(no name)".into()
    } else {
        words.join(" ")
    }
}

impl Tally {
    fn count_raw(&mut self, file: &str, fixture_type: &FixtureType) {
        let mut has_raw = false;
        for mode in &fixture_type.modes {
            for (attribute, detail) in mode.channels.iter().zip(&mode.details) {
                if let Attribute::Raw(_) = attribute {
                    has_raw = true;
                    let entry = self.raw.entry(function(&detail.name)).or_default();
                    entry.0 += 1;
                    entry.1.insert(file.to_string());
                }
            }
        }
        self.with_raw += usize::from(has_raw);
    }

    /// Appends the section of the source `from` to the report.
    fn report(&self, from: &SourceList, out: &mut String) {
        out.push_str(&format!(
            "\n## {} ({}, tag {})\n\n{} files: {} imported, {} refused, {} duplicates left out. \
             {} imported types have at least one raw channel.\n",
            from.library,
            from.licence,
            from.tag.as_deref().unwrap_or("not pinned"),
            self.files,
            self.imported,
            self.refused.len(),
            self.duplicates,
            self.with_raw
        ));
        if !self.refused.is_empty() {
            out.push_str("\n### Refused\n\n| File | Reason |\n|---|---|\n");
            for (file, reason) in &self.refused {
                out.push_str(&format!("| {file} | {} |\n", reason.replace('|', "/")));
            }
        }
        if !self.raw.is_empty() {
            out.push_str(
                "\n### Raw channels, by function (top 60)\n\n\
                 | Channels | Fixtures | Function |\n|---:|---:|---|\n",
            );
            let mut raw: Vec<_> = self.raw.iter().collect();
            raw.sort_by_key(|entry| std::cmp::Reverse(entry.1.1.len()));
            for (name, (channels, fixtures)) in raw.into_iter().take(60) {
                out.push_str(&format!("| {channels} | {} | {name} |\n", fixtures.len()));
            }
        }
    }
}
