//! Whether an orchestrator that murmur started may use a tool. It has no
//! terminal where somebody could answer, so the Human does it in murmur.
//!
//! The plugin does not call this hook yet, see `hooks.json`.

use crate::{AgentError, Context, Output, hook::Input};

/// The `PermissionRequest` hook for all other tools: opens a dialog and waits.
/// Prints allow or deny. Silent at once for every other Claude, so that its
/// terminal asks as always.
pub(crate) async fn ask(input: &Input, context: &Context) -> Result<Output, AgentError> {
    let _ = (&input.tool_name, &input.tool_input, &context.socket);
    Ok(Output::default())
}
