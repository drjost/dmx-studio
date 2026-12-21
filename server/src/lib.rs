//! Logic lives in this library so that tests can link it; `main.rs` stays thin.

/// Version of the server, taken from `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Text the server prints when it starts.
pub fn banner() -> String {
    format!("dmx-studio {VERSION}")
}
