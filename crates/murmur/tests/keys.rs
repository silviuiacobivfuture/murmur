//! The keys that copy and paste, with the real program: what they tell, and how
//! a person finds out why they do nothing.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    fs,
    net::UdpSocket,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const PROGRAM: &str = env!("CARGO_BIN_EXE_murmur");
const PATIENCE: Duration = Duration::from_secs(30);

/// Stopped even if a check fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for(what: &str, mut is_there: impl FnMut() -> bool) {
    let begun = Instant::now();
    while !is_there() {
        assert!(begun.elapsed() < PATIENCE, "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

struct Home {
    folder: tempfile::TempDir,
    display: Option<String>,
}

impl Home {
    fn new() -> Self {
        let home = Self {
            folder: tempfile::tempdir().unwrap(),
            display: None,
        };
        fs::create_dir_all(home.path(".config/i3")).unwrap();
        fs::create_dir(home.path("bin")).unwrap();
        home
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Nothing of the desktop of whoever runs this is in its environment.
    fn seal(&self, program: impl AsRef<Path>, arguments: &[&str]) -> Command {
        let mut command = Command::new(program.as_ref());
        let bin = self.path("bin");
        command
            .args(arguments)
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("HOME", self.folder.path())
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_RUNTIME_DIR", self.folder.path())
            .env("MURMUR_SOCKET", self.path("run/daemon.sock"))
            .stdin(Stdio::null());
        if let Some(display) = &self.display {
            command.env("DISPLAY", display);
        }
        command
    }

    /// Whether it worked, and all it said.
    fn murmur(&self, arguments: &[&str]) -> (bool, String) {
        let output = self.seal(PROGRAM, arguments).output().unwrap();
        let said = [&output.stdout[..], &output.stderr[..]].concat();
        (output.status.success(), String::from_utf8(said).unwrap())
    }

    fn ok(&self, arguments: &[&str]) -> String {
        let (worked, said) = self.murmur(arguments);
        assert!(worked, "{arguments:?}: {said}");
        said
    }

    /// Starts a test of the keys, and waits until it takes them.
    fn test(&self, seconds: &str) -> Child {
        let mut test = self.seal(PROGRAM, &["hotkeys", "test", "--seconds", seconds]);
        let test = test.stdout(Stdio::piped()).spawn().unwrap();
        wait_for("the test did not start", || {
            self.path("data/murmur/hotkeys-test").exists()
        });
        test
    }

    fn notices(&self) -> String {
        let file = self.path("data/murmur/notices/notices");
        let text = fs::read_to_string(&file).unwrap_or_default();
        let _ = fs::remove_file(file);
        text
    }

    /// A screen that nobody sees. `None` if Xvfb is missing.
    fn screen(&mut self, number: u32) -> Option<Running> {
        let number = number + std::process::id() % 400;
        let display = format!(":{number}");
        let server = Command::new("Xvfb")
            .args([&display, "-nolisten", "tcp", "-noreset"])
            .stderr(Stdio::null())
            .spawn();
        let Ok(server) = server else {
            eprintln!("Xvfb is missing, so this was not tested");
            return None;
        };
        let server = Running(server);
        let socket = format!("/tmp/.X11-unix/X{number}");
        wait_for("Xvfb did not start", || Path::new(&socket).exists());
        self.display = Some(display);
        Some(server)
    }

    /// A daemon with a room of its own, and a stand-in for `tailscale`.
    fn daemon(&self) -> Running {
        let tailscale = self.path("bin/tailscale");
        let status = r#"{"BackendState":"Running","Self":{"HostName":"desk","OS":"linux",
            "UserID":1,"Online":true,"TailscaleIPs":["127.0.0.1"]}}"#;
        fs::write(&tailscale, format!("#!/bin/sh\necho '{status}'\n")).unwrap();
        fs::set_permissions(&tailscale, fs::Permissions::from_mode(0o755)).unwrap();
        let free = UdpSocket::bind("0.0.0.0:0").unwrap();
        let port = free.local_addr().unwrap().port().to_string();
        drop(free);
        let mut daemon = self.seal(PROGRAM, &["daemon", "--port", &port]);
        // It then starts no desktop part.
        daemon.env_remove("DISPLAY").stderr(Stdio::null());
        let daemon = Running(daemon.spawn().unwrap());
        wait_for("the daemon did not start", || self.murmur(&["status"]).0);
        fs::write(self.path("password"), "correct horse battery\n").unwrap();
        let setup =
            "setup --create home --machine desk --password-stdin --no-autostart --no-pin --yes";
        let setup: Vec<_> = setup.split(' ').collect();
        let mut setup = self.seal(PROGRAM, &setup);
        setup.stdin(fs::File::open(self.path("password")).unwrap());
        let output = setup.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        daemon
    }
}

#[test]
fn a_test_says_which_keys_arrive_and_does_nothing_else() {
    let home = Home::new();
    fs::write(home.path(".config/i3/config"), "").unwrap();
    // Without keys there is nothing to test.
    let (worked, said) = home.murmur(&["hotkeys", "test"]);
    assert!(!worked && said.contains("murmur hotkeys install"), "{said}");
    home.ok(&["hotkeys", "install", "--copy", "Super+Alt+Shift+C"]);
    let shown = home.ok(&["hotkeys"]);
    let usual = "\n  murmur hotkeys install --copy Ctrl+Alt+Shift+C\n";
    assert!(shown.contains(usual), "{shown}");
    assert!(shown.contains("`murmur hotkeys test`"), "{shown}");

    // What i3 runs for a key. There is no daemon and no clipboard here, so doing
    // more would fail.
    let test = home.test("60");
    for key in ["copy --notify", "copy --add --notify", "paste --notify"] {
        let said = home.ok(&key.split(' ').collect::<Vec<_>>());
        assert_eq!(said, "", "{key}");
    }
    home.ok(&["ui", "--toggle", "--notify"]);
    let output = test.wait_with_output().unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{said}");
    assert!(said.contains("received Alt+Shift+Super+C: Share"), "{said}");
    assert!(said.contains("All keys reach murmur"), "{said}");
    assert_eq!(home.notices(), "");

    // After the test they do their work again, and say why they cannot.
    assert!(!home.murmur(&["paste", "--notify"]).0);
    let notice = home.notices();
    assert!(
        notice.contains("murmur:") && notice.contains("Fix:"),
        "{notice}"
    );

    let test = home.test("1");
    let output = test.wait_with_output().unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(!output.status.success(), "{said}");
    for cause in [
        "No key reached",
        "1. You pressed other",
        "i3-msg reload",
        "Moonlight",
    ] {
        assert!(said.contains(cause), "{cause}: {said}");
    }
    assert!(!home.path("data/murmur/hotkeys-test").exists());
}

#[test]
fn each_press_says_what_it_did() {
    let mut home = Home::new();
    let Some(_screen) = home.screen(1100) else {
        return;
    };
    let _daemon = home.daemon();
    home.ok(&["clip", "copy", "a very secret plan, dear"]);
    home.notices();
    home.ok(&["paste", "--notify"]);
    let notice = home.notices();
    assert!(
        notice.contains("Ready to paste: text, 24 characters"),
        "{notice}"
    );
    assert!(!notice.contains("secret"), "{notice}");
    // What it just put there.
    let said = home.ok(&["copy", "--notify"]);
    assert!(said.contains("text, 24 characters"), "{said}");
    let notice = home.notices();
    assert!(notice.contains("Shared: text, 24 characters"), "{notice}");
    assert!(notice.contains("No other machine is online"), "{notice}");
    assert!(!notice.contains("secret"), "{notice}");

    home.ok(&["config", "set", "notifications", "off"]);
    home.ok(&["copy", "--notify"]);
    home.ok(&["paste", "--notify"]);
    assert_eq!(home.notices(), "");
    // An error is told all the same.
    assert!(!home.murmur(&["copy", "--add", "--notify"]).0);
    let notice = home.notices();
    assert!(
        notice.contains("holds text now. Fix: copy files first"),
        "{notice}"
    );
}

#[test]
fn i3_says_if_it_uses_the_keys() {
    let mut home = Home::new();
    let Some(_screen) = home.screen(1600) else {
        return;
    };
    let config = home.path(".config/i3/config");
    fs::write(&config, "font pango:monospace 8\n").unwrap();
    let mut i3 = home.seal("i3", &["-c", config.to_str().unwrap()]);
    let Ok(i3) = i3.stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
        eprintln!("i3 is missing, so this was not tested");
        return;
    };
    let _i3 = Running(i3);
    let tell = |arguments: &[&str]| {
        let output = home.seal("i3-msg", arguments).output().unwrap();
        output.status.success()
    };
    wait_for("i3 did not start", || tell(&["-t", "get_version"]));
    // As over SSH, where i3 cannot be told to reload.
    let mut install = home.seal(PROGRAM, &["hotkeys", "install"]);
    assert!(
        install
            .env_remove("DISPLAY")
            .output()
            .unwrap()
            .status
            .success()
    );
    let shown = home.ok(&["hotkeys"]);
    assert!(shown.contains("i3 has not loaded these keys"), "{shown}");
    let test = home.test("1").wait_with_output().unwrap();
    let said = String::from_utf8(test.stdout).unwrap();
    assert!(said.contains("1. i3 has not loaded the keys"), "{said}");
    let (_, said) = home.murmur(&["doctor"]);
    assert!(
        said.contains("i3 has not loaded the keys of murmur"),
        "{said}"
    );

    assert!(tell(&["reload"]));
    let shown = home.ok(&["hotkeys"]);
    assert!(!shown.contains("not loaded"), "{shown}");
    let (_, said) = home.murmur(&["doctor"]);
    assert!(said.contains("Ctrl+Alt+Shift+C copies"), "{said}");

    // A real key goes the whole way.
    let test = home.test("10");
    let press = home.seal("xdotool", &["key", "ctrl+alt+shift+v"]).status();
    if !press.is_ok_and(|status| status.success()) {
        eprintln!("xdotool is missing, so no key was pressed");
        drop(Running(test));
        return;
    }
    let output = test.wait_with_output().unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(said.contains("received Ctrl+Alt+Shift+V"), "{said}");
}
