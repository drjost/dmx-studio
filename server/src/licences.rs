//! What is passed on with the program (US-709): the licences of its third-party
//! code and fonts, built in from `THIRD_PARTY_LICENSES.txt` and shown under
//! Settings > About (ADR-0139).
//!
//! The file is written by `tools/third_party_licences.py`; CI and the release
//! workflow check it, and the release workflow packs it.

// Met outside the code, checked by the tests of US-712: the allow list of the
// dependency review (ci.yml), LICENSE and the manifests, the README and the
// architecture description.
// @req FR-1308, FR-1314, FR-1315, FR-1316, FR-1317

use serde::Serialize;
use ts_rs::TS;

/// The third-party notices of this build.
// @req FR-1303, FR-1304, FR-1305, FR-1306, FR-1307
pub const THIRD_PARTY_NOTICES: &str = include_str!("../../THIRD_PARTY_LICENSES.txt");

/// What Settings > About shows.
#[derive(Clone, Debug, Serialize, TS)]
#[ts(export)]
pub struct About {
    pub version: &'static str,
    pub notices: &'static str,
}

/// The version and the notices of this build.
// @req FR-1309
pub fn about() -> About {
    About {
        version: crate::VERSION,
        notices: THIRD_PARTY_NOTICES,
    }
}
