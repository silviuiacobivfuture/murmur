//! The hotkeys and the window with the real program: on the desktops that have
//! settings of their own, and where murmur itself listens.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(target_os = "linux")]
use std::{fs, time::Instant};
use std::{
    path::Path,
    process::{Command, Output, Stdio},
    time::Duration,
};

const PROGRAM: &str = env!("CARGO_BIN_EXE_murmur");
#[cfg(target_os = "linux")]
const PATIENCE: Duration = Duration::from_secs(30);

fn murmur(home: &Path, desktop: &[(&str, &str)], arguments: &[&str]) -> Command {
    let mut command = Command::new(PROGRAM);
    // Windows programs cannot do without some of its variables.
    #[cfg(unix)]
    command
        .env_clear()
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", home.join("bin").display()),
        )
        // Else notices would appear on the desktop of whoever runs this.
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
    command
        .args(arguments)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("LOCALAPPDATA", home.join("data"))
        .env("XDG_DATA_HOME", home.join("data"))
        .envs(desktop.iter().copied())
        .stdin(Stdio::null());
    #[cfg(unix)]
    command.env("MURMUR_SOCKET", home.join("run/daemon.sock"));
    command.env("MURMUR_SILENT", "1");
    command
}

fn said(output: &Output) -> String {
    let both = [&output.stdout[..], &output.stderr[..]].concat();
    String::from_utf8(both).unwrap()
}

fn ok(mut command: Command) -> String {
    let output = command.output().unwrap();
    let said = said(&output);
    assert!(output.status.success(), "{said}");
    said
}

#[cfg(target_os = "linux")]
#[test]
fn gnome_and_cosmic_get_them_in_their_settings() {
    use std::os::unix::fs::PermissionsExt;

    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let bin = home.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir(home.join("gs")).unwrap();
    // Keeps each setting in a file of its own.
    let script = r#"#!/bin/sh
file="$HOME/gs/$(echo "$2 $3" | tr '/ :' '___')"
case $1 in
  get) cat "$file" 2>/dev/null || echo '@as []' ;;
  set) printf '%s\n' "$4" > "$file" ;;
  reset-recursively) rm -f "$HOME/gs/$(echo "$2" | tr '/ :' '___')"* ;;
esac
"#;
    let gsettings = bin.join("gsettings");
    fs::write(&gsettings, script).unwrap();
    fs::set_permissions(&gsettings, fs::Permissions::from_mode(0o755)).unwrap();
    let settings = || {
        let files = fs::read_dir(home.join("gs")).unwrap().flatten();
        files
            .map(|file| fs::read_to_string(file.path()).unwrap())
            .collect::<String>()
    };

    let gnome = [
        ("WAYLAND_DISPLAY", "w"),
        ("XDG_CURRENT_DESKTOP", "ubuntu:GNOME"),
    ];
    let run = |arguments: &[&str]| ok(murmur(home, &gnome, arguments));
    assert!(run(&["hotkeys"]).contains("not set up yet"));
    run(&["hotkeys", "install", "--window", "Super+F9"]);
    assert!(settings().contains("'<Super>F9'"), "{}", settings());
    assert!(settings().contains("murmur copy --add --notify'"));
    assert!(run(&["hotkeys"]).contains("They work anywhere in GNOME"));
    run(&["hotkeys", "remove"]);
    assert_eq!(settings(), "[]\n");

    let cosmic = [("WAYLAND_DISPLAY", "w"), ("XDG_CURRENT_DESKTOP", "COSMIC")];
    let run = |arguments: &[&str]| ok(murmur(home, &cosmic, arguments));
    run(&["hotkeys", "install"]);
    let folder = home.join(".config/cosmic/com.system76.CosmicSettings.Shortcuts/v1");
    let text = fs::read_to_string(folder.join("custom")).unwrap();
    // Chosen for GNOME, and kept.
    assert!(text.contains(r#"[Super], key: "F9""#), "{text}");
    assert!(run(&["hotkeys"]).contains("They work anywhere in COSMIC"));
    run(&["hotkeys", "remove"]);
    let text = fs::read_to_string(folder.join("custom")).unwrap();
    assert!(!text.contains("murmur"), "{text}");
}

/// Stopped even if a check fails.
struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A desktop that nobody uses: a virtual display on Linux, else a computer in
/// CI, since windows and keys would get in somebody's way.
struct Screen {
    variables: Vec<(&'static str, String)>,
    _server: Option<Running>,
}

impl Screen {
    #[cfg(target_os = "linux")]
    fn new(number: u32) -> Option<Self> {
        let number = number + std::process::id() % 400;
        let display = format!(":{number}");
        let server = Command::new("Xvfb")
            // Else it starts anew whenever the last window closes, and turns away one
            // that opens then.
            .args([&display, "-nolisten", "tcp", "-noreset"])
            .stderr(Stdio::null())
            .spawn();
        let Ok(server) = server else {
            eprintln!("Xvfb is missing, so this was not tested");
            return None;
        };
        let server = Some(Running(server));
        let socket = format!("/tmp/.X11-unix/X{number}");
        let begun = Instant::now();
        while !Path::new(&socket).exists() {
            assert!(begun.elapsed() < PATIENCE, "Xvfb did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(Self {
            variables: vec![("DISPLAY", display)],
            _server: server,
        })
    }

    #[cfg(not(target_os = "linux"))]
    fn new(_number: u32) -> Option<Self> {
        if std::env::var_os("CI").is_none() {
            eprintln!("this needs a computer that nobody uses, so it runs only in CI");
            return None;
        }
        Some(Self {
            variables: Vec::new(),
            _server: None,
        })
    }

    fn desktop(&self) -> Vec<(&str, &str)> {
        let variables = self.variables.iter();
        variables.map(|(name, value)| (*name, &**value)).collect()
    }
}

#[test]
fn there_is_one_window_and_a_second_launch_reaches_it() {
    let Some(screen) = Screen::new(600) else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let (home, desktop) = (home.path(), screen.desktop());
    let mut first = murmur(home, &desktop, &["ui"]);
    let mut first = Running(first.stderr(Stdio::piped()).spawn().unwrap());
    std::thread::sleep(Duration::from_secs(5));
    if first.0.try_wait().unwrap().is_some() {
        let mut said = String::new();
        let mut errors = first.0.stderr.take().unwrap();
        std::io::Read::read_to_string(&mut errors, &mut said).unwrap();
        // Computers in CI may have no graphics. The page is used then.
        assert!(said.contains("Opening murmur's page instead"), "{said}");
        eprintln!("no window could open here: {said}");
        return;
    }
    // It comes to the front, and the second one ends.
    ok(murmur(home, &desktop, &["ui"]));
    assert!(first.0.try_wait().unwrap().is_none());
    // Another place needs another window, which takes over from the first.
    let moved = murmur(home, &desktop, &["ui", "--at", "middle"]).spawn();
    let mut moved = Running(moved.unwrap());
    std::thread::sleep(Duration::from_secs(5));
    assert!(first.0.try_wait().unwrap().is_some());
    assert!(moved.0.try_wait().unwrap().is_none());
    ok(murmur(home, &desktop, &["ui", "--toggle"]));
}

#[test]
fn murmur_listens_where_the_desktop_does_not() {
    let Some(screen) = Screen::new(100) else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let (home, desktop) = (home.path(), screen.desktop());
    // Not beside the pointer, where a test cannot see it.
    ok(murmur(home, &desktop, &["config", "set", "cursor", "off"]));
    let mut companion = murmur(home, &desktop, &["desktop"]);
    let _companion = Running(companion.spawn().unwrap());
    let first = ok(murmur(home, &desktop, &["hotkeys", "install"]));
    assert!(first.contains("They work now"), "{first}");
    // Changed while it listens.
    let keys = ["hotkeys", "install", "--window", "Ctrl+Alt+Shift+F9"];
    let second = ok(murmur(home, &desktop, &keys));
    assert!(second.contains("They work now"), "{second}");
    let shown = ok(murmur(home, &desktop, &["hotkeys"]));
    assert!(shown.contains("F9"), "{shown}");

    // A key does what its command does. Without the daemon, that is a notice.
    #[cfg(target_os = "linux")]
    {
        let press = Command::new("xdotool")
            .args(["key", "ctrl+alt+shift+v"])
            .envs(desktop.iter().copied())
            .status();
        if press.is_ok_and(|status| status.success()) {
            let notices = home.join("data/murmur/notices");
            let begun = Instant::now();
            while !fs::exists(&notices).unwrap() {
                assert!(begun.elapsed() < PATIENCE, "nothing happened");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    ok(murmur(home, &desktop, &["hotkeys", "remove"]));
    let shown = ok(murmur(home, &desktop, &["hotkeys"]));
    assert!(shown.contains("not set up yet"), "{shown}");
}
