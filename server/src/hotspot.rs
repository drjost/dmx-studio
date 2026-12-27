//! Fallback hotspot of a server without a network (US-056): when no network
//! is found 2 minutes after start, the server opens its own Wi-Fi through
//! NetworkManager (`nmcli`) on Raspberry Pi OS and Debian.

use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::engine::EngineError;

/// Name of the Wi-Fi network the server opens.
pub const SSID: &str = "dmx-studio";

/// How long after start the server waits for a network.
pub const WAIT: Duration = Duration::from_secs(120);

/// The password until the operator changes it.
pub const DEFAULT_PASSWORD: &str = "dmx-studio";

/// WPA2 needs at least 8 characters.
const MIN_PASSWORD: usize = 8;
/// WPA2 accepts at most 63 characters.
const MAX_PASSWORD: usize = 63;

/// Name of the NetworkManager connection of the hotspot.
pub const CONNECTION: &str = "dmx-studio-hotspot";

/// The settings of the hotspot that the operator can change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotspotSettings {
    password: String,
}

impl Default for HotspotSettings {
    fn default() -> Self {
        Self {
            password: DEFAULT_PASSWORD.to_string(),
        }
    }
}

impl HotspotSettings {
    /// The password that protects the hotspot.
    pub fn password(&self) -> &str {
        &self.password
    }

    /// Sets the password used the next time the hotspot opens; a password
    /// WPA2 does not accept is refused and the old one stays.
    // @req FR-139
    pub fn set_password(&mut self, password: &str) -> Result<(), EngineError> {
        let length = password.chars().count();
        if !(MIN_PASSWORD..=MAX_PASSWORD).contains(&length) || !password.is_ascii() {
            return Err(EngineError(format!(
                "the hotspot password needs {MIN_PASSWORD} to {MAX_PASSWORD} letters, digits or signs without accents"
            )));
        }
        self.password = password.to_string();
        Ok(())
    }
}

/// Whether the hotspot opens, given whether a network was found and the
/// time since start.
// @req FR-138
pub fn should_open(network_found: bool, since_start: Duration) -> bool {
    !network_found && since_start >= WAIT
}

/// Arguments for `nmcli` that create the hotspot connection: an access point
/// named `dmx-studio`, protected by WPA2 with the password, that shares its
/// address with the devices that join.
// @req FR-138, FR-139
pub fn nmcli_args(settings: &HotspotSettings) -> Vec<String> {
    [
        "connection",
        "add",
        "type",
        "wifi",
        "ifname",
        "*",
        "con-name",
        CONNECTION,
        "autoconnect",
        "no",
        "ssid",
        SSID,
        "mode",
        "ap",
        "ipv4.method",
        "shared",
        "wifi-sec.key-mgmt",
        "wpa-psk",
        "wifi-sec.psk",
        settings.password(),
    ]
    .iter()
    .map(|a| a.to_string())
    .collect()
}

/// Whether NetworkManager reports a network; `None` without NetworkManager.
fn network_found() -> Option<bool> {
    let output = Command::new("nmcli")
        .args(["networking", "connectivity", "check"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim() != "none")
}

fn nmcli(args: &[String]) -> bool {
    Command::new("nmcli")
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}

/// Waits [`WAIT`] after start, then opens the hotspot if NetworkManager finds
/// no network; `settings` is read only then, so a password changed in the
/// meantime is used. Does nothing where NetworkManager is missing.
// @req FR-138, FR-139
pub fn watch(settings: impl FnOnce() -> HotspotSettings + Send + 'static) {
    let _ = thread::Builder::new()
        .name("hotspot".into())
        .spawn(move || {
            // @req NFR-106
            crate::threads::lower_priority();
            thread::sleep(WAIT);
            let Some(found) = network_found() else {
                return;
            };
            if !should_open(found, WAIT) {
                return;
            }
            let settings = settings();
            let _ = nmcli(&["connection".into(), "delete".into(), CONNECTION.into()]);
            if nmcli(&nmcli_args(&settings))
                && nmcli(&["connection".into(), "up".into(), CONNECTION.into()])
            {
                println!("no network found: Wi-Fi '{SSID}' is open");
            } else {
                eprintln!("no network found, and the Wi-Fi '{SSID}' could not be opened");
            }
        });
}
