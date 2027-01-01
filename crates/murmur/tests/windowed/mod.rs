//! A room whose desktop part opens windows, with stand-ins for Claude Code and the terminal.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::UdpSocket,
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::address;

pub const PROGRAM: &str = env!("CARGO_BIN_EXE_murmur");
pub const PATIENCE: Duration = Duration::from_secs(40);
pub const PASSWORD: &str = "correct horse battery";
pub const SESSION: &str = "1a2b3c4d-11c1-5252-8f83-b44272c89a39";

/// Runs what it gets, and notes how it was called.
pub const TERMINAL: &str = r#"printf '%s\n' "$@" > "$HOME/terminal"
shift
"$@" < /dev/null > "$HOME/screen" 2>&1
echo closed > "$HOME/closed""#;

/// Does what Claude Code does with the hooks that murmur gave it, and stays until it
/// is ended.
pub const CLAUDE: &str = r#"case "$1" in
  auth) exit 0 ;;
  agents) echo '[]'; exit 0 ;;
  --version) echo '2.1.357 (Claude Code)'; exit 0 ;;
esac
printf '%s\n' "$*" >> "$HOME/claude"
pwd > "$HOME/folder"
tty > "$HOME/tty"
export CLAUDE_PID=$$
input="{\"session_id\":\"SESSION\",\"cwd\":\"$HOME\",\"source\":\"startup\"}"
echo "$input" | "PROGRAM" hook handover > "$HOME/greeting"
echo "$input" | "PROGRAM" hook session-start > /dev/null
trap 'exit 0' TERM
echo ready >> "$HOME/ready"
while :; do sleep 0.1; done"#;

pub struct Running(pub Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn murmur(home: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(PROGRAM);
    let bin = home.join("bin");
    command
        .args(arguments)
        .env_clear()
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("HOME", home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("MURMUR_SOCKET", home.join("run/daemon.sock"))
        .env("MURMUR_SILENT", "1")
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

pub fn program(home: &Path, name: &str, body: &str) {
    let path = home.join("bin").join(name);
    let body = body.replace("PROGRAM", PROGRAM).replace("SESSION", SESSION);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

pub struct Client(BufReader<UnixStream>);

impl Client {
    pub fn new(home: &Path) -> Self {
        let stream = UnixStream::connect(home.join("run/daemon.sock")).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        Self(BufReader::new(stream))
    }

    pub fn ask(&mut self, request: &Value) -> Value {
        writeln!(self.0.get_mut(), "{request}").unwrap();
        let mut line = String::new();
        self.0.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    pub fn until(&mut self, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        let began = Instant::now();
        loop {
            let status = self.ask(&json!({ "request": "status" }));
            let machine = status["machines"][0].clone();
            if done(&machine) {
                return machine;
            }
            assert!(began.elapsed() < PATIENCE, "{what}: {machine:#}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Until the desktop part offers this terminal.
    pub fn until_place(&mut self, terminal: &str) {
        let began = Instant::now();
        loop {
            let place = self.ask(&start(json!({ "ask": "look", "machine": "desk" })));
            if place["terminal"] == terminal {
                assert_eq!(place["missing"], Value::Null, "{place}");
                return;
            }
            assert!(began.elapsed() < PATIENCE, "{place}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

pub fn read(home: &Path, name: &str) -> String {
    fs::read_to_string(home.join(name)).unwrap_or_default()
}

pub fn until_said(home: &Path, name: &str, text: &str) {
    let began = Instant::now();
    while !read(home, name).contains(text) {
        assert!(began.elapsed() < PATIENCE, "{name}: {}", read(home, name));
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Nothing is there at this display, and the stand-in needs none.
pub fn begin(home: &Path) -> (Client, [Running; 2]) {
    begin_at(home, ":4242", "myterm")
}

/// A room with a PIN, whose daemon and desktop part run.
pub fn begin_at(home: &Path, display: &str, terminal: &str) -> (Client, [Running; 2]) {
    prepare(home);
    let daemon = Running(
        murmur(home, &["daemon", "--port", &port()])
            .spawn()
            .unwrap(),
    );
    room(home);
    let mut desktop = murmur(home, &["desktop"]);
    desktop.env("DISPLAY", display).env("TERMINAL", terminal);
    let desktop = Running(desktop.spawn().unwrap());
    (log_in(home), [daemon, desktop])
}

pub fn port() -> String {
    let free = UdpSocket::bind("0.0.0.0:0").unwrap();
    free.local_addr().unwrap().port().to_string()
}

pub fn prepare(home: &Path) {
    fs::create_dir_all(home.join("bin")).unwrap();
    fs::create_dir_all(home.join(".claude/plugins")).unwrap();
    let plugins = json!({ "version": 2, "plugins": { "murmur@murmur": [{ "scope": "user" }] } });
    let list = home.join(".claude/plugins/installed_plugins.json");
    fs::write(list, plugins.to_string()).unwrap();
    let net = r#"echo '{"BackendState":"Running","Self":{"HostName":"desk","OS":"linux","UserID":1,"Online":true,"TailscaleIPs":["127.0.0.1"]}}'"#;
    let net = net.replace("127.0.0.1", &address::own());
    for (name, body) in [
        ("tailscale", net.as_str()),
        ("claude", CLAUDE),
        ("myterm", TERMINAL),
        ("systemctl", "exit 1"),
        ("systemd-run", "exit 1"),
        ("loginctl", "exit 1"),
        ("sudo", "exit 1"),
    ] {
        program(home, name, body);
    }
}

/// Once the daemon runs.
pub fn room(home: &Path) {
    let began = Instant::now();
    while UnixStream::connect(home.join("run/daemon.sock")).is_err() {
        assert!(began.elapsed() < PATIENCE, "the daemon did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut client = Client::new(home);
    for request in [
        json!({ "request": "create_session", "session": "home", "machine": "desk",
                "password": PASSWORD, "another": false }),
        json!({ "request": "set_pin", "current": null, "new": "4071", "password": PASSWORD }),
    ] {
        let reply = client.ask(&request);
        assert_ne!(reply["reply"], "failed", "{reply}");
    }
}

pub fn log_in(home: &Path) -> Client {
    let mut client = Client::new(home);
    let login = json!({ "request": "login", "ask": "in", "password": PASSWORD, "once": true });
    let reply = client.ask(&login);
    assert_eq!(reply["reply"], "login", "{reply}");
    client.ask(&json!({ "request": "unlock", "pin": "4071" }));
    client
}

pub fn start(more: Value) -> Value {
    let mut request = json!({ "request": "start" });
    for (key, value) in more.as_object().unwrap() {
        request[key] = value.clone();
    }
    request
}
