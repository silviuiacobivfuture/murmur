//! Finds out who wrote a prompt. Claude Code also writes prompts of its own, and
//! messages from murmur reach Claude inside them.

use murmur_proto::{Actor, WorkKind};
use serde_json::Value;

use super::parse::{Piece, label};

/// What murmur writes before its messages, in `murmur-agent`. A message has its
/// own mark on every line, so it cannot contain this.
const MARKS: [&str; 2] = [
    "murmur woke you because a message arrived.",
    "New murmur messages, separate from the Human's prompt:",
];
const OPENING: &str = "<murmur-message id=\"";

/// Beginnings of prompts that nobody typed.
const INTERNAL: [&str; 14] = [
    "<system-reminder",
    "<system-note",
    "<task-notification",
    "<cross-session-message",
    "<agent-message",
    "<wake",
    "<relay",
    "<local-command-",
    "<bash-stdout",
    "<bash-stderr",
    "<user-prompt-submit-hook",
    "Stop hook",
    "[Request interrupted",
    "Caveat: The messages below",
];

/// What is known about a prompt besides its text.
#[derive(Clone, Copy)]
pub(super) struct Origin<'a> {
    pub(super) origin: &'a Value,
    /// Written by Claude Code for the model.
    pub(super) is_meta: bool,
    pub(super) in_subagent: bool,
}

pub(super) fn prompt(text: &str, from: Origin) -> Vec<Piece> {
    let kind = from.origin.get("kind").and_then(Value::as_str);
    if kind != Some("human")
        && let Some(messages) = messages(text)
    {
        return messages;
    }
    let internal = INTERNAL
        .iter()
        .any(|start| text.trim_start().starts_with(start));
    let (actor, name) = match kind {
        Some("peer") => {
            let name = from.origin.get("name").and_then(Value::as_str);
            (Actor::Teammate, label(name.unwrap_or_default()))
        }
        Some("coordinator") => (Actor::Agent, String::new()),
        _ if internal => (Actor::System, String::new()),
        Some("human") => (Actor::Human, String::new()),
        Some(_) => (Actor::System, String::new()),
        None if from.is_meta => (Actor::System, String::new()),
        // The agent wrote the task of its subagent.
        None if from.in_subagent => (Actor::Agent, String::new()),
        None => (Actor::Human, String::new()),
    };
    let text = match actor {
        Actor::Human => command(text).unwrap_or_else(|| text.to_owned()),
        _ => text.to_owned(),
    };
    let kind = match actor {
        Actor::System => WorkKind::Notice,
        _ => WorkKind::Text,
    };
    vec![Piece {
        name,
        ..Piece::new(actor, kind, text)
    }]
}

/// Messages that murmur handed over, or `None` if there are none.
pub(super) fn messages(text: &str) -> Option<Vec<Piece>> {
    let after = MARKS
        .iter()
        .find_map(|mark| text.split_once(mark).map(|(_, after)| after))?;
    let mut lines = after.lines();
    let mut found = Vec::new();
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix(OPENING) else {
            continue;
        };
        let sender = attribute(rest, " sender=\"");
        let from = attribute(rest, " from=\"").unwrap_or_default();
        let mut text = Vec::new();
        for line in lines.by_ref() {
            if line.starts_with("</murmur-message>") {
                break;
            }
            let quoted = line.strip_prefix("| ").or_else(|| line.strip_prefix('|'));
            text.extend(quoted.or(line.starts_with("Attachment: ").then_some(line)));
        }
        let (actor, name) = match sender {
            Some("human") => (Actor::Human, String::new()),
            _ => (Actor::Teammate, label(from)),
        };
        found.push(Piece {
            name,
            ..Piece::new(actor, WorkKind::Text, text.join("\n"))
        });
    }
    (!found.is_empty()).then_some(found)
}

fn attribute<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let (_, value) = line.split_once(name)?;
    Some(value.split_once('"')?.0)
}

/// `/name what follows`, which Claude Code stores in tags.
fn command(text: &str) -> Option<String> {
    if !text.trim_start().starts_with("<command-") {
        let typed = tag(text.trim_start(), "bash-input")?;
        return text
            .trim_start()
            .starts_with("<bash-input>")
            .then(|| format!("! {typed}"));
    }
    let name = tag(text, "command-name")?;
    let with = tag(text, "command-args").unwrap_or_default();
    Some(format!("{name} {with}").trim().to_owned())
}

fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{name}>"))?;
    let (value, _) = rest.split_once(&format!("</{name}>"))?;
    Some(value.trim())
}
