//! Agents whose Claude ended without saying so. A sleeping process stands in for
//! Claude Code, and the real program does what its hooks do.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    fs,
    io::Write,
    net::UdpSocket,
    os::unix::fs::PermissionsExt,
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
}

impl Desk {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let tailscale = folder.path().join("tailscale");
        let status = json!({
            "BackendState": "Running",
            "Self": {
                "HostName": "desk", "OS": "linux", "UserID": 1, "Online": true,
                "TailscaleIPs": ["127.0.0.1"]
            }
        });
        fs::write(&tailscale, format!("#!/bin/sh\necho '{status}'\n")).unwrap();
        fs::set_permissions(&tailscale, fs::Permissions::from_mode(0o755)).unwrap();
        let free = UdpSocket::bind("0.0.0.0:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let mut desk = Self {
            folder,
            port,
            daemon: None,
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
            .env("MURMUR_SOCKET", home.join("run/daemon.sock"))
            .env("PATH", format!("{}:/usr/bin:/bin", home.display()))
            .current_dir(home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn start(&mut self) {
        let port = self.port.to_string();
        let mut daemon = self.command(&["daemon", "--port", &port]);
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
    Process(Command::new("sleep").arg("600").spawn().unwrap())
}

#[test]
fn one_that_is_killed_at_work_is_closed_and_its_messages_wait_for_it() {
    let desk = Desk::new();
    let mut claude = desk.agent();
    // Not waited for, as in a terminal that does not look after its processes.
    claude.0.kill().unwrap();
    desk.until("offline");

    let sent = desk.ok(&["send", "builder@desk", "Is it done?"], "");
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
