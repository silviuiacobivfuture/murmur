//! A home folder for the real program, with a stand-in for `tailscale`.

use std::{
    fs,
    io::Write,
    net::UdpSocket,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Child, Command, Output, Stdio},
    sync::mpsc::{RecvTimeoutError, channel},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{address, apart};

/// Outside of Linux, every page has the same address here.
pub fn page_lock() -> fs::File {
    let lock = fs::File::create("/tmp/murmur-test-page.lock");
    lock.and_then(|it| it.lock().map(|()| it)).unwrap()
}
pub const PROGRAM: &str = env!("CARGO_BIN_EXE_murmur");
pub const PATIENCE: Duration = Duration::from_secs(20);
pub const LIMIT: Duration = Duration::from_secs(90);

pub struct Home {
    pub folder: TempDir,
    pub port: u16,
    pub daemon: Option<Child>,
}

impl Drop for Home {
    fn drop(&mut self) {
        if let Some(mut daemon) = self.daemon.take() {
            let _ = daemon.kill();
            let _ = daemon.wait();
        }
    }
}

impl Home {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let bin = folder.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let status = json!({
            "BackendState": "Running",
            "Self": {
                "HostName": "desk", "OS": "linux", "UserID": 1, "Online": true,
                "TailscaleIPs": [address::own()]
            }
        });
        let tailscale = bin.join("tailscale");
        fs::write(&tailscale, format!("#!/bin/sh\necho '{status}'\n")).unwrap();
        fs::set_permissions(&tailscale, fs::Permissions::from_mode(0o755)).unwrap();
        let free = UdpSocket::bind("0.0.0.0:0").unwrap();
        let port = free.local_addr().unwrap().port();
        Self {
            folder,
            port,
            daemon: None,
        }
    }

    /// Where the daemon keeps its data, which depends on the system.
    pub fn data(&self) -> PathBuf {
        let base = if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            "data"
        };
        self.folder.path().join(base).join("murmur")
    }

    pub fn command(&self, arguments: &[&str]) -> Command {
        let home = self.folder.path();
        let mut command = Command::new(PROGRAM);
        command
            .args(arguments)
            .env_clear()
            // Else notices would appear on the desktop of whoever runs this.
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("MURMUR_SOCKET", home.join("run/daemon.sock"))
            .env("MURMUR_SILENT", "1")
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", home.join("bin").display()),
            )
            .current_dir(home)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    pub fn start(&mut self) {
        let port = self.port.to_string();
        let daemon = self.command(&["daemon", "--port", &port]).spawn().unwrap();
        self.daemon = Some(daemon);
        let started = Instant::now();
        while self.run(&["status"], "").status.code() == Some(3) {
            assert!(started.elapsed() < PATIENCE, "the daemon did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Creates a room, which turns the page on.
    pub fn set_up(&self) {
        let setup =
            "setup --create home --machine desk --password-stdin --no-autostart --no-pin --yes";
        let setup: Vec<_> = setup.split(' ').collect();
        self.ok(&setup, "correct horse battery\n");
    }

    /// Stops it as a service manager would.
    pub fn stop(&mut self) {
        let mut daemon = self.daemon.take().unwrap();
        let stop = Command::new("kill").arg(daemon.id().to_string()).status();
        assert!(stop.unwrap().success());
        assert!(daemon.wait().unwrap().success(), "it did not stop cleanly");
    }

    pub fn run(&self, arguments: &[&str], input: &str) -> Output {
        self.run_it(self.command(arguments), input)
    }

    pub fn run_it(&self, mut command: Command, input: &str) -> Output {
        let command = command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.stderr(Stdio::piped()).spawn().unwrap();
        // A command that fails early does not read its input.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        // One that waits for a person would otherwise hold up everything.
        let pid = child.id().to_string();
        let (done, waiting) = channel::<()>();
        std::thread::spawn(move || {
            if waiting.recv_timeout(LIMIT) == Err(RecvTimeoutError::Timeout) {
                let _ = Command::new("kill").args(["-KILL", &pid]).status();
            }
        });
        let output = child.wait_with_output().unwrap();
        drop(done);
        output
    }

    pub fn ok(&self, arguments: &[&str], input: &str) -> String {
        let output = self.run(arguments, input);
        let (out, err) = (text(&output.stdout), text(&output.stderr));
        assert!(output.status.success(), "{arguments:?}: {out}{err}");
        out
    }

    /// What only the Human can do, as a script of theirs does it.
    /// It is not below this test, which stands in for Claude Code.
    pub fn human(&self, arguments: &[&str]) -> String {
        let mut command = self.command(&[]);
        command = {
            let mut apart = Command::new("python3");
            apart.args(["-c", apart::APART, PROGRAM]).args(arguments);
            apart.arg("--password-stdin").env_clear();
            let variables = command.get_envs();
            apart.envs(variables.filter_map(|(name, value)| Some((name, value?))));
            apart
        };
        command.current_dir(self.folder.path());
        let output = self.run_it(command, "correct horse battery\n");
        let (out, err) = (text(&output.stdout), text(&output.stderr));
        assert!(output.status.success(), "{arguments:?}: {out}{err}");
        out
    }

    pub fn json(&self, arguments: &[&str]) -> Value {
        serde_json::from_str(&self.ok(arguments, "")).unwrap()
    }

    pub fn hook(&self, event: &str, mut input: Value) -> Output {
        input["session_id"] = "s1".into();
        self.run(&["hook", event], &input.to_string())
    }
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
