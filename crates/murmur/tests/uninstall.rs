//! `murmur uninstall` and `murmur version`, with an installed copy of the
//! program in a home folder of its own. Stand-ins take the place of every
//! program that could reach the real service, i3 or Claude Code.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod address;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};

use tempfile::TempDir;

struct Home(TempDir);

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        fs::create_dir(home.path("bin")).unwrap();
        // Not copied by this process: a test beside this one could start a
        // program just then, and would hold the copy open for writing.
        let mut copy = Command::new("cp");
        copy.arg(env!("CARGO_BIN_EXE_murmur")).arg(home.program());
        assert!(copy.status().unwrap().success());
        let log = home.path("calls");
        let script = format!("#!/bin/sh\necho \"${{0##*/}} $*\" >> '{}'\n", log.display());
        for name in ["claude", "systemctl", "i3-msg"] {
            home.script(name, &script);
        }
        // Nothing is loaded, so nothing is stopped.
        home.script("launchctl", "#!/bin/sh\nexit 1\n");
        let status = r#"{"BackendState":"Running","Self":{"HostName":"desk","OS":"linux","UserID":1,"Online":true,"TailscaleIPs":["127.0.0.1"]}}"#;
        let status = status.replace("127.0.0.1", &address::own());
        home.script("tailscale", &format!("#!/bin/sh\necho '{status}'\n"));
        home
    }

    fn script(&self, name: &str, text: &str) {
        let path = self.path("bin").join(name);
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn program(&self) -> PathBuf {
        self.path("bin/murmur")
    }

    fn data(&self) -> PathBuf {
        self.path(if cfg!(target_os = "macos") {
            "Library/Application Support/murmur"
        } else {
            "data/murmur"
        })
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(self.program());
        command
            .args(arguments)
            .env_clear()
            // Else notices would appear on the desktop of whoever runs this.
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("HOME", self.0.path())
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("MURMUR_SOCKET", self.path("run/daemon.sock"))
            .env("MURMUR_SILENT", "1")
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.path("bin").display()),
            )
            .current_dir(self.0.path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn run(&self, arguments: &[&str]) -> (Option<i32>, String) {
        let Output {
            status,
            stdout,
            stderr,
        } = self.command(arguments).output().unwrap();
        let text = [stdout, stderr].concat();
        (status.code(), String::from_utf8_lossy(&text).into_owned())
    }

    fn unit(&self) -> PathBuf {
        self.path("config/systemd/user/murmur.service")
    }

    /// As setup leaves it.
    fn fill(&self) {
        fs::create_dir_all(self.data().join("plugin")).unwrap();
        fs::write(self.data().join("machine.key"), "key").unwrap();
        fs::create_dir_all(self.unit().parent().unwrap()).unwrap();
        fs::write(self.unit(), "unit").unwrap();
        fs::write(self.path("bin/murmur.previous"), "old").unwrap();
    }
}

#[test]
fn uninstalling_keeps_the_data_unless_told_otherwise() {
    let home = Home::new();
    home.fill();
    // Nobody can answer, so nothing happens.
    let (code, text) = home.run(&["uninstall"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(home.program().exists() && home.unit().exists());

    let (code, text) = home.run(&["uninstall", "--yes"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(!home.program().exists() && !home.path("bin/murmur.previous").exists());
    assert!(home.data().join("machine.key").exists());
    assert!(!home.data().join("plugin").exists());
    let calls = fs::read_to_string(home.path("calls")).unwrap();
    assert!(
        calls.contains("claude plugin uninstall murmur@murmur"),
        "{calls}"
    );
    if cfg!(target_os = "linux") {
        assert!(!home.unit().exists());
        assert!(
            calls.contains("systemctl --user disable --now murmur.service"),
            "{calls}"
        );
    }
    // What belongs to others stays.
    assert!(home.path("bin/claude").exists());
}

#[test]
fn deleting_the_data_leaves_nothing_behind() {
    let home = Home::new();
    home.fill();
    let (code, text) = home.run(&["uninstall", "--yes", "--delete-data"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(!home.data().exists() && !home.program().exists());
    assert!(text.contains("murmur machines remove"), "{text}");
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_daemon_started_by_hand_is_stopped_first() {
    let home = Home::new();
    let _daemon = Running(
        home.command(&["daemon", "--port", "47913"])
            .spawn()
            .unwrap(),
    );
    let started = Instant::now();
    while home.run(&["status"]).0 == Some(3) {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
    let (code, text) = home.run(&["uninstall", "--yes", "--delete-data"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error[uninstall.running]"), "{text}");
    assert!(home.program().exists() && home.data().exists());
}

#[test]
fn the_version_has_a_command() {
    let home = Home::new();
    let version = env!("CARGO_PKG_VERSION");
    let expected = (Some(0), format!("murmur {version}\n"));
    assert_eq!(home.run(&["version"]), expected);
    assert_eq!(home.run(&["--version"]), expected);
    let (_, json) = home.run(&["version", "--json"]);
    assert!(
        json.contains(&format!("\"version\": \"{version}\""))
            || json.contains(&format!("\"version\":\"{version}\"")),
        "{json}"
    );
}
