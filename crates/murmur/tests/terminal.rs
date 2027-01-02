//! The real program on a real terminal, started as the installer does it: the
//! script comes through standard input, so setup gets `/dev/tty` instead. That
//! once failed on macOS, at the first password.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod address;
mod typist;

use std::{
    fs,
    net::UdpSocket,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use typist::TYPIST;

const PROGRAM: &str = env!("CARGO_BIN_EXE_murmur");

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn prepare(home: &Path, program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("HOME", home)
        .env("TERM", "xterm")
        .env("XDG_DATA_HOME", home.join("data"))
        .env("MURMUR_SOCKET", home.join("run/daemon.sock"))
        .env("MURMUR_SILENT", "1")
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", home.join("bin").display()),
        )
        .current_dir(home)
        .stdin(Stdio::null());
    command
}

/// Programs that must not be the real ones, and murmur's daemon.
fn start(home: &Path) -> Daemon {
    fs::create_dir(home.join("bin")).unwrap();
    let status = r#"{"BackendState":"Running","Self":{"HostName":"desk","OS":"linux","UserID":1,"Online":true,"TailscaleIPs":["127.0.0.1"]}}"#;
    let status = status.replace("127.0.0.1", &address::own());
    let programs = [
        ("tailscale", format!("echo '{status}'")),
        ("claude", "echo '2.1.357 (Claude Code)'".into()),
        ("systemctl", "exit 1".into()),
        ("launchctl", "exit 1".into()),
        ("sudo", "exit 1".into()),
    ];
    for (name, body) in programs {
        let path = home.join("bin").join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let free = UdpSocket::bind("0.0.0.0:0").unwrap();
    let port = free.local_addr().unwrap().port().to_string();
    drop(free);
    let mut daemon = prepare(home, PROGRAM);
    daemon.args(["daemon", "--port", &port]);
    daemon.stdout(Stdio::null()).stderr(Stdio::null());
    let daemon = Daemon(daemon.spawn().unwrap());
    let started = Instant::now();
    while !home.join("run/daemon.sock").exists() {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
    daemon
}

/// What was on the terminal, and the exit code.
fn typed(home: &Path, line: &str, answers: &str) -> (String, i32) {
    let output = prepare(home, "python3")
        .args(["-c", TYPIST, answers, "sh", "-c"])
        .arg(format!("'{PROGRAM}' {line} </dev/tty"))
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.is_empty(), "{shown}\n{errors}");
    (shown, output.status.code().unwrap())
}

#[test]
fn setup_reads_a_password_when_its_input_is_the_controlling_terminal() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path();
    let _daemon = start(home);
    let setup = "setup --create home --machine desk --no-autostart --no-pin --yes";
    let (shown, code) = typed(
        home,
        setup,
        "New murmur password=correct horse battery<enter>\n\
         Repeat the password=correct horse battery<enter>",
    );
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("both are the same"), "{shown}");
    assert!(!shown.contains("correct horse"), "{shown}");
}

/// Everything that a person sees the first time, with arrow keys.
#[test]
fn setup_can_be_walked_through_with_keys_and_stopped_at_any_time() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path();
    let _daemon = start(home);
    let setup = "setup --no-autostart";
    for (stop, code) in [("<ctrl-c>", 130), ("<esc>", 130)] {
        let answers = format!("What would you like?={stop}");
        let (shown, ended) = typed(home, setup, &answers);
        assert_eq!(ended, code, "{shown}");
        assert!(shown.contains("To go on, run"), "{shown}");
        // The cursor is back.
        assert!(
            shown.rfind("\x1b[?25h") > shown.rfind("\x1b[?25l"),
            "{shown}"
        );
    }
    let answers = "What would you like?=<down><down><enter>\n\
         Name of the new room=<enter>\n\
         New murmur password=correct horse battery<enter>\n\
         Repeat the password=correct horse battery<enter>\n\
         Set a PIN now?=<enter>\n\
         Add murmur to Claude Code?=n\n\
         What do you want to do?=<esc>";
    let (shown, code) = typed(home, &format!("{setup} --machine tower"), answers);
    assert_eq!(code, 0, "{shown}");
    for part in [
        "Step 1 of 3",
        "This machine is on the net",
        "Step 2 of 3",
        "Your room and your password",
        "Step 3 of 3",
        "The first agent answers",
        "To go on, run",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    assert!(!shown.contains("correct horse"), "{shown}");

    // It goes on at the last step, and does not repeat the others.
    let again = "Add murmur to Claude Code?=n\nWhat do you want to do?=<esc>";
    let (shown, code) = typed(home, setup, again);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("Step 3 of 3"), "{shown}");
    assert!(!shown.contains("Step 1") && !shown.contains("Step 2"));

    // Without a command, it shows how things are now.
    let (shown, code) = typed(home, "", "");
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("tower"), "{shown}");
    assert!(shown.contains("Nothing waits for you"), "{shown}");

    // The live view opens a machine, and leaves the terminal as it was.
    let answers = "murmur, live=<enter>\nIts agents=<esc>\nThis machine=q";
    let (shown, code) = typed(home, "status --live", answers);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.trim_end().ends_with("\x1b[?1049l"), "{shown:?}");
}
