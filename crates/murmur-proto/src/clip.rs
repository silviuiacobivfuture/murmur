//! Several things that were copied one after the other, and are pasted together.

use serde::{Deserialize, Serialize};

/// What was copied last is a collection, on whichever machine each part was copied. On the
/// wire it is an `Event::ClipFiles`, where a text is an attachment with `is_text`. An empty one
/// says that the clipboard was cleared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum ClipAsk {
    /// As `AddFiles`, for a text. Answered by `Reply::Added`.
    AddText { text: String },
    /// Takes one part out of it, by the hash of its contents.
    Remove { hash: [u8; 32] },
    /// Takes all out of it. The history keeps what was there.
    Clear,
}
