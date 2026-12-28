//! Logic lives in this library so that tests can link it; `main.rs` stays thin.

pub mod autostart;
pub mod changes;
pub mod discovery;
pub mod effects;
pub mod engine;
pub mod expression;
pub mod fade;
pub mod hotspot;
pub mod import;
pub mod layouts;
pub mod library;
pub mod library_build;
pub mod licences;
pub mod mdns;
pub mod midi;
pub mod network;
pub mod output;
pub mod projects;
mod sender;
mod shared;
pub mod stageplan;
pub mod startup;
pub mod store;
pub mod threads;
mod updates;
pub mod watchdog;
pub mod web;

/// Version of the server, taken from `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Text the server prints when it starts.
pub fn banner() -> String {
    format!("dmx-studio {VERSION}")
}
