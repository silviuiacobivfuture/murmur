//! Notes which tools this Claude uses, for the daemon: when an agent says that it tried or
//! checked something, murmur can tell whether it did anything at all.

use murmur_client::seen::{self, Tool, Used};
use serde_json::Value;

use crate::{Context, hook::Input, instances, text};

/// Those by which nothing is tried: they plan, or load other tools.
const NOTHING: [&str; 9] = [
    "ToolSearch",
    "Skill",
    "TodoWrite",
    "TaskCreate",
    "TaskUpdate",
    "TaskList",
    "TaskGet",
    "AskUserQuestion",
    "ExitPlanMode",
];
const EDITS: [&str; 3] = ["Edit", "Write", "NotebookEdit"];

/// From now on it is known that the hook for tools works.
pub(crate) fn begins(input: &Input, context: &Context) {
    if !context.texts.is_old_plugin {
        note(Tool::None, input, context);
    }
}

/// `PostToolUse`, which Claude Code runs only for a tool that did its work.
pub(crate) fn used(input: &Input, context: &Context) {
    note(tool(input), input, context);
}

/// `PostToolUseFailure`, which Claude Code runs in its place for a command that failed.
pub(crate) fn failed(input: &Input, context: &Context) {
    if let Some(command) = input.tool_input["command"].as_str() {
        note(Tool::Failed(seen::mark(command)), input, context);
    }
}

fn tool(input: &Input) -> Tool {
    let name = input.tool_name.as_str();
    let is_ours = name.starts_with("mcp__") && name.contains("murmur");
    if is_ours || NOTHING.contains(&name) {
        return Tool::None;
    }
    if EDITS.contains(&name) {
        return Tool::Edit;
    }
    let is_set = |value: &Value, field: &str| value[field].as_bool() == Some(true);
    let ended = !is_set(&input.tool_input, "run_in_background")
        && !is_set(&input.tool_response, "interrupted")
        && input.tool_response["backgroundTaskId"].is_null();
    match input.tool_input["command"].as_str() {
        Some(command) if name == "Bash" && ended => Tool::Ran(seen::mark(command)),
        _ => Tool::Other,
    }
}

fn note(what: Tool, input: &Input, context: &Context) {
    // A Claude that never used murmur leaves no trace.
    let Some(pid) = context
        .claude_pid
        .filter(|_| instances::read(context).is_some())
    else {
        return;
    };
    let used = Used {
        at: text::now(),
        claude_session: input.session_id.clone(),
        what,
    };
    seen::note(&context.socket, pid, &used);
}

pub(crate) fn forget(context: &Context) {
    if let Some(pid) = context.claude_pid {
        seen::forget(&context.socket, pid);
    }
}
