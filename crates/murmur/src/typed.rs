//! `/murmur <command>` in Claude Code: every command, for the user only.

use std::{process::Stdio, time::Duration};

use murmur_agent::{Output, disarm, is_about_instance, run_skill, take_typed};
use murmur_proto::Failure;
use tokio::{process::Command, time::timeout};

/// An update downloads a program, and everything else is quick.
const LIMIT: Duration = Duration::from_secs(110);

/// What was typed here stays in the conversation, there is no terminal to ask
/// in, and Claude Code waits for the end.
const TERMINAL_ONLY: [&str; 15] = [
    "claude", "setup", "join", "session", "pin", "watch", "ui", "daemon", "desktop", "bar", "hold",
    "hook", "mcp", "skill", "leave",
];

/// Claude Code drops the output of a skill's command that fails, so an error is
/// printed like a result.
pub async fn run(given: &[String]) -> Output {
    let context = crate::context();
    // Plugins before 0.1.2 pass on what was typed. That is no proof of who
    // typed it, so it only reaches the instance itself.
    if !given.is_empty() {
        return run_skill(&given.join(" "), &context).await;
    }
    let words = match take_typed(&context) {
        Ok(words) => words,
        Err(error) => return shown(format!("{}\n", error.failure())),
    };
    let first = words.split_whitespace().next().unwrap_or_default();
    if is_about_instance(&words) || !is_command(first) {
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
    shown(disarm(&carry_out(&words).await))
}

fn shown(stdout: String) -> Output {
    Output {
        stdout,
        ..Output::default()
    }
}

fn is_command(word: &str) -> bool {
    let is_extra = |extra: &murmur_cli::Extra| extra.name() == word;
    word == "help"
        || word.starts_with('-')
        || murmur_cli::is_command(word)
        || crate::extras().iter().any(is_extra)
}

fn needs_terminal(name: &str) -> Failure {
    Failure {
        code: "skill.terminal".into(),
        message: format!("`murmur {name}` does not work inside Claude Code"),
        why: "it asks questions, handles a password or PIN, or keeps running".into(),
        fix: format!("run `murmur {name}` in a terminal"),
    }
}

async fn carry_out(words: &[String]) -> String {
    let run = async {
        let output = Command::new(std::env::current_exe()?)
            .args(words)
            .env("MURMUR_NO_TERMINAL", "1")
            // The user typed this, not Claude.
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
