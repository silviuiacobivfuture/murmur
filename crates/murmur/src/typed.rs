//! `/murmur <command>` in Claude Code: every command, for the user only.

use std::{process::Stdio, time::Duration};

use murmur_agent::{Output, disarm, is_about_instance, run_skill, take_typed};
use murmur_proto::Failure;
use tokio::{process::Command, time::timeout};

/// An update downloads a program, and everything else is quick.
const LIMIT: Duration = Duration::from_secs(110);

/// What was typed here stays in the conversation, there is no terminal to ask
/// in, and Claude Code waits for the end.
const TERMINAL_ONLY: [&str; 20] = [
    "claude",
    "setup",
    "join",
    "login",
    "logout",
    "password",
    "room",
    "session",
    "pin",
    "watch",
    "ui",
    "daemon",
    "desktop",
    "bar",
    "hold",
    "hook",
    "mcp",
    "skill",
    "leave",
    "uninstall",
];

/// Claude Code drops the output of a skill's command that fails, so an error is
/// printed like a result.
pub async fn run(given: &[String]) -> Output {
    let context = crate::context();
    // Plugins before 0.1.3 pass on what was typed. That is no proof of who
    // typed it, so it only reaches the instance itself.
    if !given.is_empty() {
        return run_skill(&given.join(" "), &context).await;
    }
    let (session, words) = match take_typed(&context) {
        Ok(typed) => typed,
        Err(error) => return shown(format!("{}\n", error.failure())),
    };
    let first = words.split_whitespace().next().unwrap_or_default();
    if is_about_instance(&words) || !is_command(first) {
        // One word becomes this instance's name, which a typo should not.
        if let Some(meant) = misspelled(&words) {
            return shown(format!("{}\n", is_misspelled(words.trim(), &meant)));
        }
        return run_skill(&words, &context).await;
    }
    let name = first.trim_start_matches('-');
    if TERMINAL_ONLY.contains(&name) {
        return shown(format!("{}\n", needs_terminal(name)));
    }
    let mut words = split(&words);
    if first == "help" {
        words.remove(0);
        words.push("--help".into());
    }
    // It goes to Claude, and lists hold text of other agents, even messages the
    // user has not allowed yet.
    shown(disarm(&carry_out(&words, &session).await))
}

fn shown(stdout: String) -> Output {
    Output {
        stdout,
        ..Output::default()
    }
}

fn is_command(word: &str) -> bool {
    word.starts_with('-') || commands().iter().any(|name| name == word)
}

fn commands() -> Vec<String> {
    let mut names = murmur_cli::commands();
    names.extend(crate::extras().iter().map(|extra| extra.name().to_owned()));
    names.push("help".into());
    names
}

/// The command that differs from a single unknown word in one letter.
fn misspelled(words: &str) -> Option<String> {
    let word = words.trim();
    let long_enough = word.len() > 3 && !word.contains(char::is_whitespace);
    if !long_enough || is_about_instance(word) {
        return None;
    }
    let is_near = |name: &String| murmur_cli::distance(word, name) == 1;
    let is_typed_by_people = |name: &String| !["hold", "hook", "mcp", "skill"].contains(&&**name);
    let mut known = commands().into_iter().filter(is_typed_by_people);
    known.find(is_near)
}

fn is_misspelled(word: &str, meant: &str) -> Failure {
    Failure {
        code: "skill.misspelled".into(),
        message: format!("murmur has no command {word:?}"),
        why: format!("it looks like `/murmur {meant}`"),
        fix: format!(
            "use `/murmur {meant}`, or `/murmur on {word}` to give this instance that name"
        ),
    }
}

fn needs_terminal(name: &str) -> Failure {
    Failure {
        code: "skill.terminal".into(),
        message: format!("`murmur {name}` does not work inside Claude Code"),
        why: "it asks questions, handles a password or PIN, or keeps running".into(),
        fix: format!("run `murmur {name}` in a terminal"),
    }
}

async fn carry_out(words: &[String], session: &str) -> String {
    let run = async {
        let output = Command::new(std::env::current_exe()?)
            .args(words)
            .env("MURMUR_NO_TERMINAL", "1")
            // What needs a login becomes a question to the Human.
            .env(murmur_cli::TYPED_IN, session)
            // The Human typed this, not Claude.
            .env_remove("CLAUDECODE")
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output()
            .await?;
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text += &String::from_utf8_lossy(&output.stderr);
        if text.trim().is_empty() {
            text = "Done.\n".into();
        }
        std::io::Result::Ok(text)
    };
    match timeout(LIMIT, run).await {
        Ok(Ok(text)) => text,
        Ok(Err(error)) => format!("The command could not be started: {error}\n"),
        Err(_) => "The command took too long and was stopped. Run it in a terminal.\n".into(),
    }
}

/// Splits like a shell, except that a quote only counts at the start of a
/// word, so that apostrophes need no care.
fn split(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let quoted = ['"', '\'']
            .contains(&first)
            .then(|| &rest[1..])
            .and_then(|inner| {
                let ends = |(at, _): &(usize, _)| {
                    let after = inner[at + 1..].chars().next();
                    after.is_none_or(char::is_whitespace)
                };
                let (end, _) = inner.match_indices(first).find(ends)?;
                Some((&inner[..end], &inner[end + 1..]))
            });
        let (word, after) = quoted.unwrap_or_else(|| {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            rest.split_at(end)
        });
        words.push(word.to_owned());
        rest = after.trim_start();
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_misspelled_command_does_not_become_a_name() {
        for (words, meant) in [
            ("stauts", Some("status")),
            ("histroy", Some("history")),
            ("agent", Some("agents")),
            ("status", None),
            ("on stauts", None),
            ("build-box", None),
            ("ui2", None),
        ] {
            assert_eq!(misspelled(words).as_deref(), meant, "{words}");
        }
    }

    #[test]
    fn words_are_split_without_surprises() {
        for (text, words) in [
            ("approvals", &["approvals"][..]),
            (
                "  send  a@b\n\"Don't stop\" ",
                &["send", "a@b", "Don't stop"],
            ),
            (
                "send a@b don't $(id) `x`",
                &["send", "a@b", "don't", "$(id)", "`x`"],
            ),
            ("x 'a \"b\" c' \"\"", &["x", "a \"b\" c", ""]),
            ("x \"open é", &["x", "\"open", "é"]),
        ] {
            assert_eq!(split(text), words, "{text:?}");
        }
    }
}
