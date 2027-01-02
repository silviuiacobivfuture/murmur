//! `murmur claude`: runs Claude Code so that it can be started again from any
//! machine. Nothing else can restart a program in someone's terminal.

use std::{
    ffi::OsString,
    process::{Command as Process, Stdio},
    time::Duration,
};

use clap::{Arg, ArgMatches, Command};
use murmur_agent::LAUNCHER;
use murmur_client::Client;
use murmur_daemon::NOT_INHERITED;
use murmur_proto::{CONTEXT_MARKS, Failure, Reply, Request, START_KEY, StartReply, Tune};
use tokio::{process::Child, time::timeout};

use crate::{Outcome, arguments};

/// Claude Code saves the conversation as it goes, and tidies up when it ends.
const END: Duration = Duration::from_secs(10);
const RECONNECT: Duration = Duration::from_secs(5);
/// Leaves the full screen, shows the cursor, and stops reporting the mouse.
const RESET: &str = "\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1006l\x1b[?2004l\x1b[?25h\x1b[0m";
/// Also makes Claude listen for messages again, which it does after a turn.
const GO_ON: &str = "murmur restarted this Claude session because the Human asked for it. Continue with \
                     what you were doing. If nothing was open, say so in one sentence.";
/// Options that need no value, before a prompt that is not repeated.
const SWITCHES: [&str; 9] = [
    "--dangerously-skip-permissions",
    "--allow-dangerously-skip-permissions",
    "--verbose",
    "--chrome",
    "--no-chrome",
    "--ide",
    "--continue",
    "-c",
    "--fork-session",
];

pub fn command() -> Command {
    Command::new("claude")
        .about("Start Claude Code so that it can be restarted from any machine")
        .disable_help_flag(true)
        .arg(
            Arg::new("arguments")
                .num_args(0..)
                .trailing_var_arg(true)
                .allow_hyphen_values(true)
                .value_name("OPTIONS")
                .help("Everything after `claude` is passed on"),
        )
}

/// How the Claude is started.
pub struct Begin {
    pub program: OsString,
    pub path: Option<OsString>,
    /// Shows the daemon that it is the one that it started. For the first run only.
    pub key: Option<String>,
    /// See `CONTEXT_MARKS`. For every run, since each reads the same file.
    pub marks: Option<String>,
    /// Whether it can be restarted, and is an agent of its own.
    pub restarts: bool,
    /// The window was opened by another program, maybe one that Claude Code runs.
    pub is_new: bool,
}

pub enum Ended {
    Itself(u8),
    /// The Human ended it from elsewhere, or closed the window.
    Wanted,
}

pub async fn run(matches: ArgMatches) -> Outcome {
    let begin = Begin {
        program: "claude".into(),
        path: None,
        key: None,
        marks: None,
        restarts: true,
        is_new: false,
    };
    Ok(match keep(arguments(&matches), begin, async || {}).await? {
        Ended::Itself(code) => code,
        Ended::Wanted => 0,
    })
}

/// Runs Claude, again and again if the Human wants that. Calls `runs` once it does.
pub async fn keep(
    given: Vec<String>,
    mut begin: Begin,
    runs: impl AsyncFnOnce(),
) -> Result<Ended, Failure> {
    let mut now = given.clone();
    let mut runs = Some(runs);
    let launcher = format!("{}-{}", std::process::id(), started());
    let terminal = terminal_state();
    // Claude decides what Ctrl+C means. It must not end this program.
    let ignoring = tokio::spawn(async { while tokio::signal::ctrl_c().await.is_ok() {} });
    let ended = loop {
        let mut claude = tokio::process::Command::new(&begin.program);
        claude.args(&now);
        if begin.is_new {
            for name in NOT_INHERITED {
                claude.env_remove(name);
            }
        }
        if let Some(path) = &begin.path {
            claude.env("PATH", path);
        }
        if let Some(key) = begin.key.take() {
            claude.env(START_KEY, key);
        }
        if let Some(marks) = &begin.marks {
            claude.env(CONTEXT_MARKS, marks);
        }
        if begin.restarts {
            claude.env(LAUNCHER, &launcher);
        }
        let mut claude = claude.spawn().map_err(|error| missing(&error))?;
        if let Some(runs) = runs.take() {
            runs().await;
        }
        let wanted = tokio::select! {
            ended = claude.wait() => {
                let code = ended.ok().and_then(|status| status.code());
                let code = code.and_then(|code| u8::try_from(code).ok());
                break Ended::Itself(code.unwrap_or(1));
            }
            wanted = asked(&launcher), if begin.restarts => wanted,
            () = closed(), if begin.is_new => Wanted::End,
        };
        end(&mut claude).await;
        restore(terminal.as_deref());
        now = match wanted {
            Wanted::Restart(session, tune) => tuned(again(&given, session.as_deref()), &tune),
            Wanted::End => break Ended::Wanted,
        };
    };
    ignoring.abort();
    Ok(ended)
}

/// Completes when somebody closes the window.
async fn closed() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut closed) = signal(SignalKind::hangup()) {
            closed.recv().await;
            return;
        }
    }
    std::future::pending().await
}

/// Tells apart two processes that had the same number one after the other.
fn started() -> u128 {
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    time.unwrap_or_default().as_millis()
}

fn missing(error: &std::io::Error) -> Failure {
    Failure {
        code: "claude.missing".into(),
        message: "the claude command could not be started".into(),
        why: error.to_string(),
        fix: "install Claude Code, or make sure `claude` is on the PATH".into(),
    }
}

enum Wanted {
    /// With the session to continue, and what the Human chose for it.
    Restart(Option<String>, Tune),
    End,
}

/// Completes when the Human wants a restart or an end. Claude works the same while
/// the daemon is away.
async fn asked(launcher: &str) -> Wanted {
    loop {
        let wait = async {
            let mut client = Client::connect(&murmur_client::default_path()).await.ok()?;
            let launcher = launcher.to_owned();
            match client.request(&Request::Launch { launcher }).await.ok()? {
                Reply::Restart {
                    claude_session,
                    tune,
                } => Some(Wanted::Restart(claude_session, tune)),
                Reply::Start(StartReply::End) => Some(Wanted::End),
                _ => None,
            }
        };
        if let Some(wanted) = wait.await {
            return wanted;
        }
        tokio::time::sleep(RECONNECT).await;
    }
}

async fn end(claude: &mut Child) {
    #[cfg(unix)]
    if let Some(pid) = claude.id() {
        let _ = quiet("kill", &["-TERM", &pid.to_string()]);
        if timeout(END, claude.wait()).await.is_ok() {
            return;
        }
    }
    let _ = timeout(END, claude.kill()).await;
}

/// The same options, but in the conversation it was in. A first prompt was
/// answered long ago.
fn again(given: &[String], session: Option<&str>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    let mut all = given.iter().peekable();
    while let Some(word) = all.next() {
        match word.as_str() {
            "-c" | "--continue" | "--fork-session" => {}
            "-r" | "--resume" | "--session-id" => {
                all.next_if(|next| !next.starts_with('-'));
            }
            one if one.starts_with("--resume=") || one.starts_with("--session-id=") => {}
            // Whatever follows is a prompt.
            "--" => break,
            _ => kept.push(word.clone()),
        }
    }
    // The word before it tells whether the last one is a value or a prompt.
    let ends_with_prompt = match kept.as_slice() {
        [.., before, last] if !last.starts_with('-') => {
            let is_value = before.starts_with('-')
                && !before.contains('=')
                && !SWITCHES.contains(&before.as_str());
            !is_value && !takes_several(&kept)
        }
        [only] => !only.starts_with('-'),
        _ => false,
    };
    if ends_with_prompt {
        kept.pop();
    }
    match session {
        Some(session) => kept.extend(["--resume".into(), session.into()]),
        None => kept.push("--continue".into()),
    }
    kept.push(GO_ON.into());
    kept
}

/// With another model or effort than it was started with. `all` ends with a prompt.
fn tuned(all: Vec<String>, tune: &Tune) -> Vec<String> {
    let effort = tune.effort.map(|effort| effort.word().to_owned());
    let chosen = [("--model", tune.model.clone()), ("--effort", effort)];
    let mut kept: Vec<String> = Vec::new();
    let mut all = all.into_iter().peekable();
    while let Some(word) = all.next() {
        let is_replaced = |(option, value): &(&str, Option<String>)| {
            let rest = word.strip_prefix(option);
            value.is_some() && rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('='))
        };
        if !chosen.iter().any(is_replaced) {
            kept.push(word);
        } else if !word.contains('=') {
            all.next();
        }
    }
    for (option, value) in chosen {
        if let Some(value) = value {
            // Before all others, since some take any number of values.
            kept.splice(0..0, [option.to_owned(), value]);
        }
    }
    kept
}

/// Whether the last words are values of an option that takes any number.
fn takes_several(words: &[String]) -> bool {
    const SEVERAL: [&str; 8] = [
        "--add-dir",
        "--allowedTools",
        "--allowed-tools",
        "--disallowedTools",
        "--disallowed-tools",
        "--mcp-config",
        "--betas",
        "--tools",
    ];
    let option = words.iter().rfind(|word| word.starts_with('-'));
    option.is_some_and(|option| SEVERAL.contains(&option.as_str()))
}

fn quiet(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Process::new(program)
        .args(arguments)
        .stdin(Stdio::inherit())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    output.status.success().then_some(text)
}

fn terminal_state() -> Option<String> {
    cfg!(unix).then(|| quiet("stty", &["-g"])).flatten()
}

/// Claude may not have put the terminal back.
fn restore(state: Option<&str>) {
    if let Some(state) = state {
        let _ = quiet("stty", &[state]);
        eprint!("{RESET}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_kept_and_the_first_prompt_is_not() {
        let words = |text: &str| text.split(' ').map(String::from).collect::<Vec<_>>();
        for (given, kept) in [
            (
                "--dangerously-skip-permissions",
                "--dangerously-skip-permissions",
            ),
            (
                "--dangerously-skip-permissions fix-it",
                "--dangerously-skip-permissions",
            ),
            ("--model opus", "--model opus"),
            ("--model opus fix-it", "--model opus"),
            ("--resume abc --model opus", "--model opus"),
            ("-c --verbose", "--verbose"),
            ("--resume --verbose", "--verbose"),
            ("--session-id=1 --add-dir a b", "--add-dir a b"),
            ("--verbose -- --odd prompt", "--verbose"),
        ] {
            let mut expected = words(kept);
            expected.extend(["--resume".into(), "s1".into(), GO_ON.into()]);
            assert_eq!(again(&words(given), Some("s1")), expected, "{given}");
        }
        assert_eq!(again(&["fix it".into()], None), ["--continue", GO_ON]);
    }

    #[test]
    fn what_the_human_chose_comes_in_place_of_the_first_options() {
        let words = |text: &str| text.split(' ').map(String::from).collect::<Vec<_>>();
        let tune = |model: Option<&str>, effort| Tune {
            model: model.map(Into::into),
            effort,
        };
        let high = Some(murmur_proto::Effort::High);
        for (given, tune, wanted) in [
            ("--verbose p", tune(None, None), "--verbose p"),
            (
                "--model opus --add-dir a b",
                tune(Some("haiku"), None),
                "--model haiku --add-dir a b",
            ),
            (
                "--model=opus --effort low p",
                tune(Some("haiku"), high),
                "--effort high --model haiku p",
            ),
            (
                "--model opus p",
                tune(None, high),
                "--effort high --model opus p",
            ),
        ] {
            assert_eq!(tuned(words(given), &tune), words(wanted), "{given}");
        }
    }
}
