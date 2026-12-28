//! Questions that Claude Code asks with choices. They show in the terminal as
//! always. Meanwhile a hook waits for an answer from murmur, and whichever comes
//! first counts.
//!
//! The plugin does not call these hooks yet, see `hooks.json`.

use crate::{AgentError, Context, Output, hook::Input};

/// The `PermissionRequest` hook for `AskUserQuestion`: opens a dialog and waits
/// until it is over. Prints the answer if it came from murmur, and nothing
/// otherwise. Silent at once if this instance is not enabled.
pub(crate) async fn ask(input: &Input, context: &Context) -> Result<Output, AgentError> {
    let _ = (&input.session_id, &input.tool_input, &context.socket);
    Ok(Output::default())
}

/// The `PostToolUse` hook for the same tool: tells the daemon that the question
/// was answered. It alone shows that the terminal was first.
pub(crate) async fn answered(input: &Input, context: &Context) -> Result<Output, AgentError> {
    let _ = (&input.session_id, &input.tool_response, &context.socket);
    Ok(Output::default())
}
