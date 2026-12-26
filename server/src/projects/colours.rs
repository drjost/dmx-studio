//! Opening shows that referred to "palette + colour" (FR-952, ADR-0121).

use std::collections::{BTreeSet, HashMap};

use super::v1;
use crate::engine::{Rgb, Step};

/// The colour of a colour of a palette of the file.
fn find(palettes: &[v1::Palette], palette: &str, colour: &str) -> Option<Rgb> {
    let found = palettes
        .iter()
        .find(|p| p.name == palette)?
        .colours
        .iter()
        .find(|c| c.name == colour)?;
    Some(Rgb {
        red: found.red,
        green: found.green,
        blue: found.blue,
    })
}

/// The palette that most references use; the first of several, and of none.
fn most_used(file: &v1::File) -> Option<String> {
    let mut uses: HashMap<&str, usize> = HashMap::new();
    let scenes = file
        .scenes
        .iter()
        .flat_map(|s| &s.colours)
        .filter_map(|c| c.palette.as_deref());
    let steps = file
        .effects
        .iter()
        .flat_map(|e| &e.definitions)
        .flat_map(|d| &d.steps)
        .flat_map(|s| &s.colours)
        .filter_map(|c| match c {
            Step::Palette(reference) => Some(reference.palette.as_str()),
            _ => None,
        });
    for palette in scenes.chain(steps) {
        *uses.entry(palette).or_default() += 1;
    }
    let count = |p: &v1::Palette| uses.get(p.name.as_str()).copied().unwrap_or(0);
    file.palettes
        .iter()
        .rev()
        .max_by_key(|p| count(p))
        .map(|p| p.name.clone())
}

/// Turns the references of an older file into colour names, or into fixed
/// colours where the master palette shows another colour, so that the output
/// stays as it was; returns one message per reference turned into a value.
// @req FR-952
pub(super) fn to_names(file: &mut v1::File) -> Vec<String> {
    if file.colour_names.is_empty() {
        for colour in file.palettes.iter().flat_map(|p| &p.colours) {
            if !file.colour_names.contains(&colour.name) {
                file.colour_names.push(colour.name.clone());
            }
        }
    }
    if file.master_palette.is_none() {
        file.master_palette = most_used(file);
    }
    let master = file.master_palette.clone().unwrap_or_default();
    let palettes = &file.palettes;
    let same = |palette: &str, colour: &str| {
        find(palettes, palette, colour)
            .is_some_and(|old| find(palettes, &master, colour) == Some(old))
    };
    let mut fixed = BTreeSet::new();
    for scene in &mut file.scenes {
        // The scene stores the values it showed; a reference that goes away
        // leaves them.
        scene.colours.retain(|reference| {
            let Some(palette) = &reference.palette else {
                return true;
            };
            let keep = same(palette, &reference.colour);
            if !keep && find(palettes, palette, &reference.colour).is_some() {
                fixed.insert(format!(
                    "the colour '{palette} / {}' of the scene '{}' is now a fixed colour",
                    reference.colour, scene.name
                ));
            }
            keep
        });
    }
    for definition in file.effects.iter_mut().flat_map(|e| &mut e.definitions) {
        for step in &mut definition.steps {
            step.colours = std::mem::take(&mut step.colours)
                .into_iter()
                .filter_map(|colour| {
                    let Step::Palette(reference) = &colour else {
                        return Some(colour);
                    };
                    if same(&reference.palette, &reference.colour) {
                        return Some(Step::Name(reference.colour.clone()));
                    }
                    let value = find(palettes, &reference.palette, &reference.colour)?;
                    fixed.insert(format!(
                        "the colour '{} / {}' of the effect '{}' is now a fixed colour",
                        reference.palette, reference.colour, definition.name
                    ));
                    Some(Step::Colour(value))
                })
                .collect();
        }
    }
    fixed.into_iter().collect()
}
