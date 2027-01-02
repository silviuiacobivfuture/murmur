//! The real program in a home of its own, which has nothing of the desktop of
//! whoever runs this.
#![allow(dead_code)]

#[path = "../address/mod.rs"]
pub mod address;

use std::{
    fs,
    net::UdpSocket,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

pub const PROGRAM: &str = env!("CARGO_BIN_EXE_murmur");
pub const PATIENCE: Duration = Duration::from_secs(30);

/// Stopped even if a check fails.
pub struct Running(pub Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn wait_for(what: &str, mut is_there: impl FnMut() -> bool) {
    let begun = Instant::now();
    while !is_there() {
        assert!(begun.elapsed() < PATIENCE, "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub struct Home {
    pub folder: tempfile::TempDir,
    pub display: Option<String>,
}

impl Home {
    pub fn new() -> Self {
        let home = Self {
            folder: tempfile::tempdir().unwrap(),
            display: None,
        };
        fs::create_dir_all(home.path(".config/i3")).unwrap();
        fs::create_dir(home.path("bin")).unwrap();
        home
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Nothing of the desktop of whoever runs this is in its environment.
    pub fn seal(&self, program: impl AsRef<Path>, arguments: &[&str]) -> Command {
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
            .env("MURMUR_SILENT", "1")
            .stdin(Stdio::null());
        if let Some(display) = &self.display {
            command.env("DISPLAY", display);
        }
        command
    }

    /// Whether it worked, and all it said.
    pub fn murmur(&self, arguments: &[&str]) -> (bool, String) {
        let output = self.seal(PROGRAM, arguments).output().unwrap();
        let said = [&output.stdout[..], &output.stderr[..]].concat();
        (output.status.success(), String::from_utf8(said).unwrap())
    }

    pub fn ok(&self, arguments: &[&str]) -> String {
        let (worked, said) = self.murmur(arguments);
        assert!(worked, "{arguments:?}: {said}");
        said
    }

    /// What only the Human can do, as a script of theirs does it.
    pub fn human(&self, arguments: &[&str]) -> String {
        let arguments = [arguments, &["--password-stdin"]].concat();
        let mut command = self.seal(PROGRAM, &arguments);
        command.stdin(fs::File::open(self.path("password")).unwrap());
        let output = command.output().unwrap();
        assert!(output.status.success(), "{arguments:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Starts a test of the keys, and waits until it takes them.
    pub fn test(&self, seconds: &str) -> Child {
        let mut test = self.seal(PROGRAM, &["hotkeys", "test", "--seconds", seconds]);
        let test = test.stdout(Stdio::piped()).spawn().unwrap();
        wait_for("the test did not start", || {
            self.path("data/murmur/hotkeys-test").exists()
        });
        test
    }

    pub fn notices(&self) -> String {
        let file = self.path("data/murmur/notices/notices");
        let text = fs::read_to_string(&file).unwrap_or_default();
        let _ = fs::remove_file(file);
        text
    }

    /// A screen that nobody sees. `None` if Xvfb is missing.
    pub fn screen(&mut self, number: u32) -> Option<Running> {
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

    /// An i3 that uses the config of this home. `None` if i3 is missing.
    pub fn i3(&self) -> Option<Running> {
        let config = self.path(".config/i3/config");
        let mut i3 = self.seal("i3", &["-c", config.to_str().unwrap()]);
        let Ok(i3) = i3.stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
            eprintln!("i3 is missing, so this was not tested");
            return None;
        };
        let i3 = Running(i3);
        wait_for("i3 did not start", || self.i3_msg(&["-t", "get_version"]).0);
        Some(i3)
    }

    pub fn i3_msg(&self, arguments: &[&str]) -> (bool, String) {
        let output = self.seal("i3-msg", arguments).output().unwrap();
        let said = String::from_utf8(output.stdout).unwrap();
        (output.status.success(), said)
    }

    /// A daemon without a room, and a stand-in for `tailscale`.
    pub fn serve(&self) -> Running {
        let tailscale = self.path("bin/tailscale");
        let status = r#"{"BackendState":"Running","Self":{"HostName":"desk","OS":"linux",
            "UserID":1,"Online":true,"TailscaleIPs":["127.0.0.1"]}}"#;
        let status = status.replace("127.0.0.1", &address::own());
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
        daemon
    }

    /// The same with a room of its own.
    pub fn daemon(&self) -> Running {
        let daemon = self.serve();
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
