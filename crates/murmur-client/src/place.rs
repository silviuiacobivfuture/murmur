//! Where a client of the daemon sits: in a terminal of the Human, below a Claude, or
//! nowhere that can be told. The daemon asks the system, never the client.
//!
//! A terminal counts only if its first process, the leader of its session, is among the
//! parents of the client without a gap. So a program that a Claude left behind is in no
//! terminal, even if it was started in one. What this cannot tell from the Human is a
//! program of the same user that types into another terminal, or that debugs it.
//!
//! On Windows a program can name any other one as its parent, and there are no sessions.
//! So there no client is ever in a terminal, and each one shows a secret itself.

#[cfg(unix)]
use crate::instances;

/// More parents than any real client has.
const MAX_PARENTS: usize = 64;
/// Programs that run another one, which is then their first argument.
const RUNNERS: [&str; 9] = [
    "node", "bun", "deno", "sh", "bash", "dash", "zsh", "env", "npx",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Below a Claude, or in the environment of one.
    Agent,
    /// Names the first process of the terminal, so that no later terminal is taken for it.
    Terminal(String),
    /// It cannot be told, so nothing that was shown before counts here.
    Nowhere,
}

/// What the system says about one process.
#[derive(Debug, Clone, Default)]
struct Process {
    parent: u32,
    /// The first process of its session.
    leader: u32,
    /// Tells it from a later one with the same number.
    started: String,
    /// The path of its program, what it calls itself, and its first two arguments.
    names: Vec<String>,
    /// It has a variable that only Claude Code sets.
    has_claudes_mark: bool,
}

/// `claudes` are the processes that hooks of Claude Code have named.
pub fn of(pid: u32, claudes: &[u32]) -> Place {
    match cfg!(windows) {
        true => Place::Nowhere,
        false => judge(pid, claudes, look),
    }
}

fn judge(pid: u32, claudes: &[u32], look: impl Fn(u32) -> Option<Process>) -> Place {
    let Some(client) = look(pid) else {
        return Place::Nowhere;
    };
    let (mut at, mut one, mut terminal) = (pid, client.clone(), None);
    for _ in 0..MAX_PARENTS {
        if claudes.contains(&at) || is_claude(&one) {
            return Place::Agent;
        }
        if at == client.leader {
            terminal = Some(format!("{at} {}", one.started));
        }
        // The first process of all, or of a container.
        if one.parent <= 1 {
            return terminal.map_or(Place::Nowhere, Place::Terminal);
        }
        at = one.parent;
        match look(at) {
            Some(parent) => one = parent,
            // What is above it could be a Claude.
            None => return Place::Nowhere,
        }
    }
    Place::Nowhere
}

fn is_claude(process: &Process) -> bool {
    let base = |name: &str| {
        let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
        name.trim_start_matches('-').to_lowercase()
    };
    let is_it = |name: &String| {
        let path = name.replace('\\', "/").to_lowercase();
        matches!(base(name).as_str(), "claude" | "claude.exe" | "claude.js")
            || path.contains("/claude/versions/")
            || path.contains("/claude-code/")
    };
    let [own @ .., first] = process.names.as_slice() else {
        return process.has_claudes_mark;
    };
    let runs_another = own
        .iter()
        .any(|name| RUNNERS.contains(&base(name).as_str()));
    process.has_claudes_mark || own.iter().any(is_it) || (runs_another && is_it(first))
}

#[cfg(target_os = "linux")]
fn look(pid: u32) -> Option<Process> {
    use std::fs;

    let folder = format!("/proc/{pid}");
    let started = instances::started(pid)?;
    let stat = fs::read_to_string(format!("{folder}/stat")).ok()?;
    // The name can contain anything, also brackets and spaces.
    let (name, rest) = stat.rsplit_once(')')?;
    let (_, name) = name.split_once('(')?;
    let fields: Vec<_> = rest.split_whitespace().collect();
    let words = fs::read(format!("{folder}/cmdline")).ok()?;
    let mut words = words
        .split(|byte| *byte == 0)
        .map(|word| String::from_utf8_lossy(word).into_owned());
    let mut names = vec![name.to_owned(), words.next().unwrap_or_default()];
    // Those of other users, such as `sudo`, do not show it.
    if let Ok(program) = fs::read_link(format!("{folder}/exe")) {
        names.push(program.to_string_lossy().into_owned());
    }
    names.push(words.next().unwrap_or_default());
    // Some hide it, such as the systemd of the user. It is only one more sign: a program
    // can remove it, and then it still has no place in the terminal of the Human.
    let environment = fs::read(format!("{folder}/environ")).unwrap_or_default();
    let mut variables = environment.split(|byte| *byte == 0);
    let is_mark = |one: &[u8]| one.starts_with(b"CLAUDECODE=") || one.starts_with(b"CLAUDE_CODE_");
    let has_claudes_mark = variables.any(is_mark);
    // Still the same one, or some of this is about another.
    (instances::started(pid)? == started).then_some(Process {
        parent: fields.get(1)?.parse().ok()?,
        leader: fields.get(3)?.parse().ok()?,
        started,
        names,
        has_claudes_mark,
    })
}

/// The environment of others is not always shown there, so it is not asked for.
#[cfg(all(unix, not(target_os = "linux")))]
fn look(pid: u32) -> Option<Process> {
    let started = instances::started(pid)?;
    let number = rustix::process::Pid::from_raw(i32::try_from(pid).ok()?);
    let leader = rustix::process::getsid(number).ok()?;
    let ask = |what: &str| {
        // Not one that somebody put in the way. Without a limit, since what is cut off
        // could be the name.
        let mut ps = std::process::Command::new("/bin/ps");
        ps.env_clear().env("LC_ALL", "C");
        let output = ps
            .args(["-ww", "-o", what, "-p", &pid.to_string()])
            .output();
        let output = output.ok().filter(|output| output.status.success())?;
        Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    let (parent, program, line) = (ask("ppid=")?, ask("comm=")?, ask("args=")?);
    // It separates them with spaces, which a path can hold as well.
    let mut words = line.split_whitespace().map(str::to_owned);
    let names = vec![
        program,
        words.next().unwrap_or_default(),
        words.next().unwrap_or_default(),
    ];
    (instances::started(pid)? == started).then_some(Process {
        parent: parent.parse().ok()?,
        leader: u32::try_from(leader.as_raw_nonzero().get()).ok()?,
        started,
        names,
        has_claudes_mark: false,
    })
}

#[cfg(windows)]
fn look(_: u32) -> Option<Process> {
    None
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// Number, parent, first of the session, program and first argument.
    type Row = (u32, u32, u32, &'static str, &'static str);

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
        judge(pid, &[77], |pid| all.get(&pid).cloned())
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
}
