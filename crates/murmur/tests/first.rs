//! How long it takes from the command to the first answer of an agent, on a clean system.
//!
//! All of it runs in namespaces of its own: no other machine, no other murmur and no real
//! Claude Code can be reached. A script stands in for Claude Code and for the person who
//! types /murmur there, so this measures murmur and the questions, and not a model.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod typist;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use typist::TYPIST;

const PROGRAM: &str = env!("CARGO_BIN_EXE_murmur");
/// Set for the run inside of the namespaces.
const INSIDE: &str = "MURMUR_TEST_FIRST";
/// For murmur alone: the one who types here needs no time to read. More means that
/// something waits that did not wait before.
const BUDGET: Duration = Duration::from_secs(20);
/// How often somebody has to answer. A new question makes setup longer for everybody, so
/// it has to be added here on purpose.
const QUESTIONS: usize = 10;

const NAMESPACES: [&str; 7] = [
    "--user",
    "--map-root-user",
    "--net",
    "--pid",
    "--fork",
    "--mount-proc",
    "--kill-child",
];

const TAILSCALE: &str = r#"#!/bin/sh
case "$*" in
  "debug prefs") echo '{"ShieldsUp":false,"ControlURL":"https://head.example"}' ;;
  *) echo '{"BackendState":"Running","Self":{"HostName":"desk","OS":"linux","UserID":1,"Online":true,"TailscaleIPs":["127.0.0.1"]},"CurrentTailnet":{"Name":"ann.example"}}' ;;
esac
"#;

/// Starts the daemon as systemd would, with the same home.
const SYSTEMCTL: &str = r#"#!/bin/sh
case "$*" in
  *"enable --now"*) setsid "$MURMUR_PROGRAM" daemon >/dev/null 2>&1 </dev/null & ;;
  *show*) printf 'ActiveState=active\nSubState=running\nUnitFileState=enabled\nNRestarts=0\n' ;;
esac
"#;

/// Claude Code. Once it has the plugin, somebody types /murmur in a session of it. That
/// one ends its turn, waits for a message as the real one does, and answers it.
const CLAUDE: &str = r#"#!/bin/sh
case "$*" in
  --version) echo '2.1.357 (Claude Code)' ;;
  "plugin install "*)
    mkdir -p "$HOME/.claude/plugins"
    echo '{"plugins":{"murmur@murmur":[{}]}}' > "$HOME/.claude/plugins/installed_plugins.json"
    sleep 600 >/dev/null 2>&1 &
    export CLAUDE_PID=$!
    hook() { echo "$2" | "$MURMUR_PROGRAM" hook "$1" >>"$HOME/agent.log" 2>&1; }
    hook user-prompt-submit '{"session_id":"s1","prompt":"/murmur builder"}'
    CLAUDE_CODE_SESSION_ID=s1 "$MURMUR_PROGRAM" skill builder >>"$HOME/agent.log" 2>&1
    hook stop '{"session_id":"s1"}'
    (
      hook wait '{"session_id":"s1"}'
      hook stop '{"session_id":"s1","last_assistant_message":"My folder is empty."}'
    ) >/dev/null 2>&1 </dev/null &
    ;;
esac
"#;

/// The test itself, again, inside of the namespaces. `false` if it ran there, or if this
/// system has none.
fn is_inside() -> bool {
    if std::env::var_os(INSIDE).is_some() {
        return true;
    }
    let can = Command::new("unshare")
        .args(NAMESPACES)
        .args(["sh", "-c", "ip link set lo up && python3 -c 'import pty'"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if !can.is_ok_and(|status| status.success()) {
        eprintln!("unshare, ip or python3 does not work here, so this was not measured");
        return false;
    }
    let thread = std::thread::current();
    let test = Command::new("unshare")
        .args(NAMESPACES)
        .args(["sh", "-c", r#"ip link set lo up && exec "$@""#, "sh"])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", thread.name().unwrap(), "--nocapture"])
        .env(INSIDE, "1")
        .status();
    assert!(
        test.unwrap().success(),
        "it failed inside of the namespaces"
    );
    false
}

fn install(home: &Path, name: &str, body: &str) {
    let path = home.join("bin").join(name);
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn the_first_answer_comes_within_the_budget() {
    if !is_inside() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path();
    fs::create_dir(home.join("bin")).unwrap();
    for (name, body) in [
        ("tailscale", TAILSCALE),
        ("systemctl", SYSTEMCTL),
        ("claude", CLAUDE),
        ("sudo", "#!/bin/sh\nexit 1\n"),
    ] {
        install(home, name, body);
    }
    let answers = [
        "Start it now and at every login?=y",
        "What would you like?=<down><down><enter>",
        "Name of the new room=<enter>",
        "New murmur password=correct horse battery<enter>",
        "Repeat the password=correct horse battery<enter>",
        "Set a PIN now?=<enter>",
        "Add murmur to Claude Code?=y",
        "What do you want to do?=<enter>",
        "Your message to builder@desk=<enter>",
        "Do you want to add something?=<enter>",
    ];
    assert_eq!(answers.len(), QUESTIONS);
    let begun = Instant::now();
    let output = Command::new("python3")
        .args(["-c", TYPIST, &answers.join("\n"), PROGRAM, "setup"])
        .env_clear()
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("HOME", home)
        .env("TERM", "xterm")
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_RUNTIME_DIR", home)
        .env("MURMUR_SOCKET", home.join("run/daemon.sock"))
        .env("MURMUR_SILENT", "1")
        .env("MURMUR_PROGRAM", PROGRAM)
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", home.join("bin").display()),
        )
        .current_dir(home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let took = begun.elapsed();
    let shown = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    let agent = fs::read_to_string(home.join("agent.log")).unwrap_or_default();
    assert!(
        output.status.success() && errors.is_empty(),
        "{shown}\n{errors}\nthe agent: {agent}"
    );
    for text in [
        "Step 1 of 3",
        "Step 2 of 3",
        "Step 3 of 3",
        "The answer came.",
        "Your room works.",
    ] {
        assert!(shown.contains(text), "{text}: {shown}");
    }
    eprintln!("from the command to the first answer: {took:?}");
    assert!(took < BUDGET, "it took {took:?}: {shown}");
}
