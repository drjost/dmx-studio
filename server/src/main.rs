//! Starts the server: restores the active project into the engine, then the
//! web server with the projects and the project folder.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::{Duration, Instant};

use dmx_studio::engine::{self, Command, Engine};
use dmx_studio::output::{Output, Route, artnet};
use dmx_studio::projects::Folder;
use dmx_studio::store::{ProjectStore, Saver};
use dmx_studio::web::{Assets, WebServer};

const WEB_PORT: u16 = 8080;

/// Show file in the working folder, unless `DMX_STUDIO_SHOW` names another.
const SHOW_FILE: &str = "dmx-studio-show.db";

/// Folder next to the show file where project files are exchanged.
const PROJECT_FOLDER: &str = "projects";

// @req FR-029
fn main() -> std::io::Result<()> {
    println!("{}", dmx_studio::banner());
    let show_file = std::env::var_os("DMX_STUDIO_SHOW")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| SHOW_FILE.into());
    let store = ProjectStore::open(&show_file)
        .map_err(|e| std::io::Error::other(format!("show file {}: {e}", show_file.display())))?;
    let mut engine = Engine::new();
    let mut output = Output::new()?;
    let project = store.active().map(|name| store.load(&name));
    match project {
        Some(Ok(project)) => {
            let _ = engine.load_project(&project, Instant::now(), Duration::ZERO);
            for (&universe, setting) in &project.outputs {
                match Route::try_from(setting.clone()) {
                    Ok(route) => output.assign(universe, route),
                    Err(error) => eprintln!("output of universe {universe}: {error}"),
                }
            }
            println!("project: {}", project.name);
        }
        Some(Err(error)) => eprintln!("the active project cannot be read: {error}"),
        None => {}
    }
    if output.routes().is_empty() {
        output.assign(
            1,
            Route::ArtNet {
                target: SocketAddr::from((Ipv4Addr::BROADCAST, artnet::PORT)),
                port_address: 0,
            },
        );
    }
    // @req FR-204
    engine.set_grand_master(store.grand_master());
    let library = store.library();
    let hotspot_file = show_file.clone();
    dmx_studio::hotspot::watch(move || {
        ProjectStore::open(&hotspot_file)
            .map(|store| store.hotspot())
            .unwrap_or_default()
    });
    let running = engine::spawn(engine, output);
    running.send(Command::SetLibrary { types: library });
    let _saver = Saver::start(&show_file, running.handle().state())?;
    println!("show file: {}", show_file.display());
    let folder = Folder::new(
        show_file
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .join(PROJECT_FOLDER),
    );
    if let Err(error) = std::fs::create_dir_all(folder.root()) {
        eprintln!("project folder {}: {error}", folder.root().display());
    }
    println!("project folder: {}", folder.root().display());
    let assets = match std::env::var_os("DMX_STUDIO_CLIENT") {
        Some(dir) => Assets::Dir(dir.into()),
        None => Assets::Embedded,
    };
    if !assets.has_index() {
        eprintln!("client files missing: run `npm --prefix client run build` before `cargo build`");
    }
    let server = WebServer::start_with_projects(
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, WEB_PORT)),
        assets,
        running.handle(),
        store,
        folder,
    )?;
    println!(
        "user interface: http://localhost:{}",
        server.local_addr().port()
    );
    loop {
        std::thread::park();
    }
}
