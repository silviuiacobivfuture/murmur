//! A new agent in a window, with the real program in all its parts: the daemon, the
//! desktop part, and what runs in the window. Claude Code is a stand-in. The terminal
//! is one too, or a real one on a display that nobody sees.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod address;
mod apart;
mod windowed;

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::json;
use windowed::*;

/// Looks like a Claude to murmur, and runs one command.
const OUTER: &str = r#"export CLAUDECODE=1 CLAUDE_CODE_ENTRYPOINT=cli
"$@" &
echo $! > "$HOME/inner"
wait $!"#;

/// What `OUTER` runs. Killing that would leave it behind.
struct Inner(std::path::PathBuf);

impl Drop for Inner {
    fn drop(&mut self) {
        let process = read(&self.0, "inner");
        let _ = Command::new("kill").arg(process.trim()).status();
        let began = Instant::now();
        while Path::new("/proc").join(process.trim()).exists() && began.elapsed() < PATIENCE {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[test]
fn an_agent_starts_in_a_window_and_its_window_ends_with_it() {
    if !apart::is_outside() {
        return;
    }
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
    client.until_place("myterm");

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

/// A command in a Claude is what starts the daemon where it does not start by itself. The
/// windows that open later are no part of that Claude, and what it runs itself is.
#[test]
fn a_daemon_that_a_claude_started_opens_windows_and_gives_that_claude_nothing() {
    if !apart::is_outside() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let home = &home.path().canonicalize().unwrap();
    prepare(home);
    fs::create_dir(home.join("bin/outer")).unwrap();
    program(home, "outer/claude", OUTER);
    let in_claude = |arguments: &[&str]| {
        let mut command = murmur(home, &[]);
        let sealed: Vec<_> = command
            .get_envs()
            .filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())))
            .collect();
        command = Command::new(home.join("bin/outer/claude"));
        command
            .arg(PROGRAM)
            .args(arguments)
            .env_clear()
            .envs(sealed);
        command.current_dir(home).stdin(Stdio::null());
        command
    };
    // It starts the desktop part by itself.
    let mut daemon = in_claude(&["daemon", "--port", &port()]);
    daemon.env("DISPLAY", ":4242").env("TERMINAL", "myterm");
    daemon.stdout(Stdio::null()).stderr(Stdio::null());
    let _claude = Running(loop {
        match daemon.spawn() {
            // Another test that starts a program holds the new file open for a moment.
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(Duration::from_millis(20));
            }
            started => break started.unwrap(),
        }
    });
    room(home);
    let _daemon = Inner(home.clone());
    let mut client = log_in(home);
    client.until_place("myterm");

    let folder = home.join("shop");
    fs::create_dir(&folder).unwrap();
    let allow = json!({ "ask": "allow", "machine": "desk", "allowed": true, "pin": "4071",
                        "folders": { "list": [folder], "any": false } });
    let reply = client.ask(&start(allow));
    assert_eq!(reply["start"], "done", "{reply}");
    let agent = json!({ "name": "api", "folder": folder });
    client.ask(&start(
        json!({ "ask": "new", "machine": "desk", "agent": agent }),
    ));
    client.until("it joins", |machine| {
        machine["facts"]["starts"]["now"][0]["step"] == "joined"
    });

    // `outer` would write its own process over that of the daemon.
    let process = read(home, "inner");
    let output = in_claude(&["started", "abc123"]).output().unwrap();
    fs::write(home.join("inner"), process).unwrap();
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(said.contains("login.agent"), "{said}");
    let address = json!({ "agent": "api", "machine": "desk" });
    let reply = client.ask(&start(json!({ "ask": "stop", "agent": address })));
    assert_eq!(reply["start"], "done", "{reply}");
    until_said(home, "closed", "closed");
}

/// A number from nowhere gets nothing, and the window says so before it closes.
#[test]
fn a_window_without_a_start_says_why() {
    if !apart::is_outside() {
        return;
    }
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

/// The process that has these words one after the other.
fn process_with(words: &[&str]) -> Option<String> {
    let wanted = words.join("\0");
    let mut all = fs::read_dir("/proc").unwrap().flatten();
    all.find_map(|entry| {
        let line = fs::read_to_string(entry.path().join("cmdline")).ok()?;
        let is_it = line.trim_end_matches('\0').ends_with(&wanted);
        is_it.then(|| entry.file_name().to_string_lossy().into_owned())
    })
}

/// As when the Human presses the cross of the window.
#[test]
fn a_real_terminal_opens_and_the_agent_ends_when_it_is_closed() {
    if !apart::is_outside() {
        return;
    }
    let display = format!(":{}", 5000 + std::process::id() % 900);
    let server = Command::new("Xvfb")
        .args([&display, "-nolisten", "tcp", "-noreset"])
        .stderr(Stdio::null())
        .spawn();
    let (Ok(server), true) = (server, Path::new("/usr/bin/xterm").exists()) else {
        assert!(
            std::env::var_os("CI").is_none(),
            "Xvfb and xterm are needed"
        );
        eprintln!("Xvfb or xterm is missing, so this was not tested");
        return;
    };
    let _server = Running(server);
    let socket = format!("/tmp/.X11-unix/X{}", &display[1..]);
    let began = Instant::now();
    while !Path::new(&socket).exists() {
        assert!(began.elapsed() < PATIENCE, "Xvfb did not start");
        std::thread::sleep(Duration::from_millis(50));
    }

    let home = tempfile::tempdir().unwrap();
    let home = &home.path().canonicalize().unwrap();
    let folder = home.join("it's $(touch x); \"b\"");
    fs::create_dir(&folder).unwrap();
    let (mut client, _running) = begin_at(home, &display, "xterm");
    let allow = json!({ "ask": "allow", "machine": "desk", "allowed": true, "pin": "4071",
                        "folders": { "list": [folder], "any": false } });
    let reply = client.ask(&start(allow));
    assert_eq!(reply["start"], "done", "{reply}");
    client.until_place("xterm");
    let agent = json!({ "name": "api", "folder": folder });
    let new = start(json!({ "ask": "new", "machine": "desk", "agent": agent }));
    let id = client.ask(&new)["id"].as_str().unwrap().to_owned();
    client.until("it joins", |machine| {
        machine["facts"]["starts"]["now"][0]["step"] == "joined"
    });
    until_said(home, "ready", "ready");
    assert!(read(home, "tty").starts_with("/dev/pts/"), "no terminal");
    assert_eq!(read(home, "folder").trim_end(), folder.to_string_lossy());

    let window = process_with(&["xterm", "-e", PROGRAM, "started", &id]);
    let window = window.expect("the window of xterm");
    let ended = Command::new("kill").arg(&window).status().unwrap();
    assert!(ended.success());
    client.until("it is offline", |machine| {
        machine["agents"][0]["status"] == "offline"
    });
}
