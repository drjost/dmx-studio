// Starting the server with the computer, without a login (US-019).
// Installing the files and starting a computer are TC-081 in
// docs/test-plan.adoc; here only the generated files are checked.

use std::path::Path;

use dmx_studio::autostart::{System, service_file};

const SHOW_FOLDER: &str = "/srv/dmx-studio";
const SHOW_FILE: &str = "/srv/dmx-studio/dmx-studio-show.db";

// @req US-019, FR-030
#[test]
fn on_linux_a_systemd_service_starts_the_server_at_boot_with_its_show_file() {
    let file = service_file(
        System::Linux,
        Path::new("/opt/dmx-studio/dmx-studio"),
        Path::new(SHOW_FILE),
    );

    assert_eq!(
        file.path,
        Path::new("/etc/systemd/system/dmx-studio.service")
    );
    assert!(
        file.contents
            .contains("ExecStart=/opt/dmx-studio/dmx-studio")
    );
    assert!(
        file.contents.contains("WantedBy=multi-user.target"),
        "started at boot, not at a login"
    );
    assert!(file.contents.contains(SHOW_FOLDER), "uses the show file");
}

// @req US-019, FR-030
#[test]
fn on_macos_a_launch_daemon_starts_the_server_at_boot_with_its_show_file() {
    let file = service_file(
        System::MacOs,
        Path::new("/Applications/dmx-studio/dmx-studio"),
        Path::new(SHOW_FILE),
    );

    assert!(
        file.path.starts_with("/Library/LaunchDaemons"),
        "a daemon runs without a login, an agent does not: {:?}",
        file.path
    );
    assert!(file.contents.contains("<key>RunAtLoad</key>"));
    assert!(
        file.contents
            .contains("<string>/Applications/dmx-studio/dmx-studio</string>")
    );
    assert!(file.contents.contains(SHOW_FOLDER), "uses the show file");
}

// @req US-019, FR-030
#[test]
fn on_windows_a_scheduled_task_starts_the_server_at_boot_without_a_login() {
    let file = service_file(
        System::Windows,
        Path::new(r"C:\Program Files\dmx-studio\dmx-studio.exe"),
        Path::new(r"C:\ProgramData\dmx-studio\dmx-studio-show.db"),
    );

    assert!(file.contents.contains("<BootTrigger>"), "started at boot");
    assert!(
        file.contents.contains("<UserId>S-1-5-18</UserId>")
            || file.contents.contains("<LogonType>S4U</LogonType>"),
        "runs whether or not a user is logged on"
    );
    assert!(
        file.contents
            .contains(r"C:\Program Files\dmx-studio\dmx-studio.exe")
    );
    assert!(
        file.contents.contains(r"C:\ProgramData\dmx-studio"),
        "uses the show file"
    );
}

// @req FR-030
#[test]
fn a_show_file_path_with_markup_characters_is_escaped_in_the_launch_daemon() {
    let file = service_file(
        System::MacOs,
        Path::new("/Applications/dmx-studio/dmx-studio"),
        Path::new("/Users/Shared/Light & Sound/dmx-studio-show.db"),
    );

    assert!(file.contents.contains("Light &amp; Sound"));
    assert!(!file.contents.contains("Light & Sound"));
}

// @req FR-030
#[test]
fn the_command_line_options_install_and_remove_the_automatic_start() {
    use dmx_studio::autostart::{Action, parse_args};
    use std::ffi::OsString;
    let args = |list: &[&str]| parse_args(list.iter().map(OsString::from));

    assert_eq!(
        args(&["--install-autostart"]),
        Ok(Action::InstallAutostart { show_file: None })
    );
    assert_eq!(
        args(&["--remove-autostart"]),
        Ok(Action::RemoveAutostart { show_file: None })
    );
    assert_eq!(
        args(&["--show", SHOW_FILE, "--install-autostart"]),
        Ok(Action::InstallAutostart {
            show_file: Some(SHOW_FILE.into())
        })
    );
    assert_eq!(args(&[]), Ok(Action::Run { show_file: None }));
    assert!(args(&["--install-autostart", "--remove-autostart"]).is_err());
    assert!(args(&["--show"]).is_err());
    assert!(args(&["--autostart"]).is_err());
}

// @req FR-030
#[test]
fn on_linux_the_service_runs_as_the_user_who_installed_it() {
    use dmx_studio::autostart::service_file_as;

    let file = service_file_as(
        System::Linux,
        Path::new("/opt/dmx-studio/dmx-studio"),
        Path::new(SHOW_FILE),
        Some("pi"),
    );

    assert!(file.contents.contains("\nUser=pi\n"), "{}", file.contents);
}

// @req FR-030
#[test]
fn the_service_file_is_written_and_removed_again() {
    use dmx_studio::autostart::{ServiceFile, delete, write};

    let path = std::env::temp_dir()
        .join(format!("dmx-studio-autostart-{}", std::process::id()))
        .join("dmx-studio.service");
    let file = ServiceFile {
        path: path.clone(),
        contents: "[Service]\n".into(),
    };

    write(&file).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "[Service]\n");
    delete(&path).unwrap();
    assert!(!path.exists());
    delete(&path).expect("removing it twice is no error");
}
