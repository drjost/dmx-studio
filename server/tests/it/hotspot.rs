// Reaching the server at any venue through its own Wi-Fi (US-056).

use std::time::Duration;

use dmx_studio::hotspot::{HotspotSettings, SSID, WAIT, nmcli_args, should_open};

fn arg_after(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1).cloned())
}

// @req US-056, FR-138
#[test]
fn the_hotspot_opens_only_when_no_network_is_found_two_minutes_after_start() {
    assert_eq!(WAIT, Duration::from_secs(120));
    assert!(should_open(false, WAIT), "no network after 2 minutes");
    assert!(
        !should_open(false, WAIT - Duration::from_secs(1)),
        "too early"
    );
    assert!(!should_open(true, WAIT), "a network was found");
}

// @req US-056, FR-138, FR-139
#[test]
fn the_hotspot_is_named_dmx_studio_and_protected_by_wpa2_with_the_default_password() {
    let settings = HotspotSettings::default();

    let args = nmcli_args(&settings);

    assert_eq!(settings.password(), "dmx-studio");
    assert_eq!(arg_after(&args, "ssid").as_deref(), Some(SSID));
    assert_eq!(
        arg_after(&args, "wifi-sec.key-mgmt").as_deref(),
        Some("wpa-psk")
    );
    assert_eq!(
        arg_after(&args, "wifi-sec.psk").as_deref(),
        Some("dmx-studio")
    );
}

// @req US-056, FR-139
#[test]
fn a_changed_password_protects_the_hotspot_the_next_time_it_opens() {
    let mut settings = HotspotSettings::default();

    settings.set_password("venue-2027").unwrap();

    assert_eq!(settings.password(), "venue-2027");
    assert_eq!(
        arg_after(&nmcli_args(&settings), "wifi-sec.psk").as_deref(),
        Some("venue-2027")
    );
}

// @req US-056, FR-139
#[test]
fn a_password_shorter_than_eight_characters_is_rejected_and_the_old_one_stays() {
    let mut settings = HotspotSettings::default();

    let error = settings.set_password("short").unwrap_err();

    assert!(
        error.0.contains('8'),
        "message names the minimum length: {error}"
    );
    assert_eq!(settings.password(), "dmx-studio");
}
