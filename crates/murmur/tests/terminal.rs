//! The real program on a real terminal, started as the installer does it: the
//! script comes through standard input, so setup gets `/dev/tty` instead. That
//! once failed on macOS, at the first password.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod address;

use std::{
    fs,
    net::UdpSocket,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// Runs its last arguments on a terminal of their own. The first one says what
/// to press when a question is there: `question=keys`, one per line. A question
/// is complete when the line about its keys is. Python is there on every system
/// that is tested.
const TYPIST: &str = r#"
import fcntl, os, pty, re, select, signal, struct, sys, termios, time
answers = [line.split("=", 1) for line in sys.argv[1].splitlines()]
names = {"<up>": "\x1b[A", "<down>": "\x1b[B", "<enter>": "\r", "<esc>": "\x1b", "<ctrl-c>": "\x03", "<ctrl-u>": "\x15"}
pid, terminal = pty.fork()
if pid == 0:
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 100, 0, 0))
    os.execvp(sys.argv[2], sys.argv[2:])
seen, rest, end, late = b"", b"", time.time() + 60, False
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
    question = re.escape(answers[0][0].encode()) + rb".*(Esc stops|q leaves|Esc goes back)" if answers else None
    if question and re.search(question, rest, re.S):
        rest = b""
        for key in re.findall("<.*?>|[^<]+", answers.pop(0)[1]):
            os.write(terminal, names.get(key, key).encode())
            time.sleep(0.05)
else:
    late = True
    os.kill(pid, signal.SIGKILL)
sys.stdout.write(seen.decode("utf-8", "replace"))
sys.stdout.flush()
if answers:
    sys.exit("never asked: %s" % answers)
if late:
    sys.exit("it still ran after a minute, maybe with a question that has no answer here")
sys.exit(os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))
"#;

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
        "New room password=correct horse battery<enter>\n\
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
        let answers = format!("Continue with this network?=<enter>\nWhat would you like?={stop}");
        let (shown, ended) = typed(home, setup, &answers);
        assert_eq!(ended, code, "{shown}");
        assert!(shown.contains("To go on, run"), "{shown}");
        // The cursor is back.
        assert!(
            shown.rfind("\x1b[?25h") > shown.rfind("\x1b[?25l"),
            "{shown}"
        );
    }
    // On a Mac there is always a desktop, so one more thing is offered.
    let hotkeys = match cfg!(target_os = "macos") {
        true => "\nSet up hotkeys?=n",
        false => "",
    };
    let answers = "Continue with this network?=y\n\
         What would you like?=<down><down><enter>\n\
         Name of the new room=<enter>\n\
         Machine name=<ctrl-u>tower<enter>\n\
         New room password=correct horse battery<enter>\n\
         Repeat the password=correct horse battery<enter>\n\
         Set a PIN now?=<enter>\n\
         Keep this password as the default=y\n\
         Add murmur to Claude Code?=n";
    // Then the list of what is left: skip the machines, and stop at the agents.
    let list = "\nWhat do you want to do?=<down><enter>\nWhat do you want to do?=<esc>";
    let (shown, code) = typed(home, setup, &format!("{answers}{hotkeys}{list}"));
    assert_eq!(code, 0, "{shown}");
    for part in [
        "Step 5 of 5",
        "Kept as the default",
        "murmur is ready",
        "Set up your room",
        "No agent is in the room.",
        "To go on, run",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    assert!(!shown.contains("correct horse"), "{shown}");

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
