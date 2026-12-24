// Imports whole public fixture libraries through the real importers and
// writes a local fixture library for testing, with a report of what the
// importers refuse and which channels stay raw (FR-021, FR-023, FR-560).
//
// Ignored by default: it needs checkouts that the repository does not carry.
//
//   git clone --depth 1 https://github.com/OpenLightingProject/open-fixture-library <src>/ofl
//   git clone --depth 1 https://github.com/mcallegari/qlcplus <src>/qlcplus
//   DMX_FIXTURE_SOURCES=<src> DMX_LOCAL_LIBRARY=<out folder> \
//     cargo test --test fixture_corpus -- --ignored --nocapture
//
// <out folder>/builtin.json.gz has the format of server/library/builtin.json.gz;
// <out folder>/REPORT.md lists refusals and raw channel names.

use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use dmx_studio::engine::{Attribute, FixtureType, Source};
use dmx_studio::import;

fn files(folder: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, extension, out);
        } else if path.extension().is_some_and(|e| e == extension) {
            out.push(path);
        }
    }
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

#[derive(Default)]
struct Tally {
    imported: usize,
    refused: Vec<(String, String)>,
    with_raw: usize,
    raw: BTreeMap<String, (usize, HashSet<String>)>,
}

fn import_all(
    tally: &mut Tally,
    types: &mut Vec<FixtureType>,
    seen: &mut HashSet<(String, String)>,
    paths: &[PathBuf],
    from: &Library<'_>,
    manufacturer_of: &dyn Fn(&Path) -> Option<String>,
) -> usize {
    let mut duplicates = 0;
    for path in paths {
        let name = path
            .strip_prefix(from.root)
            .unwrap_or(path)
            .display()
            .to_string();
        let bytes = std::fs::read(path).expect("read a fixture file");
        match import::read(&name, &bytes) {
            Err(refused) => tally.refused.push((name, refused.reason)),
            Ok(mut fixture_type) => {
                if fixture_type.manufacturer.trim().is_empty() {
                    fixture_type.manufacturer = manufacturer_of(path).unwrap_or_default();
                }
                let key = (
                    fixture_type.manufacturer.to_lowercase(),
                    fixture_type.name.to_lowercase(),
                );
                if !seen.insert(key) {
                    duplicates += 1;
                    continue;
                }
                tally.imported += 1;
                let mut has_raw = false;
                for mode in &fixture_type.modes {
                    for (i, attribute) in mode.channels.iter().enumerate() {
                        if let Attribute::Raw(_) = attribute {
                            has_raw = true;
                            let raw = mode.details.get(i).map(|d| d.name.as_str()).unwrap_or("");
                            let entry = tally.raw.entry(function(raw)).or_default();
                            entry.0 += 1;
                            entry.1.insert(name.clone());
                        }
                    }
                }
                if has_raw {
                    tally.with_raw += 1;
                }
                fixture_type.source = Source::Builtin {
                    library: from.name.into(),
                    licence: from.licence.into(),
                };
                types.push(fixture_type);
            }
        }
    }
    duplicates
}

fn report(out: &mut String, title: &str, files: usize, duplicates: usize, tally: &Tally) {
    out.push_str(&format!(
        "\n## {title}\n\n{files} files: {} imported, {} refused, {duplicates} duplicates left out. \
         {} imported types have at least one raw channel.\n",
        tally.imported,
        tally.refused.len(),
        tally.with_raw
    ));
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    for (_, reason) in &tally.refused {
        // The reason without quoted names, so that equal reasons count together.
        let mut general = String::new();
        let mut quoted = false;
        for c in reason.chars() {
            if c == '\'' {
                quoted = !quoted;
                general.push_str(if quoted { "'…" } else { "'" });
            } else if !quoted {
                general.push(c);
            }
        }
        *reasons.entry(general).or_default() += 1;
    }
    if !reasons.is_empty() {
        out.push_str("\n### Refused, by reason\n\n| Files | Reason | Example |\n|---:|---|---|\n");
        let mut sorted: Vec<_> = reasons.into_iter().collect();
        sorted.sort_by_key(|entry| std::cmp::Reverse(entry.1));
        for (reason, count) in sorted {
            let example = tally
                .refused
                .iter()
                .find(|(_, r)| {
                    let head: String = reason.chars().take_while(|&c| c != '\'').collect();
                    r.starts_with(&head)
                })
                .map(|(f, r)| format!("{f}: {r}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "| {count} | {reason} | {} |\n",
                example.replace('|', "/")
            ));
        }
    }
    out.push_str("\n### Raw channels, by function (top 60)\n\n| Channels | Fixtures | Function |\n|---:|---:|---|\n");
    let mut raw: Vec<_> = tally.raw.iter().collect();
    raw.sort_by_key(|entry| std::cmp::Reverse(entry.1.1.len()));
    for (name, (channels, fixtures)) in raw.into_iter().take(60) {
        out.push_str(&format!("| {channels} | {} | {name} |\n", fixtures.len()));
    }
}

/// Where a set of fixture files comes from.
struct Library<'a> {
    root: &'a Path,
    name: &'a str,
    licence: &'a str,
}

#[test]
#[ignore = "needs checkouts of public fixture libraries; see the head of this file"]
// @req FR-021, FR-023, FR-560
fn import_public_fixture_libraries() {
    let sources = PathBuf::from(std::env::var("DMX_FIXTURE_SOURCES").expect("DMX_FIXTURE_SOURCES"));
    let out_folder = PathBuf::from(std::env::var("DMX_LOCAL_LIBRARY").expect("DMX_LOCAL_LIBRARY"));
    std::fs::create_dir_all(&out_folder).expect("create the output folder");

    let ofl_root = sources.join("ofl").join("fixtures");
    let manufacturers: serde_json::Value =
        std::fs::read_to_string(ofl_root.join("manufacturers.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
    let mut ofl_files = Vec::new();
    files(&ofl_root, "json", &mut ofl_files);
    // Redirect files only name the fixture a renamed one moved to.
    ofl_files.retain(|p| {
        p.parent() != Some(ofl_root.as_path())
            && !std::fs::read_to_string(p).is_ok_and(|t| t.contains("\"redirectTo\""))
    });
    ofl_files.sort();
    let qlc_root = sources.join("qlcplus").join("resources").join("fixtures");
    let mut qlc_files = Vec::new();
    files(&qlc_root, "qxf", &mut qlc_files);
    qlc_files.sort();

    let mut types = Vec::new();
    let mut seen = HashSet::new();
    let mut ofl = Tally::default();
    let ofl_dup = import_all(
        &mut ofl,
        &mut types,
        &mut seen,
        &ofl_files,
        &Library {
            root: &ofl_root,
            name: "Open Fixture Library",
            licence: "MIT",
        },
        &|p| {
            let key = p.parent()?.file_name()?.to_str()?;
            Some(
                manufacturers[key]["name"]
                    .as_str()
                    .unwrap_or(key)
                    .to_string(),
            )
        },
    );
    let mut qlc = Tally::default();
    let qlc_dup = import_all(
        &mut qlc,
        &mut types,
        &mut seen,
        &qlc_files,
        &Library {
            root: &qlc_root,
            name: "QLC+",
            licence: "Apache-2.0",
        },
        &|_| None,
    );

    types.sort_by(|a, b| (&a.manufacturer, &a.name).cmp(&(&b.manufacturer, &b.name)));
    let json = serde_json::to_vec(&types).expect("serialise the library");
    let file =
        std::fs::File::create(out_folder.join("builtin.json.gz")).expect("create the library");
    let mut gz = flate2::write::GzEncoder::new(file, flate2::Compression::best());
    gz.write_all(&json).expect("write the library");
    gz.finish().expect("finish the library");

    let mut text = format!(
        "# Local fixture library: import report\n\n{} fixture types in builtin.json.gz \
         (OFL first; a QLC+ type with the same manufacturer and name is left out).\n",
        types.len()
    );
    report(
        &mut text,
        "Open Fixture Library",
        ofl_files.len(),
        ofl_dup,
        &ofl,
    );
    report(&mut text, "QLC+", qlc_files.len(), qlc_dup, &qlc);
    std::fs::write(out_folder.join("REPORT.md"), &text).expect("write the report");
    let mut refused = String::new();
    for (file, reason) in ofl.refused.iter().chain(qlc.refused.iter()) {
        refused.push_str(&format!("{file}\t{reason}\n"));
    }
    std::fs::write(out_folder.join("refused.tsv"), refused).expect("write the refusals");
    println!("{text}");
}
