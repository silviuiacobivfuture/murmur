//! How the turn of an agent ended, as its hooks saw it.

use serde::{Deserialize, Serialize};

/// Why a turn ended other than by being finished. Only the hook can see this, and
/// the marks of the agent's open task follow from it. `None` in `Request::Turn`
/// says nothing about the task, so marks that it has stay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnEnd {
    /// Something runs in the background or is scheduled, and wakes it by itself.
    Later,
    /// A hook had held it back before. It has a task open, and still did not say
    /// how that stands.
    Silent,
    /// By an error of this kind, as Claude Code names it, such as `rate_limit`.
    /// `until` is what Claude Code itself says about the end of a limit, in its words.
    Error {
        kind: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<String>,
    },
    /// Somebody pressed Esc.
    Interrupted,
    /// Its Claude said that it ends. Only in `LastTurn`, like the next one.
    Closed,
    /// Its Claude is gone without a word.
    Gone,
}
