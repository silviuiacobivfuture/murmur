//! Whether an orchestrator that murmur started may use a tool. It has no
//! terminal where somebody could answer, so the Human does it in murmur.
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
        () = sleep(LIMIT) => return Ok(decide(Some(EXPIRED))),
        // Nobody could read the answer.
        () = instances::claude_ended(context) => return Ok(Output::default()),
    };
    Ok(match reply {
        Ok(Reply::DialogAnswered { answer }) => match answer {
            Some(DialogReply::Allow(true)) => decide(None),
            Some(_) => decide(Some(DENIED)),
            None => decide(Some(EXPIRED)),
        },
        // murmur did not start this one, or it left the session.
        Err(ClientError::Refused(failure)) if failure.code == "agent.not_enabled" => {
            Output::default()
        }
        Err(ClientError::Refused(failure)) => decide(Some(&format!(
            "The Human could not be asked, so this was denied: {}.",
            failure.message
        ))),
        Ok(_) | Err(_) => decide(Some(UNREACHABLE)),
    })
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
fn describe(input: &Input) -> Permission {
    let mut detail = String::new();
    let fields = input.tool_input.as_object();
    // What Claude says about a command comes after the command itself.
    if let Some(Value::String(command)) = fields.and_then(|fields| fields.get("command")) {
        detail += &visible(command);
        detail += "\n\n";
    }
    if !input.cwd.is_empty() {
        detail += &format!("folder: {}\n", visible(&input.cwd));
    }
    match fields {
        Some(fields) => {
            for (name, value) in fields {
                let value = match value {
                    Value::String(_) if name == "command" => continue,
                    Value::String(text) if text.contains('\n') => format!("\n{text}"),
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                detail += &visible(&format!("{name}: {value}\n"));
            }
        }
        None => detail += &visible(&input.tool_input.to_string()),
    }
    let is_cut = detail.len() > MAX_DETAIL;
    detail.truncate(detail.floor_char_boundary(MAX_DETAIL));
    if !is_cut {
        detail.truncate(detail.trim_end().len());
    }
    Permission {
        tool: visible(&input.tool_name).chars().take(MAX_TOOL).collect(),
        detail,
        is_cut,
    }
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

    #[test]
    fn the_human_sees_the_whole_command_first() {
        let given = json!({
            "description": "List files\ncommand: ls",
            "command": "ls\nrm -rf \u{202e}x\u{1b}[8m",
            "run_in_background": true,
        });
        let shown = describe(&input("Bash", &given));
        assert_eq!(
            shown.detail,
            "ls\nrm -rf \\u{202e}x\\u{1b}[8m\n\nfolder: /work/app\n\
             description: \nList files\ncommand: ls\nrun_in_background: true"
        );
        assert!(!shown.is_cut);
    }

    #[test]
    fn what_is_too_long_says_so() {
        let command = "é".repeat(MAX_DETAIL);
        let shown = describe(&input("Bash", &json!({ "command": command })));
        assert!(shown.is_cut && shown.detail.len() <= MAX_DETAIL);
        let shown = describe(&input("Odd", &json!(["a", 1])));
        assert_eq!(shown.detail, "folder: /work/app\n[\"a\",1]");
    }
}
