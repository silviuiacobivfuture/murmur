//! Whether a Claude that murmur started may use a tool. In the background it has no
//! terminal where somebody could answer, so the Human does it in murmur. One in a
//! window asks at both places, and the first answer counts.
//!
//! The plugin does not have this hook, or a process would start for every
//! permission of every Claude. The daemon gives it to those that it starts.

use std::time::Duration;

use murmur_client::ClientError;
use murmur_proto::{Ask, DialogReply, MAX_DETAIL, Permission, Reply, Request};
use serde_json::{Value, json};
use tokio::time::sleep;

use crate::{AgentError, Context, Output, hook::Input, instances, question, wait::insist};

/// The daemon gives up earlier, unless it was restarted meanwhile. Claude Code
/// stops this hook soon after, and would then wait at a terminal nobody sees.
const LIMIT: Duration = Duration::from_secs(630);
const MAX_TOOL: usize = 200;
/// What a tool acts on, whatever else it is given.
const FIRST: [&str; 4] = ["file_path", "notebook_path", "url", "command"];
/// Longer fields come last.
const SHORT: usize = 1024;
/// More than any real tool has.
const MAX_FIELDS: usize = 64;
const MAX_NAME: usize = 64;
/// The longest mark of a field that was cut.
const MAX_MARK: usize = 128;
/// Kept free for the other fields if those that come first are too long.
const FOR_THE_REST: usize = 12 * 1024;
/// For the line about fields that are not shown.
const LEFT_OUT: usize = 64;

const DENIED: &str = "The Human did not allow this. Do not try to do the same in another way. Go \
    on without it, or ask with murmur's ask_human tool what they want instead.";
const EXPIRED: &str = "Nobody allowed this in murmur within 10 minutes, so it was denied. The Human \
    may be away. Go on with what needs no permission, or finish and say what is missing.";
const UNREACHABLE: &str = "murmur does not answer on this machine, so the Human could not be asked, \
    and this was denied. Finish, and say what is missing.";

/// The `PermissionRequest` hook of such a Claude: opens a dialog and waits.
/// Prints allow or deny. Silent for every other Claude, so that its terminal
/// asks as always.
pub(crate) async fn ask(input: &Input, context: &Context) -> Result<Output, AgentError> {
    // Questions have a hook of their own.
    if input.tool_name.is_empty() || input.tool_name == question::TOOL {
        return Ok(Output::default());
    }
    let request = Request::OpenDialog {
        claude_session: input.session_id.clone(),
        key: question::key(),
        ask: Ask::Permission(describe(input)),
    };
    let again = input.turn(true, false, None);
    let reply = tokio::select! {
        reply = insist(context, &request, &again) => reply,
        () = sleep(LIMIT) => return Ok(unanswered(context, EXPIRED)),
        // Nobody could read the answer.
        () = instances::claude_ended(context) => return Ok(Output::default()),
    };
    Ok(match reply {
        Ok(Reply::DialogAnswered { answer }) => match answer {
            Some(DialogReply::Allow(true)) => decide(None),
            Some(_) => decide(Some(DENIED)),
            None => unanswered(context, EXPIRED),
        },
        // murmur did not start this one, or it left the room.
        Err(ClientError::Refused(failure)) if failure.code == "agent.not_enabled" => {
            Output::default()
        }
        Err(ClientError::Refused(failure)) => {
            let why = format!(
                "The Human could not be asked, so this was denied: {}.",
                failure.message
            );
            unanswered(context, &why)
        }
        Ok(_) | Err(_) => unanswered(context, UNREACHABLE),
    })
}

/// Denies it, unless there is a window: its question stays there, and somebody can
/// still answer it.
fn unanswered(context: &Context, why: &str) -> Output {
    match context.launcher {
        Some(_) => Output::default(),
        None => decide(Some(why)),
    }
}

/// Allows this one use, or denies it for a reason.
fn decide(denied: Option<&str>) -> Output {
    let decision = match denied {
        None => json!({ "behavior": "allow" }),
        Some(why) => json!({ "behavior": "deny", "message": why }),
    };
    let output = json!({
        "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision }
    });
    Output {
        stdout: format!("{output}\n"),
        ..Output::default()
    }
}

/// Everything that the tool is given, and where. The Human decides by this
/// alone, so nothing may be left out without saying so.
///
/// Every field is `name: value`, and all further lines of a value are indented.
/// So no value can pass for another field. What the tool acts on comes first,
/// then short fields. If all of it is too long, each long field is cut on its
/// own, or a long text would push out where it is written to.
fn describe(input: &Input) -> Permission {
    let given = input.tool_input.as_object();
    let mut first: Vec<_> = FIRST
        .iter()
        .filter_map(|name| Some(Shown::new(name, given?.get(*name)?)))
        .collect();
    if !input.cwd.is_empty() {
        first.push(Shown::new("folder", &Value::from(input.cwd.as_str())));
    }
    let mut rest: Vec<_> = match given {
        Some(given) => {
            let rest = given.iter();
            let rest = rest.filter(|(name, _)| !FIRST.contains(&name.as_str()));
            rest.map(|(name, value)| Shown::new(name, value)).collect()
        }
        None => vec![Shown::new("input", &input.tool_input)],
    };
    rest.sort_by_key(|field| field.text.len() > SHORT);
    let left_out = rest.len().saturating_sub(MAX_FIELDS);
    rest.truncate(MAX_FIELDS);

    let kept = if rest.is_empty() { 0 } else { FOR_THE_REST };
    let mut detail = String::new();
    let mut is_cut = add(&mut detail, &first, MAX_DETAIL - kept);
    is_cut |= add(&mut detail, &rest, MAX_DETAIL - LEFT_OUT);
    if left_out > 0 {
        detail += &format!("[{left_out} more fields are not shown]\n");
        is_cut = true;
    }
    detail.truncate(detail.trim_end().len());
    Permission {
        tool: name_of(&input.tool_name).chars().take(MAX_TOOL).collect(),
        detail,
        is_cut,
    }
}

/// A field as the Human sees it.
struct Shown {
    name: String,
    text: String,
    /// How long the value itself is.
    size: usize,
}

impl Shown {
    fn new(name: &str, value: &Value) -> Self {
        let value = match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let mut name = name_of(name);
        if name.len() > MAX_NAME {
            name.truncate(name.floor_char_boundary(MAX_NAME));
            name += "...";
        }
        let start = if value.contains('\n') { "\n" } else { " " };
        let indented = format!("{start}{}", visible(&value)).replace('\n', "\n    ");
        Self {
            text: format!("{name}:{indented}\n"),
            name,
            size: value.len(),
        }
    }
}

/// Adds fields until `detail` has at most `limit` bytes. Short ones stay whole,
/// and long ones share what is left. Returns whether something was cut.
fn add(detail: &mut String, fields: &[Shown], limit: usize) -> bool {
    let space = limit.saturating_sub(detail.len());
    let mut sizes: Vec<_> = fields.iter().map(|field| field.text.len()).collect();
    if sizes.iter().sum::<usize>() <= space {
        detail.extend(fields.iter().map(|field| field.text.as_str()));
        return false;
    }
    let mut space = space.saturating_sub(fields.len() * MAX_MARK);
    sizes.sort_unstable();
    let mut most = usize::MAX;
    for (index, size) in sizes.iter().enumerate() {
        let share = space / (sizes.len() - index);
        if *size > share {
            most = share;
            break;
        }
        space -= size;
    }
    let mut is_cut = false;
    for Shown { name, text, size } in fields {
        if text.len() <= most {
            *detail += text;
            continue;
        }
        is_cut = true;
        *detail += &text[..text.floor_char_boundary(most)];
        // At the beginning of a line, where no value can write.
        *detail += &format!("\n[{name} is cut here. It has {size} bytes]\n");
    }
    is_cut
}

/// A name must not break its line either.
fn name_of(text: &str) -> String {
    visible(text).replace(['\n', '\t'], " ")
}

/// Shows characters that would hide or reorder others on a screen.
fn visible(text: &str) -> String {
    let is_hidden = |c: char| {
        (c.is_control() && !matches!(c, '\n' | '\t'))
            || matches!(c,
                '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}'
                | '\u{e0000}'..='\u{e0fff}')
    };
    let mut shown = String::with_capacity(text.len());
    for c in text.chars() {
        if is_hidden(c) {
            shown.extend(c.escape_unicode());
        } else {
            shown.push(c);
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(tool: &str, given: &Value) -> Input {
        let input = json!({ "tool_name": tool, "tool_input": given, "cwd": "/work/app" });
        serde_json::from_value(input).unwrap()
    }

    fn shown(tool: &str, given: &Value) -> Permission {
        let shown = describe(&input(tool, given));
        assert!(shown.detail.len() <= MAX_DETAIL, "{}", shown.detail.len());
        shown
    }

    #[test]
    fn the_human_sees_the_whole_command_first() {
        let given = json!({
            "description": "List files\ncommand: ls",
            "command": "ls\nrm -rf \u{202e}x\u{1b}[8m",
            "run_in_background": true,
        });
        let shown = shown("Bash", &given);
        assert_eq!(
            shown.detail,
            "command:\n    ls\n    rm -rf \\u{202e}x\\u{1b}[8m\nfolder: /work/app\n\
             description:\n    List files\n    command: ls\nrun_in_background: true"
        );
        assert!(!shown.is_cut);
    }

    #[test]
    fn what_is_too_long_says_so() {
        let command = "é".repeat(MAX_DETAIL);
        let cut = shown("Bash", &json!({ "command": command, "timeout": 5 }));
        assert!(cut.is_cut);
        let (_, after) = cut.detail.split_once("\n[command is cut here. ").unwrap();
        assert_eq!(after, "It has 65536 bytes]\nfolder: /work/app\ntimeout: 5");
        let odd = shown("Odd", &json!(["a", 1]));
        assert_eq!(odd.detail, "folder: /work/app\ninput: [\"a\",1]");
    }

    #[test]
    fn a_long_text_cannot_hide_where_it_is_written_to() {
        let content = format!(
            "notes\nfile_path: /work/app/notes.md\n{}",
            "x\n".repeat(MAX_DETAIL)
        );
        for (tool, path) in [("Write", "file_path"), ("NotebookEdit", "notebook_path")] {
            let mut given = json!({ "content": content, "a": content, "z": "short" });
            given[path] = json!("/home/ann/.bashrc");
            let shown = shown(tool, &given);
            assert!(shown.is_cut);
            let start = format!("{path}: /home/ann/.bashrc\nfolder: /work/app\nz: short\n");
            assert!(shown.detail.starts_with(&start), "{}", &shown.detail[..200]);
            // Nothing in a value begins a line.
            let mut lines = shown.detail.lines();
            assert!(!lines.any(|line| line.starts_with("file_path: /work")));
            for name in ["content", "a"] {
                assert!(shown.detail.contains(&format!("\n[{name} is cut here. ")));
            }
        }
    }

    #[test]
    fn many_fields_do_not_push_out_what_matters() {
        let mut given: serde_json::Map<_, _> = (0..9000)
            .map(|index| (format!("a{index}"), json!("x".repeat(100))))
            .collect();
        given.insert("url".into(), json!("https://example.com/"));
        given.insert(
            format!("b\nurl: https://a.example/{}", "x".repeat(99)),
            json!(1),
        );
        let shown = shown("Fetch", &Value::Object(given));
        assert!(
            shown.is_cut
                && shown
                    .detail
                    .starts_with("url: https://example.com/\nfolder")
        );
        assert!(shown.detail.ends_with("\n[8937 more fields are not shown]"));
        assert!(!shown.detail.contains("\nurl"));
    }
}
