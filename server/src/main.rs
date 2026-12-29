//! Starts the server: restores the active project into the engine, then the
//! web server with the projects and the project folder.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dmx_studio::autostart::{self, Action};
use dmx_studio::discovery::{self, Config, IcmpPinger, NoPinger, Pinger};
use dmx_studio::engine::{self, Command};
use dmx_studio::hotspot;
use dmx_studio::library;
use dmx_studio::mdns::{self, HostName};
use dmx_studio::network::{DEFAULT_WEB_PORT, HostSystem, NetworkSettings, System};
use dmx_studio::projects::Folder;
use dmx_studio::startup::{self, Start};
use dmx_studio::store::{ProjectStore, Saver};
use dmx_studio::web::{Assets, NetworkOptions, Parts, WebServer};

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
    let mut store = ProjectStore::open(&show_file)
        .map_err(|e| std::io::Error::other(format!("show file {}: {e}", show_file.display())))?;
    let Start {
        mut engine,
        mut output,
    } = startup::restore(&store)?;
    // @req FR-045
    let mut network = store.network();
    match network.output_ip() {
        Ok(address) => {
            if let Err(error) = output.set_local_address(address) {
                eprintln!("DMX output interface: {error}; sending from every interface");
                network.output_address = None;
            }
        }
        Err(error) => {
            eprintln!("DMX output interface: {error}; sending from every interface");
            network.output_address = None;
        }
    }
    // @req FR-204
    engine.set_grand_master(store.grand_master());
    // @req FR-540
    engine.restore_mute_solo(store.mute_solo());
    let running = engine::spawn(engine, output);
    // Asked after the output started, so that light does not wait.
    // @req FR-1578
    let network_manager = hotspot::network_manager_available("nmcli");
    // @req FR-1319, FR-1550
    let random = || std::fs::File::open(hotspot::RANDOM_SOURCE);
    let password_line = match random()
        .map_err(|e| e.to_string())
        .and_then(|mut random| hotspot::at_start(&mut store, Path::new("/"), &mut random))
    {
        Ok(line) => line,
        // Computers without /dev/urandom open no hotspot either.
        Err(error) if cfg!(target_os = "linux") => {
            eprintln!("Wi-Fi hotspot password: {error}");
            None
        }
        Err(_) => None,
    };
    if let Some(line) = hotspot::console_line(network_manager, password_line) {
        println!("{line}");
    }
    if network_manager {
        let hotspot_file = show_file.clone();
        hotspot::watch(move || {
            let mut store = ProjectStore::open(&hotspot_file).ok()?;
            store.hotspot_or_generate(&mut random().ok()?).ok()
        });
    }
    // Unpacked after the output started, so that light does not wait
    // (ADR-0046).
    load_library_file(&mut store, &show_file)?;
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
    let nodes = start_discovery(&show_file, &store, &running);
    // @req FR-050
    let host_name = HostName::new(&store.host_name());
    let _announcer = match mdns::spawn(mdns::Config::for_network(
        host_name.clone(),
        Arc::new(|| {
            HostSystem
                .local_addresses()
                .into_iter()
                .filter(|a| !a.is_loopback())
                .collect()
        }),
    )) {
        Ok(responder) => {
            println!("announced as: http://{}.local", host_name.get());
            Some(responder)
        }
        Err(error) => {
            eprintln!("announcing {}.local: {error}", host_name.get());
            None
        }
    };
    let parts = |network: NetworkSettings, store, folder| Parts {
        projects: Some((store, folder)),
        nodes: nodes.as_ref().map(discovery::Discovery::handle),
        network: Some(NetworkOptions {
            settings: network,
            host_name: _announcer.as_ref().map(|_| host_name.clone()),
            ..NetworkOptions::default()
        }),
        hotspot_unavailable: !network_manager,
    };
    // @req FR-045, FR-046
    // A kept web port that cannot be used gives way to the default one, so
    // that the server can always be reached.
    let addr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, network.web_port));
    let server =
        if network.web_port != DEFAULT_WEB_PORT && std::net::TcpListener::bind(addr).is_err() {
            eprintln!(
                "web port {} cannot be used; using {DEFAULT_WEB_PORT}",
                network.web_port
            );
            network.web_port = DEFAULT_WEB_PORT;
            WebServer::start_with(
                SocketAddr::from((Ipv4Addr::UNSPECIFIED, DEFAULT_WEB_PORT)),
                assets,
                running.handle(),
                parts(network, store, folder),
            )?
        } else {
            WebServer::start_with(
                addr,
                assets,
                running.handle(),
                parts(network, store, folder),
            )?
        };
    println!(
        "user interface: http://localhost:{}",
        server.local_addr().port()
    );
    loop {
        std::thread::park();
    }
}

/// Adds the library file next to the program or in the data folder, the one
/// of the show file, and says on the console which.
// @req US-881, FR-1580, FR-1581
fn load_library_file(store: &mut ProjectStore, show_file: &Path) -> std::io::Result<()> {
    let show_file = std::path::absolute(show_file)?;
    let data = show_file.parent().unwrap_or(&show_file);
    let program = std::env::current_exe().ok();
    let program = program.as_deref().and_then(Path::parent).unwrap_or(data);
    match library::read_file(program, data) {
        Ok((types, line)) => {
            println!("{line}");
            store.set_library_file(types);
        }
        Err(line) => eprintln!("{line}"),
    }
    Ok(())
}

/// Starts finding and watching the nodes (ADR-0031) and keeps the nodes to
/// keep in the show file whenever they change (FR-091).
// @req FR-085, FR-091
fn start_discovery(
    show_file: &Path,
    store: &ProjectStore,
    running: &engine::Running,
) -> Option<discovery::Discovery> {
    let pinger: Arc<dyn Pinger> = match IcmpPinger::new() {
        Ok(pinger) => Arc::new(pinger),
        Err(error) => {
            eprintln!("node ping: {error}; nodes count as reachable while they answer ArtPoll");
            Arc::new(NoPinger)
        }
    };
    let mut config = match Config::for_connected_networks() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("finding nodes: {error}");
            return None;
        }
    };
    let found = match discovery::spawn(
        config.clone(),
        pinger.clone(),
        running.handle(),
        store.nodes(),
    ) {
        Ok(found) => found,
        Err(error) => {
            // Another Art-Net program holds the port: nodes are then found
            // only by their address or if they answer to the sender (R-18).
            eprintln!("finding nodes on port {}: {error}", config.listen.port());
            config.listen.set_port(0);
            match discovery::spawn(config, pinger, running.handle(), store.nodes()) {
                Ok(found) => found,
                Err(error) => {
                    eprintln!("finding nodes: {error}");
                    return None;
                }
            }
        }
    };
    let mut changes = found.handle().nodes();
    let handle = found.handle();
    let show_file = show_file.to_path_buf();
    let mut kept = store.nodes();
    let _ = std::thread::Builder::new()
        .name("keep-nodes".into())
        .spawn(move || {
            // @req NFR-106
            dmx_studio::threads::lower_priority();
            let runtime = tokio::runtime::Builder::new_current_thread().build();
            let Ok(runtime) = runtime else { return };
            while runtime.block_on(changes.changed()).is_ok() {
                let saved = handle.saved();
                if saved == kept {
                    continue;
                }
                match ProjectStore::open(&show_file).and_then(|mut s| s.set_nodes(&saved)) {
                    Ok(()) => kept = saved,
                    Err(error) => eprintln!("keeping the nodes failed: {error}"),
                }
            }
        });
    Some(found)
}
