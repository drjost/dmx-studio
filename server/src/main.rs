//! Starts the server: engine with Art-Net output on universe 1, then the web server.

use std::net::{Ipv4Addr, SocketAddr};

use dmx_studio::engine::{self, Engine};
use dmx_studio::output::{Output, Route, artnet};
use dmx_studio::web::{Assets, WebServer};

const WEB_PORT: u16 = 8080;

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
    let running = engine::spawn(Engine::new(), output);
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
