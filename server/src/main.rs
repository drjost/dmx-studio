//! Starts the server: engine with Art-Net output on universe 1, then the web server.

use std::net::{Ipv4Addr, SocketAddr};

use dmx_studio::engine::{self, Engine};
use dmx_studio::output::{Output, Route, artnet};
use dmx_studio::store::{self, Saver};
use dmx_studio::web::{Assets, WebServer};

const WEB_PORT: u16 = 8080;

/// Show file in the working folder, unless `DMX_STUDIO_SHOW` names another.
const SHOW_FILE: &str = "dmx-studio-show.db";

fn main() -> std::io::Result<()> {
    println!("{}", dmx_studio::banner());
    let mut output = Output::new()?;
    output.assign(
        1,
        Route::ArtNet {
            target: SocketAddr::from((Ipv4Addr::BROADCAST, artnet::PORT)),
            port_address: 0,
        },
    );
    let show_file = std::env::var_os("DMX_STUDIO_SHOW")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| SHOW_FILE.into());
    let mut engine = Engine::new();
    match store::load(&show_file) {
        Ok(saved) => engine.restore_scenes(saved.scenes),
        Err(error) => eprintln!("show file {}: {error}", show_file.display()),
    }
    let running = engine::spawn(engine, output);
    let _saver = Saver::start(&show_file, running.handle().state())?;
    println!("show file: {}", show_file.display());
    let assets = match std::env::var_os("DMX_STUDIO_CLIENT") {
        Some(dir) => Assets::Dir(dir.into()),
        None => Assets::Embedded,
    };
    if !assets.has_index() {
        eprintln!("client files missing: run `npm --prefix client run build` before `cargo build`");
    }
    let server = WebServer::start(
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, WEB_PORT)),
        assets,
        running.handle(),
    )?;
    println!(
        "user interface: http://localhost:{}",
        server.local_addr().port()
    );
    loop {
        std::thread::park();
    }
}
