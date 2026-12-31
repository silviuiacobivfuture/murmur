//! Where a client of the daemon sits: in a terminal of the Human, below a Claude, or
//! nowhere that can be told. The daemon asks the system, never the client.
//!
//! A terminal counts only if its first process, the leader of its session, is among the
//! parents of the client without a gap. So a program that a Claude left behind is in no
//! terminal, even if it was started in one. What this cannot tell from the Human is a
//! program of the same user that types into another terminal, or that debugs it.
//!
//! What murmur opened itself, such as the window of a new agent, is below murmur. Who
//! started murmur says nothing about that: it can have been a Claude. So the search ends
//! there. Every Claude that runs in such a window is found before.
//!
//! On Windows a program can name any other one as its parent, and there are no sessions.
//! So there no client is ever in a terminal, and each one shows a secret itself. The chain
//! only serves to refuse those below a Claude.

use std::thread::JoinHandle;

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

/// The process of a client, and when it began. The system gives its number to another one
/// after it ended, while whoever got the open connection from it goes on.
#[derive(Debug)]
pub struct Caller {
    pid: u32,
    started: Began,
}

/// To ask takes a program of its own on some systems, and most clients never need it.
#[derive(Debug)]
enum Began {
    At(Option<String>),
    Asked(JoinHandle<Option<String>>),
}

impl Caller {
    /// Right after it connected. Later, the number can be that of another one.
    pub fn new(pid: u32) -> Self {
        let started = match cfg!(any(target_os = "linux", windows)) {
            true => Began::At(instances::started(pid)),
            false => Began::Asked(std::thread::spawn(move || instances::started(pid))),
        };
        Self { pid, started }
    }

    /// Where it sits, if it still runs. `claudes` are the processes that hooks of Claude
    /// Code have named. Can take a moment.
    pub fn place(self, claudes: &[u32]) -> Place {
        let started = match self.started {
            Began::At(started) => started,
            Began::Asked(answer) => answer.join().ok().flatten(),
        };
        match judge((self.pid, started), claudes, std::process::id(), look) {
            Place::Terminal(_) if cfg!(windows) => Place::Nowhere,
            place => place,
        }
    }
}

fn judge(
    (pid, started): (u32, Option<String>),
    claudes: &[u32],
    murmur: u32,
    look: impl Fn(u32) -> Option<Process>,
) -> Place {
    // Without a time, nobody can say if it is still the same one.
    let same = |now: &Process| started.as_ref() == Some(&now.started);
    let Some(client) = look(pid).filter(same) else {
        return Place::Nowhere;
    };
    let (mut at, mut one, mut terminal) = (pid, client.clone(), None);
    for _ in 0..MAX_PARENTS {
        if claudes.contains(&at) || (at != murmur && is_claude(&one)) {
            return Place::Agent;
        }
        if at == client.leader {
            terminal = Some(format!("{at} {}", one.started));
        }
        // This one, or the first process of all or of a container.
        if at == murmur || one.parent <= 1 {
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

/// Neither the arguments nor the environment of others can be read there without unsafe
/// calls. A Claude below `node` is known by the notes of its hooks.
#[cfg(windows)]
fn look(pid: u32) -> Option<Process> {
    use winsafe::{HPROCESS, co};

    let started = instances::started(pid)?;
    let (parent, name) = instances::listed(pid)?;
    let access = co::PROCESS::QUERY_LIMITED_INFORMATION;
    let path = HPROCESS::OpenProcess(access, false, pid)
        .and_then(|process| process.QueryFullProcessImageName(co::PROCESS_NAME::WIN32))
        .unwrap_or_default();
    // The number of a parent that ended can belong to a later one.
    let is_older = instances::began(parent) <= instances::began(pid);
    (instances::started(pid)? == started).then_some(Process {
        parent: if is_older { parent } else { 0 },
        leader: 0,
        started,
        names: vec![name, path, String::new()],
        has_claudes_mark: false,
    })
}

#[cfg(test)]
mod tests {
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
        let place =
            |started: Option<&str>| judge((30, started.map(str::to_owned)), &[], MURMUR, look);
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
            true => "more",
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
}
