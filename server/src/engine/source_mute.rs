//! The mute of a Live control, kept with the control in the show, apart from
//! the mute of fixtures and from the scenes.

use std::collections::BTreeSet;

use super::{Engine, EngineError};
use crate::layouts::Layout;

impl Engine {
    /// Mutes or unmutes every placement of a button, scene list or colour
    /// row, whose presses the devices then ignore.
    // @req FR-1466
    pub fn set_control_mute(&mut self, name: &str, on: bool) -> Result<(), EngineError> {
        let mut found = false;
        for control in self
            .layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
            .filter(|c| c.name == name && c.can_mute())
        {
            control.muted = on;
            found = true;
        }
        if found {
            Ok(())
        } else {
            Err(EngineError(format!(
                "there is no button, scene list or colour row '{name}'"
            )))
        }
    }

    /// An edit of a layout does not change the mute of its controls, which
    /// only "M" does.
    // @req FR-1466
    pub(super) fn keep_control_mutes(&self, layout: &mut Layout) {
        let muted: BTreeSet<&str> = self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .filter(|c| c.muted)
            .map(|c| c.name.as_str())
            .collect();
        for control in layout.pages.iter_mut().flat_map(|p| &mut p.controls) {
            control.muted = control.can_mute() && muted.contains(control.name.as_str());
        }
    }
}
