//! Turns the records of a transcript into entries. Its format is not documented,
//! so everything unknown is counted and left out.

use murmur_proto::{Actor, WORK_ENTRIES, WorkKind};
use serde::Deserialize;
use serde_json::Value;

use super::{
    input::input,
    open::is_subagent_id,
    said::{Origin, messages, prompt},
    time::millis,
};

/// Names and IDs are short. Anything longer is not one.
const MAX_NAME: usize = 120;

/// Records that Claude Code keeps for itself. They hold nothing that happened,
/// and some hold whole requests, so they are not even mentioned.
const QUIET: [&str; 28] = [
    "agent-name",
    "agent-setting",
    "ai-title",
    "api-request",
    "api-request-blob",
    "api-request-route",
    "api-request-shape",
    "atis-latch",
    "bridge-session",
    "call-started",
    "cost-state",
    "custom-title",
    "data-flow-incomplete",
    "data-flow-records",
    "derived-from",
    "file-history-delta",
    "file-history-snapshot",
    "last-prompt",
    "mode",
    "permission-mode",
    "pr-link",
    "progress",
    "queue-operation",
    "session-owner",
    "summary",
    "tag",
    "tools-used",
    "worktree-state",
];
const QUIET_SYSTEM: [&str; 3] = ["bridge_status", "stop_hook_summary", "turn_duration"];
/// Notices whose `content` is for the Human.
const NOTICES: [&str; 5] = [
    "api_error",
    "away_summary",
    "compact_boundary",
    "informational",
    "local_command",
];

/// One entry, with its whole text.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Piece {
    pub(super) actor: Actor,
    pub(super) kind: WorkKind,
    pub(super) name: String,
    pub(super) text: String,
    /// The bytes of a picture, which stands here without its content.
    pub(super) picture: Option<u64>,
    pub(super) failed: bool,
    pub(super) call: Option<String>,
    pub(super) subagent: Option<String>,
}

impl Piece {
    pub(super) fn new(actor: Actor, kind: WorkKind, text: String) -> Self {
        Self {
            actor,
            kind,
            name: String::new(),
            text,
            picture: None,
            failed: false,
            call: None,
            subagent: None,
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Record {
    /// In Unix milliseconds.
    pub(super) at: Option<u64>,
    pub(super) pieces: Vec<Piece>,
    pub(super) skipped: u32,
}

/// Any of these can be missing or something else. What is not named here is
/// never looked at.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Raw {
    r#type: Value,
    subtype: Value,
    timestamp: Value,
    message: Value,
    attachment: Value,
    content: Value,
    origin: Value,
    is_meta: Value,
    is_compact_summary: Value,
    is_sidechain: Value,
    is_api_error_message: Value,
    tool_use_result: Value,
}

/// Reads only the kind, since the rest of most records is not needed.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Kind {
    r#type: Value,
}

/// Reads one line. `in_subagent` if it is from the transcript of one.
pub(super) fn record(line: &[u8], in_subagent: bool) -> Record {
    if line.iter().all(u8::is_ascii_whitespace) {
        return Record::default();
    }
    let unknown = || Record {
        skipped: 1,
        ..Record::default()
    };
    // Damaged characters must not hide the rest.
    let line = String::from_utf8_lossy(line);
    let Ok(Kind { r#type }) = serde_json::from_str(&line) else {
        return unknown();
    };
    let handled = match r#type.as_str() {
        Some("user" | "assistant" | "system" | "attachment") => true,
        Some(kind) if QUIET.contains(&kind) => false,
        _ => return unknown(),
    };
    if !handled {
        return Record::default();
    }
    let Ok(raw) = serde_json::from_str::<Raw>(&line) else {
        return unknown();
    };
    let mut record = Record {
        at: raw.timestamp.as_str().and_then(millis),
        ..Record::default()
    };
    // Older versions kept the work of subagents in the same file.
    let in_subagent = in_subagent || is_true(&raw.is_sidechain);
    let known = match r#type.as_str() {
        Some("user") => user(&raw, in_subagent, &mut record),
        Some("assistant") => assistant(&raw, &mut record),
        Some("system") => system(&raw, &mut record),
        _ => attachment(&raw.attachment, in_subagent, &mut record),
    };
    if !known {
        record.skipped += 1;
    }
    // Text without any content says nothing.
    record.pieces.retain(|piece| {
        piece.picture.is_some()
            || matches!(piece.kind, WorkKind::Tool | WorkKind::Result)
            || !piece.text.trim().is_empty()
    });
    let surplus = record.pieces.len().saturating_sub(WORK_ENTRIES);
    record.pieces.truncate(WORK_ENTRIES);
    record.skipped = record.skipped.saturating_add(surplus as u32);
    record
}

/// Each of these returns whether it knows this kind of record.
fn user(raw: &Raw, in_subagent: bool, record: &mut Record) -> bool {
    let from = Origin {
        origin: &raw.origin,
        is_meta: is_true(&raw.is_meta) || is_true(&raw.is_compact_summary),
        in_subagent,
    };
    let content = &raw.message["content"];
    if !said(content, from, record) {
        return false;
    }
    // It names the subagent once it has started.
    let subagent = raw.tool_use_result["agentId"].as_str();
    let subagent = subagent.filter(|id| is_subagent_id(id));
    let mut results = record
        .pieces
        .iter_mut()
        .filter(|piece| piece.kind == WorkKind::Result);
    if let (Some(result), None) = (results.next(), results.next()) {
        result.subagent = subagent.map(Into::into);
    }
    true
}

/// The content of a prompt: a text, or blocks of several kinds.
fn said(content: &Value, from: Origin, record: &mut Record) -> bool {
    let blocks = match content {
        Value::String(text) => {
            record.pieces.extend(prompt(text, from));
            return true;
        }
        Value::Array(blocks) => blocks,
        _ => return false,
    };
    for block in blocks {
        match block["type"].as_str() {
            Some("text") => {
                let text = block["text"].as_str().unwrap_or_default();
                record.pieces.extend(prompt(text, from));
            }
            Some("image" | "document") => {
                // Whose it is follows from who would have written a text.
                let mut speaker = prompt("", from);
                let speaker = speaker.pop().map_or(Actor::System, |piece| piece.actor);
                record.pieces.push(picture(block, speaker, WorkKind::Text));
            }
            Some(kind) if is_result(kind) => result(block, record),
            _ => record.skipped += 1,
        }
    }
    true
}

fn assistant(raw: &Raw, record: &mut Record) -> bool {
    let piece = |kind, text: &str| Piece::new(Actor::Agent, kind, text.to_owned());
    if is_true(&raw.is_api_error_message) {
        let text = joined(&raw.message["content"]);
        record.pieces.push(Piece {
            failed: true,
            ..Piece::new(Actor::System, WorkKind::Notice, text)
        });
        return true;
    }
    let blocks = match &raw.message["content"] {
        Value::String(text) => {
            record.pieces.push(piece(WorkKind::Text, text));
            return true;
        }
        Value::Array(blocks) => blocks,
        _ => return false,
    };
    for block in blocks {
        let text = |field: &str| block[field].as_str().unwrap_or_default();
        match block["type"].as_str() {
            Some("text") => record.pieces.push(piece(WorkKind::Text, text("text"))),
            Some("thinking") => record
                .pieces
                .push(piece(WorkKind::Thinking, text("thinking"))),
            // Encrypted, so there is nothing to show.
            Some("redacted_thinking") => {}
            Some("tool_use" | "server_tool_use" | "mcp_tool_use") => record.pieces.push(Piece {
                name: label(text("name")),
                call: id(&block["id"]),
                ..piece(WorkKind::Tool, &input(&block["input"]))
            }),
            Some(kind) if is_result(kind) => result(block, record),
            _ => record.skipped += 1,
        }
    }
    true
}

fn system(raw: &Raw, record: &mut Record) -> bool {
    let Some(kind) = raw.subtype.as_str() else {
        return false;
    };
    if QUIET_SYSTEM.contains(&kind) {
        return true;
    }
    let content = raw.content.as_str();
    if !NOTICES.contains(&kind) {
        return false;
    }
    let text = match kind {
        "api_error" => content.unwrap_or("Claude could not be reached"),
        _ => content.unwrap_or_default(),
    };
    record.pieces.push(Piece {
        failed: kind == "api_error",
        ..Piece::new(Actor::System, WorkKind::Notice, text.to_owned())
    });
    true
}

/// Mostly what Claude Code tells the model by itself, which nobody said and which
/// is not mentioned either.
fn attachment(attachment: &Value, in_subagent: bool, record: &mut Record) -> bool {
    match attachment["type"].as_str() {
        // Written while Claude was working.
        Some("queued_command") => {
            let from = Origin {
                origin: &attachment["origin"],
                is_meta: is_true(&attachment["isMeta"]),
                in_subagent,
            };
            said(&attachment["prompt"], from, record)
        }
        // Of what hooks add, only the messages that came through murmur.
        Some("hook_additional_context") => {
            let text = match &attachment["content"] {
                Value::Array(parts) => {
                    let parts: Vec<_> = parts.iter().filter_map(Value::as_str).collect();
                    parts.join("\n")
                }
                other => other.as_str().unwrap_or_default().to_owned(),
            };
            record.pieces.extend(messages(&text).unwrap_or_default());
            true
        }
        kind => kind.is_some(),
    }
}

fn is_result(kind: &str) -> bool {
    kind == "tool_result" || kind.ends_with("_tool_result")
}

fn result(block: &Value, record: &mut Record) {
    let call = id(&block["tool_use_id"]);
    let failed = is_true(&block["is_error"]);
    record.pieces.push(Piece {
        call: call.clone(),
        failed,
        ..Piece::new(Actor::Agent, WorkKind::Result, joined(&block["content"]))
    });
    for part in block["content"].as_array().into_iter().flatten() {
        if let Some("image" | "document") = part["type"].as_str() {
            record.pieces.push(Piece {
                call: call.clone(),
                ..picture(part, Actor::Agent, WorkKind::Result)
            });
        }
    }
}

/// The text in a content that is one, or that has blocks of it.
fn joined(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => {
            let texts = blocks.iter().filter(|block| block["type"] == "text");
            let texts: Vec<_> = texts.filter_map(|block| block["text"].as_str()).collect();
            texts.join("\n")
        }
        _ => String::new(),
    }
}

fn picture(block: &Value, actor: Actor, kind: WorkKind) -> Piece {
    let source = &block["source"];
    let data = source["data"].as_str().unwrap_or_default();
    let encoded = data.trim_end_matches('=').len() as u64;
    let media_type = source["media_type"].as_str();
    Piece {
        name: label(media_type.or(block["type"].as_str()).unwrap_or_default()),
        picture: Some(encoded * 3 / 4),
        ..Piece::new(actor, kind, String::new())
    }
}

/// A name in one short line.
pub(super) fn label(text: &str) -> String {
    let mut label: String = text.chars().filter(|c| !c.is_control()).collect();
    label.truncate(label.floor_char_boundary(MAX_NAME));
    label
}

fn id(value: &Value) -> Option<String> {
    let id = value.as_str()?;
    let is_plain = |byte: u8| byte.is_ascii_graphic() && !matches!(byte, b'"' | b'\\');
    ((1..=MAX_NAME).contains(&id.len()) && id.bytes().all(is_plain)).then(|| id.to_owned())
}

fn is_true(value: &Value) -> bool {
    *value == Value::Bool(true)
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
