//! What the daemon tells clients by itself.

use murmur_core::{Label, Sound};
use serde::{Deserialize, Serialize};

use super::Item;
use crate::{Failure, Transfer};

/// Something a screen may want to react to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "activity", rename_all = "snake_case")]
// These are sent at once and never stored in bulk, so their size is no concern.
#[allow(clippy::large_enum_variant)]
pub enum Activity {
    /// Request `Status` again.
    StatusChanged,
    /// Request `History` again.
    HistoryChanged,
    /// A message on any machine needs an answer.
    ApprovalNeeded(Item),
    Moved(Transfer),
    /// The Human wants the interrupted paste to continue.
    ContinuePaste,
    /// The Human wants a terminal here that connects to this machine.
    OpenSsh {
        machine: Label,
    },
    /// Something that nobody waited for: a fault, or a warning of a machine. See `ProblemKind`.
    Problem(Failure),
    /// The page with this name plays a sound, and says so with `SoundAsk::Played`. Only for
    /// clients that read 4.
    Sound {
        place: String,
        id: u64,
        sound: Sound,
        /// A little quieter than usual.
        quiet: bool,
    },
}
