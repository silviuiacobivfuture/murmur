//! The texts in the system prompt of a lead that murmur starts. Claude Code reads them
//! from a file, since anybody on this machine can read the arguments of a program.
//!
//! It keeps the system prompt of a session for good. So the Claude also gets the marks
//! of the texts that are in it, and its hook tells only what changed since.

use std::path::PathBuf;

use murmur_proto::{CONTEXT_BUDGET, ContextPart};

use crate::{DaemonError, hub::Hub, profile::PROMPT};

pub(crate) struct Prompt {
    pub(crate) file: PathBuf,
    /// For `CONTEXT_MARKS`.
    pub(crate) marks: String,
}

/// `None` if nobody wrote a text. That for one agent is not in it, since the new one has
/// no name yet.
pub(crate) fn write(hub: &Hub) -> Result<Option<Prompt>, DaemonError> {
    let read = hub.with(|active| {
        let room = active.room_name();
        Ok::<_, DaemonError>(active.engine.context_for_all(room, CONTEXT_BUDGET))
    })?;
    if read.parts.is_empty() {
        return Ok(None);
    }
    let texts: String = read.parts.iter().map(|part| part.text.as_str()).collect();
    hub.profile
        .save_text(PROMPT, &format!("{}\n{texts}", read.intro))?;
    // One that was cut is told again by the hook, which has more room for it then.
    let whole = read.parts.iter().filter(|part| !part.cut);
    let marks: Vec<_> = whole.map(ContextPart::named_mark).collect();
    Ok(Some(Prompt {
        file: hub.profile.path(PROMPT),
        marks: marks.join(";"),
    }))
}
