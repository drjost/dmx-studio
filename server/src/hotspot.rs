//! Fallback hotspot of a server without a network (US-056): when no network
//! is found 2 minutes after start, the server opens its own Wi-Fi through
//! NetworkManager (`nmcli`) on Raspberry Pi OS and Debian. Each device
//! protects it with a password of its own (ADR-0140).

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::engine::EngineError;
use crate::store::ProjectStore;

/// Name of the Wi-Fi network the server opens.
pub const SSID: &str = "dmx-studio";

/// How long after start the server waits for a network.
pub const WAIT: Duration = Duration::from_secs(120);

/// Characters of a generated password.
pub const PASSWORD_LENGTH: usize = 12;
/// 32 letters and digits without look-alikes (`0`/`o`, `1`/`l`), so that a
/// random byte picks each of them equally often.
const ALPHABET: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
/// Where the server reads random bytes; the hotspot is Linux only.
pub const RANDOM_SOURCE: &str = "/dev/urandom";
/// The file on the boot partition that holds the current password.
const BOOT_FILE: &str = "dmx-studio-hotspot.txt";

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

impl HotspotSettings {
    /// Settings with `password`, if WPA2 accepts it.
    pub fn new(password: &str) -> Result<Self, EngineError> {
        let mut settings = Self {
            password: String::new(),
        };
        settings.set_password(password)?;
        Ok(settings)
    }

    /// The password that protects the hotspot.
    pub fn password(&self) -> &str {
        &self.password
    }

    /// Sets the password used the next time the hotspot opens; a password
    /// WPA2 does not accept is refused and the old one stays.
    // @req FR-1318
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

/// A random password of [`PASSWORD_LENGTH`] characters from `random`.
// @req FR-1318
pub fn generate_password(random: &mut impl Read) -> io::Result<String> {
    let mut bytes = [0u8; PASSWORD_LENGTH];
    random.read_exact(&mut bytes)?;
    Ok(bytes
        .iter()
        .map(|b| char::from(ALPHABET[usize::from(*b) % ALPHABET.len()]))
        .collect())
}

/// Whether the computer whose file system starts at `root` has a Wi-Fi adapter.
// @req FR-1319
pub fn has_wifi_adapter(root: &Path) -> bool {
    let Ok(adapters) = fs::read_dir(root.join("sys/class/net")) else {
        return false;
    };
    adapters
        .flatten()
        .any(|a| a.path().join("wireless").exists() || a.path().join("phy80211").exists())
}

/// Writes the password to the boot partition of a Raspberry Pi, which any
/// computer can read from its SD card, and gives the file; `None` without such
/// a partition.
// @req FR-1320
pub fn write_boot_file(root: &Path, password: &str) -> io::Result<Option<PathBuf>> {
    // Raspberry Pi OS since Bookworm mounts it at /boot/firmware, before at /boot.
    let Some(folder) = ["boot/firmware", "boot"]
        .iter()
        .map(|folder| root.join(folder))
        .find(|folder| folder.join("config.txt").is_file())
    else {
        return Ok(None);
    };
    let file = folder.join(BOOT_FILE);
    fs::write(&file, format!("Wi-Fi: {SSID}\r\nPassword: {password}\r\n"))?;
    Ok(Some(file))
}

/// Writes the boot file of [`write_boot_file`] and reports a failure on the
/// console: the hotspot works without the file.
pub fn keep_boot_file(root: &Path, password: &str) {
    if let Err(error) = write_boot_file(root, password) {
        eprintln!("hotspot password not written to the boot partition: {error}");
    }
}

/// What the server does about the password when it starts: on a device with a
/// Wi-Fi adapter it generates it if there is none, writes it to the boot
/// partition and gives the line for the console.
// @req FR-1318, FR-1319, FR-1320
pub fn at_start(
    store: &mut ProjectStore,
    root: &Path,
    random: &mut impl Read,
) -> Result<Option<String>, String> {
    if !has_wifi_adapter(root) {
        return Ok(None);
    }
    let settings = store
        .hotspot_or_generate(random)
        .map_err(|e| e.to_string())?;
    keep_boot_file(root, settings.password());
    Ok(Some(format!(
        "Wi-Fi hotspot '{SSID}', password: {}",
        settings.password()
    )))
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
// @req FR-138, FR-1318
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
/// meantime is used. Does nothing where NetworkManager is missing, and opens
/// no hotspot without settings.
// @req FR-138, FR-1318
pub fn watch(settings: impl FnOnce() -> Option<HotspotSettings> + Send + 'static) {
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
            let Some(settings) = settings() else {
                eprintln!("no network found, and no hotspot password could be made");
                return;
            };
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
