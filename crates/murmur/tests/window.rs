//! A new agent in a window, with the real program in all its parts: the daemon, the
//! desktop part, and what runs in the window. The terminal and Claude Code are
//! stand-ins, so no window opens where these tests run.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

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

const PROGRAM: &str = env!("CARGO_BIN_EXE_murmur");
const PATIENCE: Duration = Duration::from_secs(40);
const PASSWORD: &str = "correct horse battery";
const SESSION: &str = "1a2b3c4d-11c1-5252-8f83-b44272c89a39";

/// Runs what it gets, and notes how it was called.
const TERMINAL: &str = r#"printf '%s\n' "$@" > "$HOME/terminal"
shift
"$@" < /dev/null > "$HOME/screen" 2>&1
echo closed > "$HOME/closed""#;

/// Does what Claude Code does with the hooks that murmur gave it, and stays until it
/// is ended.
const CLAUDE: &str = r#"case "$1" in
  auth) exit 0 ;;
  agents) echo '[]'; exit 0 ;;
  --version) echo '2.1.357 (Claude Code)'; exit 0 ;;
esac
printf '%s\n' "$*" >> "$HOME/claude"
pwd > "$HOME/folder"
export CLAUDE_PID=$$
input="{\"session_id\":\"SESSION\",\"cwd\":\"$HOME\",\"source\":\"startup\"}"
echo "$input" | "PROGRAM" hook handover > "$HOME/greeting"
echo "$input" | "PROGRAM" hook session-start > /dev/null
trap 'exit 0' TERM
echo ready >> "$HOME/ready"
while :; do sleep 0.1; done"#;

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn murmur(home: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(PROGRAM);
    let bin = home.join("bin");
    command
        .args(arguments)
        .env_clear()
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("HOME", home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("MURMUR_SOCKET", home.join("run/daemon.sock"))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn program(home: &Path, name: &str, body: &str) {
    let path = home.join("bin").join(name);
    let body = body.replace("PROGRAM", PROGRAM).replace("SESSION", SESSION);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Client(BufReader<UnixStream>);

impl Client {
    fn new(home: &Path) -> Self {
        let stream = UnixStream::connect(home.join("run/daemon.sock")).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        Self(BufReader::new(stream))
    }

    fn ask(&mut self, request: &Value) -> Value {
        writeln!(self.0.get_mut(), "{request}").unwrap();
        let mut line = String::new();
        self.0.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn until(&mut self, what: &str, done: impl Fn(&Value) -> bool) -> Value {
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
}

fn read(home: &Path, name: &str) -> String {
    fs::read_to_string(home.join(name)).unwrap_or_default()
}

fn until_said(home: &Path, name: &str, text: &str) {
    let began = Instant::now();
    while !read(home, name).contains(text) {
        assert!(began.elapsed() < PATIENCE, "{name}: {}", read(home, name));
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A room with a PIN, whose daemon and desktop part run.
fn begin(home: &Path) -> (Client, [Running; 2]) {
    fs::create_dir_all(home.join("bin")).unwrap();
    fs::create_dir_all(home.join(".claude/plugins")).unwrap();
    let plugins = json!({ "version": 2, "plugins": { "murmur@murmur": [{ "scope": "user" }] } });
    let list = home.join(".claude/plugins/installed_plugins.json");
    fs::write(list, plugins.to_string()).unwrap();
    let net = r#"echo '{"BackendState":"Running","Self":{"HostName":"desk","OS":"linux","UserID":1,"Online":true,"TailscaleIPs":["127.0.0.1"]}}'"#;
    for (name, body) in [
        ("tailscale", net),
        ("claude", CLAUDE),
        ("myterm", TERMINAL),
        ("systemctl", "exit 1"),
        ("systemd-run", "exit 1"),
        ("loginctl", "exit 1"),
        ("sudo", "exit 1"),
    ] {
        program(home, name, body);
    }
    let free = UdpSocket::bind("0.0.0.0:0").unwrap();
    let port = free.local_addr().unwrap().port().to_string();
    drop(free);
    let daemon = Running(murmur(home, &["daemon", "--port", &port]).spawn().unwrap());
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
    // Nothing is there at this display, and no window needs it.
    let mut desktop = murmur(home, &["desktop"]);
    desktop.env("DISPLAY", ":4242").env("TERMINAL", "myterm");
    let desktop = Running(desktop.spawn().unwrap());
    let mut client = Client::new(home);
    client.ask(&json!({ "request": "unlock", "pin": "4071" }));
    (client, [daemon, desktop])
}

fn start(more: Value) -> Value {
    let mut request = json!({ "request": "start" });
    for (key, value) in more.as_object().unwrap() {
        request[key] = value.clone();
    }
    request
}

#[test]
fn an_agent_starts_in_a_window_and_its_window_ends_with_it() {
    let home = tempfile::tempdir().unwrap();
    let home = &home.path().canonicalize().unwrap();
    // No part of it may be taken for a command.
    let folder = home.join("it's $(touch x); \"b\"");
    fs::create_dir(&folder).unwrap();
    let (mut client, _running) = begin(home);
    let allow = json!({ "ask": "allow", "machine": "desk", "allowed": true, "pin": "4071",
                        "folders": { "list": [folder], "any": false } });
    let reply = client.ask(&start(allow));
    assert_eq!(reply["start"], "done", "{reply}");
    let began = Instant::now();
    loop {
        let place = client.ask(&start(json!({ "ask": "look", "machine": "desk" })));
        if place["terminal"] == "myterm" {
            assert_eq!(place["missing"], Value::Null, "{place}");
            break;
        }
        assert!(began.elapsed() < PATIENCE, "{place}");
        std::thread::sleep(Duration::from_millis(100));
    }

    let agent = json!({ "name": "api", "folder": folder, "model": "opus" });
    let new = start(json!({ "ask": "new", "machine": "desk", "agent": agent }));
    let id = client.ask(&new)["id"].as_str().unwrap().to_owned();
    client.until("it joins", |machine| {
        machine["facts"]["starts"]["now"][0]["step"] == "joined"
    });
    // Others can read this line.
    let line = read(home, "terminal");
    assert_eq!(
        line.lines().collect::<Vec<_>>(),
        ["-e", PROGRAM, "started", &id]
    );
    assert_eq!(read(home, "folder").trim_end(), folder.to_string_lossy());
    assert!(!folder.join("x").exists() && !home.join("x").exists());
    let called = read(home, "claude");
    assert!(called.starts_with("--name api --model opus"), "{called}");
    until_said(home, "greeting", "api@desk");
    client.until("it can be restarted", |machine| {
        machine["facts"]["restartable"][0] == "api"
    });

    // It can be restarted before its hooks are done, and would not say `ready` then.
    until_said(home, "ready", "ready");
    let address = json!({ "agent": "api", "machine": "desk" });
    let restart = json!({ "request": "restart_agent", "agent": address });
    let reply = client.ask(&restart);
    assert_ne!(reply["reply"], "failed", "{reply}");
    until_said(home, "claude", "--resume");
    // Its hooks are done. One that outlives it would say that it is there.
    until_said(home, "ready", "ready\nready");
    let again = read(home, "claude");
    let again = again.lines().last().unwrap();
    assert!(again.contains(&format!("--resume {SESSION}")), "{again}");
    client.until("it is back", |machine| {
        machine["facts"]["restartable"][0] == "api" && machine["agents"][0]["status"] != "offline"
    });

    let reply = client.ask(&start(json!({ "ask": "stop", "agent": address })));
    assert_eq!(reply["start"], "done", "{reply}");
    until_said(home, "closed", "closed");
    // It can come back in a window of its own.
    client.until("it is offline", |machine| {
        machine["agents"][0]["status"] == "offline" && machine["facts"]["restartable"][0] == "api"
    });
}

/// A number from nowhere gets nothing, and the window says so before it closes.
#[test]
fn a_window_without_a_start_says_why() {
    let home = tempfile::tempdir().unwrap();
    let home = &home.path().canonicalize().unwrap();
    let (_client, _running) = begin(home);
    let mut window = murmur(home, &["started", "abc123"]);
    window.stdout(Stdio::piped()).stderr(Stdio::piped());
    let output = window.output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(said.contains("murmur explain start.over"), "{said}");
    assert!(read(home, "claude").is_empty());
}
