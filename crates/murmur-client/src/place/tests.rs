//! Made lists of processes, and the real one of the system that this runs on.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use super::*;

/// Number, parent, first of the session, program and first argument.
type Row = (u32, u32, u32, &'static str, &'static str);

/// The process of the daemon.
const MURMUR: u32 = 90;

/// A terminal, its shell, and murmur in it.
const PLAIN: [Row; 4] = [
    (10, 1, 10, "systemd", "--user"),
    (20, 10, 20, "/usr/bin/kitty", ""),
    (30, 20, 30, "-zsh", ""),
    (40, 30, 30, "murmur", "status"),
];

fn place(rows: &[Row], pid: u32) -> Place {
    let all: HashMap<_, _> = rows
        .iter()
        .map(|&(pid, parent, leader, program, first)| {
            let process = Process {
                parent,
                leader,
                started: format!("at {pid}"),
                names: vec![program.into(), first.into()],
                has_claudes_mark: false,
            };
            (pid, process)
        })
        .collect();
    let started = Some(format!("at {pid}"));
    judge((pid, started), &[77], MURMUR, |pid| all.get(&pid).cloned())
}

fn with(more: &[Row]) -> Vec<Row> {
    [&PLAIN[..], more].concat()
}

#[test]
fn a_command_is_in_the_terminal_of_its_shell() {
    let shell = Place::Terminal("30 at 30".into());
    assert_eq!(place(&PLAIN, 40), shell);
    // Also through a script, and with a name that only looks like it.
    let script = with(&[
        (50, 30, 30, "sh", "deploy.sh"),
        (51, 50, 30, "murmur", "claude"),
    ]);
    assert_eq!(place(&script, 51), shell);
    let editor = with(&[(50, 30, 30, "vim", "claude"), (51, 50, 30, "murmur", "")]);
    assert_eq!(place(&editor, 51), shell);
}

#[test]
fn whatever_is_below_a_claude_is_an_agent() {
    for claude in [
        (60, 30, 30, "claude", ""),
        (60, 30, 30, "/home/ann/.local/bin/claude", ""),
        (
            60,
            30,
            30,
            "/home/ann/.local/share/claude/versions/2.1.0",
            "",
        ),
        (60, 30, 30, "node", "/usr/bin/claude"),
        (60, 30, 30, "node", "/lib/@anthropic-ai/claude-code/cli.js"),
        (60, 30, 30, r"C:\Tools\claude.exe", ""),
    ] {
        let below = with(&[claude, (61, 60, 30, "bash", ""), (62, 61, 30, "murmur", "")]);
        assert_eq!(place(&below, 62), Place::Agent, "{claude:?}");
    }
    // One that calls itself something else, but whose hook told its number.
    let named = with(&[(77, 30, 30, "helper", ""), (78, 77, 30, "murmur", "")]);
    assert_eq!(place(&named, 78), Place::Agent);
    // In a session or a terminal of its own.
    let own = with(&[
        (60, 30, 30, "claude", ""),
        (61, 60, 61, "script", ""),
        (62, 61, 62, "bash", ""),
        (63, 62, 62, "murmur", ""),
    ]);
    assert_eq!(place(&own, 63), Place::Agent);
}

/// Something in a Claude started murmur, and that opened a window.
#[test]
fn a_window_that_murmur_opened_is_no_agent_whoever_started_murmur() {
    let opened = with(&[
        (60, 30, 30, "claude", ""),
        (MURMUR, 60, 30, "murmur", "daemon"),
        (91, MURMUR, 30, "murmur", "desktop"),
        (92, 91, 92, "/usr/bin/kitty", ""),
        (93, 92, 93, "murmur", "start"),
        (94, 93, 93, "claude", ""),
        (95, 94, 93, "murmur", "status"),
    ]);
    assert_eq!(place(&opened, 92), Place::Terminal("92 at 92".into()));
    assert_eq!(place(&opened, 93), Place::Terminal("93 at 93".into()));
    // The Claude in that window, and the one that started murmur.
    assert_eq!(place(&opened, 95), Place::Agent);
    let beside = [&opened[..], &[(61, 60, 30, "murmur", "")]].concat();
    assert_eq!(place(&beside, 61), Place::Agent);
    // Without a session of its own it has no terminal, also not that of murmur.
    assert_eq!(place(&opened, 91), Place::Nowhere);
}

#[test]
fn one_that_was_left_behind_is_in_no_terminal() {
    // Its parent ended, so the system gave it another one.
    let left = with(&[(62, 10, 30, "murmur", "")]);
    assert_eq!(place(&left, 62), Place::Nowhere);
    let left = with(&[(62, 1, 30, "murmur", "")]);
    assert_eq!(place(&left, 62), Place::Nowhere);
    // A parent that cannot be read, and one that ended just now.
    let unknown = with(&[(62, 61, 62, "murmur", "")]);
    assert_eq!(place(&unknown, 62), Place::Nowhere);
    assert_eq!(place(&PLAIN, 99), Place::Nowhere);
    // It has a session of its own, which is not the one of the Human.
    let detached = with(&[(61, 10, 61, "bash", ""), (62, 61, 61, "murmur", "")]);
    assert_eq!(place(&detached, 62), Place::Terminal("61 at 61".into()));
    // A circle has no end.
    let circle = [(5, 6, 5, "a", ""), (6, 5, 5, "b", "")];
    assert_eq!(place(&circle, 5), Place::Nowhere);
}

#[test]
fn a_later_process_with_the_same_number_has_not_its_place() {
    // In the terminal of the Human, and it began when the client did, or later.
    let look = |pid| {
        Some(Process {
            parent: 1,
            leader: pid,
            started: "at 8".into(),
            ..Process::default()
        })
    };
    let place = |started: Option<&str>| judge((30, started.map(str::to_owned)), &[], MURMUR, look);
    assert_eq!(place(Some("at 8")), Place::Terminal("30 at 8".into()));
    assert_eq!(place(Some("at 7")), Place::Nowhere);
    // The system did not say when the client began.
    assert_eq!(place(None), Place::Nowhere);
}

/// With the list of processes of the system that this runs on.
#[test]
fn what_a_claude_started_is_an_agent() {
    // Waits for what it is told.
    let mut child = std::process::Command::new(match cfg!(windows) {
        true => "more.com",
        false => "cat",
    });
    let pipe = std::process::Stdio::piped;
    let mut child = child.stdin(pipe()).stdout(pipe()).spawn().unwrap();
    let place = Caller::new(child.id()).place(&[std::process::id()]);
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(place, Place::Agent);
}

/// Runs in a process of its own below a Claude, which the next test starts.
#[cfg(unix)]
#[test]
#[ignore = "it is part of the next one"]
fn below_a_claude() {
    let place = |mark: Option<&str>| {
        let mut child = std::process::Command::new("cat");
        for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("CLAUDE")) {
            child.env_remove(name);
        }
        child.envs(mark.map(|mark| (mark, "1")));
        let pipe = std::process::Stdio::piped;
        let mut child = child.stdin(pipe()).stdout(pipe()).spawn().unwrap();
        let caller = Caller::new(child.id());
        // Its variables are those of this process until it became the other program.
        std::thread::sleep(std::time::Duration::from_millis(300));
        let place = caller.place(&[]);
        child.kill().unwrap();
        child.wait().unwrap();
        place
    };
    println!("started {:?}", place(None));
    println!("marked {:?}", place(Some("CLAUDECODE")));
}

#[cfg(unix)]
#[test]
fn murmur_can_be_started_in_a_claude_and_what_it_starts_is_no_agent() {
    use std::os::unix::fs::PermissionsExt;

    let folder = std::env::temp_dir().join(format!("murmur-place-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let claude = folder.join("claude");
    std::fs::write(&claude, "#!/bin/sh\n\"$@\"\nexit $?\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut below = std::process::Command::new(&claude);
    below.arg(std::env::current_exe().unwrap());
    below.args(["--ignored", "--nocapture", "below_a_claude"]);
    let output = below.env("CLAUDECODE", "1").output().unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(said.contains("started Nowhere"), "{said}");
    // Only there does the system tell the variables of others.
    if cfg!(target_os = "linux") {
        assert!(said.contains("marked Agent"), "{said}");
    }
}

#[test]
fn a_client_that_ended_has_no_place() {
    let mut child = std::process::Command::new(match cfg!(windows) {
        true => "hostname",
        false => "true",
    });
    let mut child = child.stdout(std::process::Stdio::null()).spawn().unwrap();
    let caller = Caller::new(child.id());
    child.wait().unwrap();
    assert_eq!(caller.place(&[]), Place::Nowhere);
}
