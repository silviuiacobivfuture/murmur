//! The texts in the system prompt of each Claude that murmur starts, to lead or not. Claude
//! Code reads them from a file, since anybody on this machine can read the arguments of a
//! program.
//!
//! A session keeps the system prompt with which it began, also when it is resumed, and then
//! takes no other one. So murmur remembers the marks of the texts that are in it. The hook
//! of the Claude gets them each time, and tells only what is different now.
//!
//! The text for one agent is not in the file: a new one has no name yet. Its hook tells it.

use std::path::PathBuf;

use murmur_proto::{CONTEXT_BUDGET, ContextPart};

use crate::{DaemonError, hub::Hub, profile::PROMPT};

#[derive(Default)]
pub(crate) struct Prompt {
    /// Only for a new session.
    pub(crate) file: Option<PathBuf>,
    /// For `CONTEXT_MARKS`. Empty if there are none.
    pub(crate) marks: String,
    /// Only for the router: the file with its tools.
    pub(crate) router: Option<PathBuf>,
}

/// For a new session.
pub(crate) fn write(hub: &Hub) -> Result<Prompt, DaemonError> {
    let read = hub.with(|active| {
        let room = active.room_name();
        Ok::<_, DaemonError>(active.engine.context_for_all(room, CONTEXT_BUDGET))
    })?;
    if read.parts.is_empty() {
        return Ok(Prompt::default());
    }
    let texts: String = read.parts.iter().map(|part| part.text.as_str()).collect();
    hub.profile
        .save_text(PROMPT, &format!("{}\n{texts}", read.intro))?;
    // One that was cut is told again by the hook, which has more room for it then.
    let whole = read.parts.iter().filter(|part| !part.cut);
    let marks: Vec<_> = whole.map(ContextPart::named_mark).collect();
    Ok(Prompt {
        file: Some(hub.profile.path(PROMPT)),
        marks: marks.join(";"),
        router: None,
    })
}
