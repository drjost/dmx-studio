//! Fallback hotspot of a server without a network (US-056). Stubs until
//! US-056 is implemented.

use std::time::Duration;

use crate::engine::EngineError;

/// Name of the Wi-Fi network the server opens.
pub const SSID: &str = "dmx-studio";

/// How long after start the server waits for a network.
pub const WAIT: Duration = Duration::from_secs(120);

/// The settings of the hotspot that the operator can change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HotspotSettings {
    password: String,
}

impl HotspotSettings {
    /// The password that protects the hotspot.
    pub fn password(&self) -> &str {
        &self.password
    }

    /// Sets the password used the next time the hotspot opens.
    pub fn set_password(&mut self, _password: &str) -> Result<(), EngineError> {
        Err(EngineError("not implemented yet".into()))
    }
}

/// Whether the hotspot opens, given whether a network was found and the
/// time since start.
pub fn should_open(_network_found: bool, _since_start: Duration) -> bool {
    false
}

/// Arguments for `nmcli` that open the hotspot.
pub fn nmcli_args(_settings: &HotspotSettings) -> Vec<String> {
    Vec::new()
}
