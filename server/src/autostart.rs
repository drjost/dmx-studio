//! Starting the server with the computer, without a login (US-019).
//!
//! `dmx-studio --install-autostart` writes the service file of the operating
//! system and registers it; `dmx-studio --remove-autostart` unregisters and
//! removes it (Q-193).

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Name of the service, the launch daemon and the scheduled task.
pub const SERVICE: &str = "dmx-studio";

/// The operating systems the server runs on (NFR-007).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Linux,
    MacOs,
    Windows,
}

impl System {
    /// The system this program was built for.
    pub fn current() -> System {
        if cfg!(target_os = "windows") {
            System::Windows
        } else if cfg!(target_os = "macos") {
            System::MacOs
        } else {
            System::Linux
        }
    }
}

/// A file that makes the operating system start the server when it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceFile {
    /// Where the file is installed, or from where it is registered.
    pub path: PathBuf,
    pub contents: String,
}

/// What the command line asks the program to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Run the server, with the show file of `--show` if given.
    Run { show_file: Option<PathBuf> },
    /// Write and register the service file, for the show file of `--show`
    /// if given.
    InstallAutostart { show_file: Option<PathBuf> },
    /// Unregister and remove the service file.
    RemoveAutostart { show_file: Option<PathBuf> },
}

/// Reads the command-line arguments after the program name.
// @req FR-030
pub fn parse_args<I>(args: I) -> Result<Action, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut show_file = None;
    let mut install = false;
    let mut remove = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--install-autostart") => install = true,
            Some("--remove-autostart") => remove = true,
            Some("--show") => {
                let path = args.next().ok_or("--show needs the path of a show file")?;
                show_file = Some(PathBuf::from(path));
            }
            _ => return Err(format!("unknown option {}", arg.to_string_lossy())),
        }
    }
    match (install, remove) {
        (true, true) => Err("--install-autostart and --remove-autostart exclude each other".into()),
        (true, false) => Ok(Action::InstallAutostart { show_file }),
        (false, true) => Ok(Action::RemoveAutostart { show_file }),
        (false, false) => Ok(Action::Run { show_file }),
    }
}

/// The service file that starts `program` with the show file `show_file`.
pub fn service_file(system: System, program: &Path, show_file: &Path) -> ServiceFile {
    service_file_as(system, program, show_file, None)
}

/// The service file that starts `program` with the show file `show_file`; on
/// Linux the service runs as `user` if given (Q-193).
// @req FR-030
pub fn service_file_as(
    system: System,
    program: &Path,
    show_file: &Path,
    user: Option<&str>,
) -> ServiceFile {
    let folder = show_file.parent().unwrap_or_else(|| Path::new(""));
    match system {
        System::Linux => ServiceFile {
            path: PathBuf::from(format!("/etc/systemd/system/{SERVICE}.service")),
            contents: systemd(program, show_file, folder, user),
        },
        System::MacOs => ServiceFile {
            path: PathBuf::from(format!("/Library/LaunchDaemons/{SERVICE}.plist")),
            contents: launch_daemon(program, show_file, folder),
        },
        System::Windows => ServiceFile {
            path: folder.join(format!("{SERVICE}-task.xml")),
            contents: scheduled_task(program, show_file, folder),
        },
    }
}

fn systemd(program: &Path, show_file: &Path, folder: &Path, user: Option<&str>) -> String {
    let user = user.map(|u| format!("User={u}\n")).unwrap_or_default();
    format!(
        "[Unit]\n\
         Description=dmx-studio light control server\n\
         After=network.target\n\
         \n\
         [Service]\n\
         ExecStart={} --show {}\n\
         WorkingDirectory={}\n\
         {user}\
         Restart=on-failure\n\
         \n\
         [Install]\n\
         WantedBy=multi-user.target\n",
        systemd_word(program),
        systemd_word(show_file),
        systemd_word(folder),
    )
}

/// A path as one word of a systemd unit line.
fn systemd_word(path: &Path) -> String {
    let text = path.display().to_string();
    if text.contains(char::is_whitespace) || text.contains('"') {
        format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        text
    }
}

fn launch_daemon(program: &Path, show_file: &Path, folder: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \x20 <key>Label</key>\n\
         \x20 <string>{SERVICE}</string>\n\
         \x20 <key>ProgramArguments</key>\n\
         \x20 <array>\n\
         \x20   <string>{}</string>\n\
         \x20   <string>--show</string>\n\
         \x20   <string>{}</string>\n\
         \x20 </array>\n\
         \x20 <key>WorkingDirectory</key>\n\
         \x20 <string>{}</string>\n\
         \x20 <key>RunAtLoad</key>\n\
         \x20 <true/>\n\
         \x20 <key>KeepAlive</key>\n\
         \x20 <true/>\n\
         </dict>\n\
         </plist>\n",
        xml(program),
        xml(show_file),
        xml(folder),
    )
}

fn scheduled_task(program: &Path, show_file: &Path, folder: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
         \x20 <RegistrationInfo>\n\
         \x20   <Description>dmx-studio light control server</Description>\n\
         \x20 </RegistrationInfo>\n\
         \x20 <Triggers>\n\
         \x20   <BootTrigger>\n\
         \x20     <Enabled>true</Enabled>\n\
         \x20   </BootTrigger>\n\
         \x20 </Triggers>\n\
         \x20 <Principals>\n\
         \x20   <Principal id=\"Author\">\n\
         \x20     <UserId>S-1-5-18</UserId>\n\
         \x20     <RunLevel>HighestAvailable</RunLevel>\n\
         \x20   </Principal>\n\
         \x20 </Principals>\n\
         \x20 <Settings>\n\
         \x20   <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n\
         \x20   <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n\
         \x20   <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\n\
         \x20   <RestartOnFailure>\n\
         \x20     <Interval>PT1M</Interval>\n\
         \x20     <Count>3</Count>\n\
         \x20   </RestartOnFailure>\n\
         \x20 </Settings>\n\
         \x20 <Actions Context=\"Author\">\n\
         \x20   <Exec>\n\
         \x20     <Command>{}</Command>\n\
         \x20     <Arguments>--show &quot;{}&quot;</Arguments>\n\
         \x20     <WorkingDirectory>{}</WorkingDirectory>\n\
         \x20   </Exec>\n\
         \x20 </Actions>\n\
         </Task>\n",
        xml(program),
        xml(show_file),
        xml(folder),
    )
}

/// A path as XML text.
fn xml(path: &Path) -> String {
    path.display()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Writes `file`, creating its folder if needed.
// @req FR-030
pub fn write(file: &ServiceFile) -> io::Result<()> {
    if let Some(folder) = file.path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&file.path, &file.contents)
}

/// Removes the file at `path`; a missing file is no error.
// @req FR-030
pub fn delete(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The user who installs the service: the one who called `sudo`, else the
/// one logged in.
fn installing_user() -> Option<String> {
    ["SUDO_USER", "USER"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|u| !u.is_empty()))
}

/// Writes the service file for `program` and `show_file` and registers it
/// with the operating system, so that the server starts without a login.
// @req FR-030
pub fn install(program: &Path, show_file: &Path) -> io::Result<ServiceFile> {
    let system = System::current();
    let user = match system {
        System::Linux => installing_user(),
        System::MacOs | System::Windows => None,
    };
    let file = service_file_as(system, program, show_file, user.as_deref());
    write(&file)?;
    let path = file.path.to_string_lossy().into_owned();
    match system {
        System::Linux => {
            run("systemctl", &["daemon-reload"])?;
            run("systemctl", &["enable", &format!("{SERVICE}.service")])?;
        }
        System::MacOs => run("launchctl", &["load", "-w", &path])?,
        System::Windows => run(
            "schtasks",
            &["/Create", "/TN", SERVICE, "/XML", &path, "/F"],
        )?,
    }
    Ok(file)
}

/// Unregisters the service and removes its file; `show_file` locates the
/// file of the scheduled task on Windows.
// @req FR-030
pub fn remove(program: &Path, show_file: &Path) -> io::Result<PathBuf> {
    let system = System::current();
    let file = service_file(system, program, show_file);
    let path = file.path.to_string_lossy().into_owned();
    match system {
        System::Linux => run("systemctl", &["disable", &format!("{SERVICE}.service")])?,
        System::MacOs => run("launchctl", &["unload", "-w", &path])?,
        System::Windows => run("schtasks", &["/Delete", "/TN", SERVICE, "/F"])?,
    }
    delete(&file.path)?;
    if system == System::Linux {
        run("systemctl", &["daemon-reload"])?;
    }
    Ok(file.path)
}

fn run(program: &str, args: &[&str]) -> io::Result<()> {
    let status = Command::new(program).args(args).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{program} {} failed: {status}",
            args.join(" ")
        )))
    }
}
