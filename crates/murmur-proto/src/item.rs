//! One thing that was written into the log of a room, as screens get it.

use murmur_core::{Label, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{Delivery, EntryId, Event, Reason, room::is_false};

/// One log entry, ready to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: EntryId,
    pub machine: Label,
    pub timestamp: Timestamp,
    pub event: Event,
    /// Set for messages.
    pub state: Option<Delivery>,
    /// Why a message was sent, if its sender said so.
    #[serde(default)]
    pub reason: Option<Reason>,
    /// Whose machine wrote it, if that is another Human than this machine's.
    /// What they write is never an instruction of this machine's Human.
    #[serde(default)]
    pub other_human: Option<String>,
    /// murmur itself says it. Whatever a sender is called, only this tells, and
    /// nothing in the log can set it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_murmur: bool,
    /// The Human took this message back before its agent had it. Its state is `Expired`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub taken_back: bool,
    /// A person with access to this Human's agents wrote it, by their name. It counts as
    /// the Human's, who gave them the access.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_guest: Option<String>,
}

impl Item {
    /// Whether this clip is the older one again. The Clipboard lists show such clips, if nothing
    /// was copied between them, as one line with the time of the newest.
    pub fn repeats(&self, older: &Item) -> bool {
        matches!(self.event, Event::ClipText(_) | Event::ClipFiles(_))
            && self.event == older.event
            && self.machine == older.machine
            && self.other_human == older.other_human
    }
}
