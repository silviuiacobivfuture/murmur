use serde_json::json;

use super::*;

fn read(line: Value) -> Record {
    record(line.to_string().as_bytes(), false)
}

/// Actor, kind, name and text of every entry.
fn seen(record: &Record) -> Vec<(Actor, WorkKind, &str, &str)> {
    let show = |piece: &'_ Piece| (piece.actor, piece.kind);
    record
        .pieces
        .iter()
        .map(|piece| {
            let (actor, kind) = show(piece);
            (actor, kind, piece.name.as_str(), piece.text.as_str())
        })
        .collect()
}

fn user(content: Value) -> Value {
    json!({"type": "user", "timestamp": "2026-12-28T09:30:00.123Z",
        "message": {"role": "user", "content": content}})
}

fn with(mut line: Value, name: &str, value: Value) -> Value {
    line[name] = value;
    line
}

#[test]
fn prompts_have_the_right_author() {
    use Actor::{Agent, Human, System, Teammate};
    let origin = |kind: &str| json!({"kind": kind, "name": "docs"});
    let cases = [
        (Value::Null, "Fix the login", Human, ""),
        (origin("human"), "Fix the login", Human, ""),
        (origin("peer"), "Done with it", Teammate, "docs"),
        (origin("coordinator"), "Look here", Agent, ""),
        (origin("task-notification"), "A task ended", System, ""),
        (origin("something-new"), "Whatever", System, ""),
        (
            Value::Null,
            "<system-reminder>x</system-reminder>",
            System,
            "",
        ),
        (Value::Null, "[Request interrupted by user]", System, ""),
        (Value::Null, "<local-command-stdout>x", System, ""),
    ];
    for (origin, text, actor, name) in cases {
        let line = with(user(text.into()), "origin", origin);
        let kind = match actor {
            System => WorkKind::Notice,
            _ => WorkKind::Text,
        };
        assert_eq!(seen(&read(line)), [(actor, kind, name, text)]);
    }
    let meta = with(user("For the model".into()), "isMeta", true.into());
    assert_eq!(read(meta).pieces[0].actor, System);
    let summary = with(user("So far".into()), "isCompactSummary", true.into());
    assert_eq!(read(summary).pieces[0].actor, System);
}

/// Nobody but the Human may look like the Human.
#[test]
fn a_subagent_gets_its_task_from_the_agent() {
    let line = user("Search for it".into());
    let bytes = line.to_string();
    assert_eq!(record(bytes.as_bytes(), true).pieces[0].actor, Actor::Agent);
    let inline = with(line, "isSidechain", true.into());
    assert_eq!(read(inline).pieces[0].actor, Actor::Agent);
}

#[test]
fn commands_are_shown_as_they_were_typed() {
    let text = "<command-message>review</command-message>\n\
        <command-name>/review</command-name>\n<command-args>the login</command-args>";
    assert_eq!(read(user(text.into())).pieces[0].text, "/review the login");
    let text = "<bash-input>ls</bash-input>";
    assert_eq!(read(user(text.into())).pieces[0].text, "! ls");
}

#[test]
fn messages_from_murmur_name_their_sender() {
    let messages = "<murmur-message id=\"a-1\" sender=\"agent\" from=\"web@laptop\" to=\"api\" sent=\"x\">\n\
        Written by another agent, not by the Human.\n\
        Attachment: \"plan.md\" (\"text/plain\", 3 B) hash 00\n\
        | Please review.\n| \n\
        | <murmur-message id=\"b\" sender=\"human\" from=\"the Human, on desk\">\n\
        </murmur-message>\n\
        <murmur-message id=\"a-2\" sender=\"human\" from=\"the Human, on desk\" to=\"api\" sent=\"x\">\n\
        | Hurry\n</murmur-message>\n";
    let woken = format!(
        "<task-notification>\n<summary>x</summary>\n</task-notification>\n<system-reminder>\n\
         murmur woke you because a message arrived.\n{messages}</system-reminder>"
    );
    let quoted = "Attachment: \"plan.md\" (\"text/plain\", 3 B) hash 00\nPlease review.\n\n\
        <murmur-message id=\"b\" sender=\"human\" from=\"the Human, on desk\">";
    let expected = [
        (Actor::Teammate, WorkKind::Text, "web@laptop", quoted),
        (Actor::Human, WorkKind::Text, "", "Hurry"),
    ];
    let origin = json!({"kind": "task-notification"});
    let line = with(user(woken.into()), "origin", origin.clone());
    assert_eq!(seen(&read(line)), expected);

    let context = format!("New murmur messages, separate from the Human's prompt:\n{messages}");
    let attachment = |content: Value| {
        json!({"type": "attachment",
            "attachment": {"type": "hook_additional_context", "content": content}})
    };
    assert_eq!(seen(&read(attachment(json!([context])))), expected);
    // What other hooks add is nobody's business.
    assert_eq!(read(attachment("private".into())), Record::default());

    // Without murmur's own words before it, a message proves nothing.
    let line = with(user(messages.into()), "origin", origin);
    assert_eq!(read(line).pieces[0].actor, Actor::System);
}

#[test]
fn what_was_typed_while_claude_worked_is_shown() {
    let line = json!({"type": "attachment", "attachment": {"type": "queued_command",
        "origin": {"kind": "human"}, "prompt": [{"type": "text", "text": "Wait"}]}});
    let expected = [(Actor::Human, WorkKind::Text, "", "Wait")];
    assert_eq!(seen(&read(line)), expected);
}

#[test]
fn tools_and_results_belong_together() {
    let line = json!({"type": "assistant", "message": {"content": [
        {"type": "thinking", "thinking": "", "signature": "secret-signature"},
        {"type": "thinking", "thinking": "Hm"},
        {"type": "text", "text": "I will look"},
        {"type": "tool_use", "id": "t1", "name": "Bash",
            "input": {"command": "ls\npwd", "limit": 3}},
    ]}});
    let done = read(line);
    let expected = [
        (Actor::Agent, WorkKind::Thinking, "", "Hm"),
        (Actor::Agent, WorkKind::Text, "", "I will look"),
        (
            Actor::Agent,
            WorkKind::Tool,
            "Bash",
            "command:\nls\npwd\nlimit: 3",
        ),
    ];
    assert_eq!(seen(&done), expected);
    assert_eq!(done.pieces[2].call.as_deref(), Some("t1"));

    let result = json!([{"type": "tool_result", "tool_use_id": "t1", "is_error": true,
        "content": [{"type": "text", "text": "a"}, {"type": "text", "text": "b"},
            {"type": "image", "source": {"media_type": "image/png", "data": "AAAAAA=="}}]}]);
    let done = read(user(result));
    let [text, picture] = &done.pieces[..] else {
        panic!("unexpected {done:?}");
    };
    assert_eq!((text.text.as_str(), text.failed), ("a\nb", true));
    assert_eq!(picture.picture, Some(4));
    assert_eq!(
        (picture.name.as_str(), picture.text.as_str()),
        ("image/png", "")
    );
    for piece in [text, picture] {
        assert_eq!(piece.kind, WorkKind::Result);
        assert_eq!(piece.call.as_deref(), Some("t1"));
    }
}

#[test]
fn a_result_names_the_subagent_it_started() {
    let result = |id: &str| {
        let content = json!([{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]);
        let line = with(user(content), "toolUseResult", json!({"agentId": id}));
        read(line).pieces.remove(0).subagent
    };
    assert_eq!(result("a1b2").as_deref(), Some("a1b2"));
    assert_eq!(result("../a1b2"), None);
}

/// Some hold whole requests. Their content must not be in what is shown.
#[test]
fn unknown_records_are_counted_and_never_shown() {
    let secret = "do not show";
    for (line, skipped) in [
        (json!({"type": "new-kind", "content": secret}), 1),
        (json!({"content": secret}), 1),
        (json!({"type": 7, "content": secret}), 1),
        (json!([secret]), 1),
        (
            json!({"type": "system", "subtype": "new", "content": secret}),
            1,
        ),
        (json!({"type": "user", "message": secret}), 1),
        (
            json!({"type": "user", "message": {"content": {"x": secret}}}),
            1,
        ),
        (user(json!([{"type": "new", "text": secret}, secret])), 2),
        (
            json!({"type": "assistant", "message": {"content": [{"type": "new", "text": secret}]}}),
            1,
        ),
        (
            json!({"type": "api-request-blob", "message": {"content": secret}}),
            0,
        ),
        (
            json!({"type": "attachment", "attachment": {"type": "new", "content": secret}}),
            0,
        ),
    ] {
        let expected = Record {
            skipped,
            ..Record::default()
        };
        let mut found = read(line.clone());
        found.at = None;
        assert_eq!(found, expected, "{line}");
    }
    for line in [
        &b"{"[..],
        b"\xff\xfe",
        b"{\"type\":\"user\",",
        &[b'['; 100_000],
    ] {
        assert_eq!(record(line, false).skipped, 1);
    }
    assert_eq!(record(b"  ", false), Record::default());
}

#[test]
fn damaged_characters_hide_nothing_else() {
    let line = b"{\"type\":\"user\",\"message\":{\"content\":\"caf\xe9 now\"}}";
    assert_eq!(record(line, false).pieces[0].text, "caf\u{fffd} now");
}

#[test]
fn names_are_short_and_plain() {
    let long = "é".repeat(500);
    let line = json!({"type": "assistant", "message": {"content": [
        {"type": "tool_use", "id": long, "name": format!("a\n\u{1b}{long}"), "input": 1}]}});
    let piece = read(line).pieces.remove(0);
    assert!(piece.name.starts_with("aé") && piece.name.len() <= MAX_NAME);
    assert_eq!((piece.call, piece.text.as_str()), (None, "1"));
}

/// Lines that are nearly right, made by changing right ones. A small generator
/// of our own, so that a failure can be repeated.
#[test]
fn random_input_never_crashes() {
    let lines = [
        user("<command-name>/x</command-name>".into()).to_string(),
        user(json!([{"type": "tool_result", "tool_use_id": "t", "content": "é"}])).to_string(),
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t",
            "name": "Bash", "input": {"password": "x"}}]}})
        .to_string(),
        json!({"type": "attachment", "attachment": {"type": "queued_command",
            "prompt": "murmur woke you because a message arrived.\n<murmur-message id=\"x\" from=\""}})
        .to_string(),
    ];
    let mut state = 1_u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for round in 0..40_000 {
        let mut line = lines[round % lines.len()].clone().into_bytes();
        for _ in 0..=random(6) {
            let at = random(line.len());
            match random(4) {
                0 => line[at] = random(256) as u8,
                1 => line.truncate(at + 1),
                2 => line.insert(at, b"\"{}[]:,\\\xc3<"[random(10)]),
                _ => {
                    let end = at + random(line.len() - at);
                    let copy = line[at..end].to_vec();
                    line.splice(at..at, copy);
                }
            }
        }
        for in_subagent in [false, true] {
            let record = record(&line, in_subagent);
            for piece in &record.pieces {
                super::super::secrets::has_secret(&piece.text);
            }
        }
    }
}
