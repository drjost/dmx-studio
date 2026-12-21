// Smoke test until the first requirement exists. Real tests carry an at-req comment.

#[test]
fn banner_contains_the_version() {
    assert_eq!(
        dmx_studio::banner(),
        format!("dmx-studio {}", dmx_studio::VERSION)
    );
}
