//! Agents whose Claude ended without saying so. A sleeping process stands in for
//! Claude Code, and the real program does what its hooks do.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(target_os = "linux")]
#[path = "closed/lead.rs"]
mod lead;
#[cfg(unix)]
#[path = "closed/steps.rs"]
mod steps;

mod address;
mod apart;

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::UdpSocket,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tempfile::TempDir;

const PATIENCE: Duration = Duration::from_secs(30);
/// Longer than the daemon needs to notice an end, so that a mistake shows.
const CALM: Duration = Duration::from_secs(12);

/// Ends with the test, whatever happens in it.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Desk {
    folder: TempDir,
    port: u16,
    daemon: Option<Process>,
    /// murmur waits only a moment before it acts by itself.
    is_quick: bool,
    /// The part of murmur that shows notifications. On macOS and Windows it
    /// would start with the daemon, take shortcuts there, and outlive the test,
    /// so this keeps its place.
    _desktop: fs::File,
}

impl Desk {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let status = json!({
            "BackendState": "Running",
            "CurrentTailnet": {"Name": "home.example"}, "ControlURL": "https://head.example",
            "Self": {
                "HostName": "desk", "OS": "linux", "UserID": 1, "Online": true,
                "TailscaleIPs": [address::own()]
            }
        });
        install_tailscale(folder.path(), &status.to_string());
        let port = UdpSocket::bind("0.0.0.0:0").unwrap().local_addr();
        let port = port.unwrap().port();
        let beside = if cfg!(windows) { "data/murmur" } else { "run" };
        let beside = folder.path().join(beside);
        fs::create_dir_all(&beside).unwrap();
        let desktop = fs::File::create(beside.join("desktop.lock")).unwrap();
        desktop.try_lock().unwrap();
        let mut desk = Self {
            folder,
            port,
            daemon: None,
            is_quick: false,
            _desktop: desktop,
        };
        desk.start();
        let setup = "setup --create home --machine desk --password-stdin --no-autostart \
                     --no-pin --yes";
        let setup: Vec<_> = setup.split_whitespace().collect();
        desk.ok(&setup, "correct horse battery\n");
        desk
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let home = self.folder.path();
        let mut command = Command::new(env!("CARGO_BIN_EXE_murmur"));
        command
            .args(arguments)
            .env_clear()
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("MURMUR_SOCKET", self.socket())
            .env("MURMUR_SILENT", "1")
            .env("PATH", format!("{}:/usr/bin:/bin", home.display()))
            .current_dir(home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        command
            .env("SystemRoot", std::env::var_os("SystemRoot").unwrap())
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("USERNAME", "somebody")
            .env("USERPROFILE", home)
            .env("LOCALAPPDATA", home.join("data"))
            .env("ProgramFiles", home)
            .env("TEMP", home)
            .env("TMP", home);
        command
    }

    fn socket(&self) -> PathBuf {
        let home = self.folder.path();
        if cfg!(windows) {
            let name = home.file_name().unwrap().to_string_lossy();
            return format!(r"\\.\pipe\murmur-closed-{name}").into();
        }
        home.join("run/daemon.sock")
    }

    fn start(&mut self) {
        let port = self.port.to_string();
        let mut daemon = self.command(&["daemon", "--port", &port]);
        if self.is_quick {
            daemon.env("MURMUR_TEST_TIMES", "1");
        }
        let daemon = daemon.stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        self.daemon = Some(Process(daemon.unwrap()));
        let started = Instant::now();
        while self.run(self.command(&["status"]), "").status.code() == Some(3) {
            assert!(started.elapsed() < PATIENCE, "the daemon did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn run(&self, mut command: Command, input: &str) -> Output {
        let mut child = command.spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        child.wait_with_output().unwrap()
    }

    fn ok(&self, arguments: &[&str], input: &str) -> String {
        let output = self.run(self.command(arguments), input);
        assert!(output.status.success(), "{arguments:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// What only the Human can do, as a script of theirs does it.
    fn human(&self, arguments: &[&str]) -> String {
        let arguments = [arguments, &["--password-stdin"]].concat();
        self.ok(&arguments, "correct horse battery\n")
    }

    fn command_of(&self, claude: &Process, arguments: &[&str]) -> Command {
        let mut command = self.command(arguments);
        command.env("CLAUDE_PID", claude.0.id().to_string());
        command
    }

    fn hook(&self, claude: &Process, session: &str, event: &str, mut input: Value) {
        input["session_id"] = session.into();
        let hook = self.command_of(claude, &["hook", event]);
        assert!(self.run(hook, &input.to_string()).status.success());
    }

    /// The hook that waits for messages, which runs until it gets one.
    fn wait(&self, claude: &Process) -> Process {
        let mut hook = self.command_of(claude, &["hook", "wait"]).spawn().unwrap();
        let mut input = hook.stdin.take().unwrap();
        input.write_all(br#"{"session_id":"s1"}"#).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        Process(hook)
    }

    /// An agent called `builder`, in the middle of its first turn.
    fn agent(&self) -> Process {
        let claude = claude();
        let prompt = json!({"prompt": "/murmur builder"});
        self.hook(&claude, "s1", "user-prompt-submit", prompt);
        let mut skill = self.command_of(&claude, &["skill", "builder"]);
        skill.env("CLAUDE_CODE_SESSION_ID", "s1");
        assert!(self.run(skill, "").status.success());
        assert_eq!(self.state(), "working");
        claude
    }

    fn state(&self) -> String {
        let status = self.ok(&["status", "--json"], "");
        let status: Value = serde_json::from_str(&status).unwrap();
        let agent = &status["machines"][0]["agents"][0];
        agent["status"].as_str().unwrap_or("none").into()
    }

    fn until(&self, state: &str) {
        let started = Instant::now();
        while self.state() != state {
            assert!(started.elapsed() < PATIENCE, "it stayed {}", self.state());
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn stays(&self, state: &str) {
        let started = Instant::now();
        while started.elapsed() < CALM {
            assert_eq!(self.state(), state, "after {:?}", started.elapsed());
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn claude() -> Process {
    let (program, arguments) = match cfg!(windows) {
        true => ("ping", &["-n", "600", "127.0.0.1"][..]),
        false => ("sleep", &["600"][..]),
    };
    let mut claude = Command::new(program);
    Process(
        claude
            .args(arguments)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    )
}

/// A stand-in that always says the same.
#[cfg(unix)]
fn install_tailscale(home: &Path, status: &str) {
    use std::os::unix::fs::PermissionsExt;
    let program = home.join("tailscale");
    fs::write(&program, format!("#!/bin/sh\necho '{status}'\n")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
}

/// murmur looks only for a real program there, and not for a script.
#[cfg(windows)]
fn install_tailscale(home: &Path, status: &str) {
    let folder = home.join("Tailscale");
    fs::create_dir(&folder).unwrap();
    let source = folder.join("tailscale.rs");
    let code = format!("fn main() {{ println!(\"{{}}\", {status:?}); }}");
    fs::write(&source, code).unwrap();
    let mut compiler = Command::new("rustc");
    compiler
        .arg(&source)
        .arg("-o")
        .arg(folder.join("tailscale.exe"));
    assert!(compiler.status().unwrap().success());
}

#[test]
fn one_that_is_killed_at_work_is_closed_and_its_messages_wait_for_it() {
    if !apart::is_outside() {
        return;
    }
    let desk = Desk::new();
    let mut claude = desk.agent();
    // Not waited for, as in a terminal that does not look after its processes.
    claude.0.kill().unwrap();
    desk.until("offline");

    let sent = desk.human(&["send", "builder@desk", "Is it done?"]);
    assert!(sent.contains("opened again"), "{sent}");
    assert!(!sent.contains("wak") && !sent.contains("woken"), "{sent}");
    let history = desk.ok(&["history"], "");
    assert!(
        history.contains("waits until Claude is opened"),
        "{history}"
    );
    assert!(!history.contains("waking"), "{history}");

    // The Human opens it again and types nothing.
    let again = self::claude();
    desk.hook(&again, "s1", "session-start", json!({"source": "resume"}));
    assert_eq!(desk.state(), "idle");
    let mut hook = desk.wait(&again);
    assert_eq!(hook.0.wait().unwrap().code(), Some(2), "it was not woken");
    assert_eq!(desk.state(), "working");
    let history = desk.ok(&["history"], "");
    assert!(!history.contains("waits until"), "{history}");
}

#[test]
fn one_that_is_killed_before_its_first_turn_ended_is_closed() {
    let desk = Desk::new();
    let claude = desk.agent();
    desk.hook(&claude, "s1", "session-start", json!({"source": "resume"}));
    assert_eq!(desk.state(), "idle");
    drop(claude);
    desk.until("offline");
}

#[test]
fn an_idle_one_stays_so_without_its_hook_and_after_a_restart() {
    let mut desk = Desk::new();
    let claude = desk.agent();
    desk.hook(&claude, "s1", "stop", json!({}));
    drop(desk.wait(&claude));
    desk.stays("idle");

    desk.daemon = None;
    desk.start();
    desk.until("idle");
    desk.stays("idle");

    // It ends while no daemon is there to notice.
    desk.daemon = None;
    drop(claude);
    desk.start();
    desk.stays("offline");
}

#[test]
fn a_session_that_its_claude_left_is_closed() {
    let desk = Desk::new();
    let claude = desk.agent();
    desk.hook(&claude, "s1", "session-end", json!({"reason": "clear"}));
    assert_eq!(desk.state(), "offline");
    desk.hook(&claude, "s2", "session-start", json!({"source": "clear"}));
    desk.stays("offline");
}

/// No daemon is there to send it away, and Claude Code does not end it either.
/// Elsewhere it notices only if Claude itself started it, as it does really.
#[cfg(any(target_os = "linux", windows))]
#[test]
fn a_hook_that_waits_ends_with_its_claude_even_without_a_daemon() {
    let mut desk = Desk::new();
    let claude = desk.agent();
    let mut hook = desk.wait(&claude);
    desk.daemon = None;
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(hook.0.try_wait().unwrap(), None, "its Claude still runs");
    drop(claude);
    let killed = Instant::now();
    while hook.0.try_wait().unwrap().is_none() {
        assert!(killed.elapsed() < PATIENCE, "it waits for nobody");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The server keeps the session that it was started with. Only the process that
/// started it, which is this test here, leads to the one that its Claude is in.
#[test]
fn the_tools_follow_claude_to_another_session() {
    let desk = Desk::new();
    let run = |arguments: &[&str], session: &str, input: &str| {
        let mut command = desk.command(arguments);
        command.env("CLAUDE_PID", std::process::id().to_string());
        command.env("CLAUDE_CODE_SESSION_ID", session);
        let output = desk.run(command, input);
        assert!(output.status.success(), "{output:?}");
    };
    for (session, name) in [("s1", "builder"), ("s2", "docs")] {
        run(&["skill", name], session, "");
    }
    let start = |session: &str, source: &str| {
        let input = json!({"session_id": session, "source": source}).to_string();
        run(&["hook", "session-start"], session, &input);
    };
    start("s1", "startup");
    let mut server = desk.command(&["mcp"]);
    // Of another Claude, from which this one was started.
    server.env("CLAUDE_PID", "1");
    server.env("CLAUDE_CODE_SESSION_ID", "s1");
    let mut server = Process(server.spawn().unwrap());
    let mut input = server.0.stdin.take().unwrap();
    let output = BufReader::new(server.0.stdout.take().unwrap());
    let (lines, answers) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        output
            .lines()
            .try_for_each(|line| lines.send(line.unwrap()))
    });
    let mut ask = |id: u32, method: &str, params: Value| {
        let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(input, "{request}").unwrap();
        let answer = answers.recv_timeout(PATIENCE).unwrap();
        if id == 0 {
            let method = "notifications/initialized";
            writeln!(input, "{}", json!({"jsonrpc": "2.0", "method": method})).unwrap();
        }
        answer
    };
    let client = json!({"name": "test", "version": "1"});
    let hello = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": client});
    ask(0, "initialize", hello);
    let status = json!({"name": "status", "arguments": {}});
    let before = ask(1, "tools/call", status.clone());
    assert!(before.contains("You are builder@desk"), "{before}");
    start("s2", "resume");
    let after = ask(2, "tools/call", status);
    assert!(after.contains("You are docs@desk"), "{after}");
}
