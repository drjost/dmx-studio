//! Starts the server: restores the active project into the engine, then the
//! web server with the projects and the project folder.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

use dmx_studio::autostart::{self, Action};
use dmx_studio::engine::{self, Command};
use dmx_studio::projects::Folder;
use dmx_studio::startup::{self, Start};
use dmx_studio::store::{ProjectStore, Saver};
use dmx_studio::web::{Assets, WebServer};

const WEB_PORT: u16 = 8080;

/// Show file in the working folder, unless `--show` or `DMX_STUDIO_SHOW`
/// names another.
const SHOW_FILE: &str = "dmx-studio-show.db";

/// Folder next to the show file where project files are exchanged.
const PROJECT_FOLDER: &str = "projects";

// @req FR-029, FR-030, FR-080
fn main() -> std::io::Result<()> {
    println!("{}", dmx_studio::banner());
    let action = autostart::parse_args(std::env::args_os().skip(1)).map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{e}; options: [--show <file>] [--install-autostart | --remove-autostart]"),
        )
    })?;
    let chosen = match &action {
        Action::Run { show_file }
        | Action::InstallAutostart { show_file }
        | Action::RemoveAutostart { show_file } => show_file.clone(),
    };
    let show_file = chosen
        .or_else(|| std::env::var_os("DMX_STUDIO_SHOW").map(PathBuf::from))
        .unwrap_or_else(|| SHOW_FILE.into());
    match action {
        Action::Run { .. } => {}
        Action::InstallAutostart { .. } => {
            let program = std::env::current_exe()?;
            let show_file = std::path::absolute(&show_file)?;
            let file = autostart::install(&program, &show_file)?;
            println!("autostart installed: {}", file.path.display());
            return Ok(());
        }
        Action::RemoveAutostart { .. } => {
            let program = std::env::current_exe()?;
            let show_file = std::path::absolute(&show_file)?;
            let path = autostart::remove(&program, &show_file)?;
            println!("autostart removed: {}", path.display());
            return Ok(());
        }
    }
    let store = ProjectStore::open(&show_file)
        .map_err(|e| std::io::Error::other(format!("show file {}: {e}", show_file.display())))?;
    let Start { mut engine, output } = startup::restore(&store)?;
    // @req FR-204
    engine.set_grand_master(store.grand_master());
    // @req FR-540
    engine.restore_mute_solo(store.mute_solo());
    let hotspot_file = show_file.clone();
    dmx_studio::hotspot::watch(move || {
        ProjectStore::open(&hotspot_file)
            .map(|store| store.hotspot())
            .unwrap_or_default()
    });
    let running = engine::spawn(engine, output);
    // Unpacked after the output started, so that light does not wait
    // (ADR-0046).
    running.send(Command::SetLibrary {
        types: store.library(),
    });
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
