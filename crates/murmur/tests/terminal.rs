//! The real program on a real terminal, started as the installer does it: the
//! script comes through standard input, so setup gets `/dev/tty` instead. That
//! once failed on macOS, at the first password.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    fs,
    net::UdpSocket,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// Runs its arguments on a terminal of their own, and types a line whenever the
/// text before it appears. Python is there on every system that is tested.
const TYPIST: &str = r#"
import os, pty, select, signal, sys, time
answers = [("New session password: ", "correct horse battery"), ("Repeat the password: ", "correct horse battery")]
pid, terminal = pty.fork()
if pid == 0:
    os.execvp(sys.argv[1], sys.argv[1:])
seen, rest, end = b"", b"", time.time() + 60
while time.time() < end:
    if not select.select([terminal], [], [], 1)[0]:
        continue
    try:
        data = os.read(terminal, 4096)
    except OSError:
        break
    if not data:
        break
    seen, rest = seen + data, rest + data
    if answers and answers[0][0].encode() in rest:
        rest = b""
        os.write(terminal, answers.pop(0)[1].encode() + b"\r")
else:
    os.kill(pid, signal.SIGKILL)
sys.stdout.write(seen.decode("utf-8", "replace"))
sys.stdout.flush()
sys.exit(os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]) != 0)
"#;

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
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", home.join("bin").display()),
        )
        .current_dir(home)
        .stdin(Stdio::null());
    command
}

#[test]
fn setup_reads_a_password_when_its_input_is_the_controlling_terminal() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path();
    fs::create_dir(home.join("bin")).unwrap();
    let status = r#"{"BackendState":"Running","Self":{"HostName":"desk","OS":"linux","UserID":1,"Online":true,"TailscaleIPs":["127.0.0.1"]}}"#;
    let tailscale = home.join("bin/tailscale");
    fs::write(&tailscale, format!("#!/bin/sh\necho '{status}'\n")).unwrap();
    fs::set_permissions(&tailscale, fs::Permissions::from_mode(0o755)).unwrap();

    let program = env!("CARGO_BIN_EXE_murmur");
    let free = UdpSocket::bind("0.0.0.0:0").unwrap();
    let port = free.local_addr().unwrap().port().to_string();
    drop(free);
    let mut daemon = prepare(home, program);
    daemon.args(["daemon", "--port", &port]);
    daemon.stdout(Stdio::null()).stderr(Stdio::null());
    let _daemon = Daemon(daemon.spawn().unwrap());
    let started = Instant::now();
    while !home.join("run/daemon.sock").exists() {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }

    let setup = "setup --create home --machine desk --no-autostart --no-pin --yes";
    let output = prepare(home, "python3")
        .args(["-c", TYPIST, "sh", "-c"])
        .arg(format!("'{program}' {setup} </dev/tty"))
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{shown}\n{errors}");
    assert!(shown.contains("Repeat the password: "), "{shown}");
    assert!(!shown.contains("correct horse"), "{shown}");
}
