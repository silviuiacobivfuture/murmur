//! Search over all conversations and shared things, and what was decided in a room.

use murmur_core::{Address, Label, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{EntryId, Item, TaskInfo, room::is_false};

/// Fewer letters are in almost everything.
pub const MIN_FIND: usize = 2;
/// Of what is looked for, in characters. The rest is left out.
pub const MAX_FIND: usize = 200;
/// Of one answer.
pub const FOUND_AT_ONCE: u16 = 50;

/// `Request::Find`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum FindAsk {
    /// Messages, answers, shared texts and files that hold all of these words, and tasks.
    /// `Reply::Found`, newest first.
    Words {
        text: String,
        /// `Findings::next` of the answer before. That then has no tasks.
        #[serde(default)]
        before: Option<Timestamp>,
        limit: u16,
    },
    /// What was decided and changed. `Reply::Past`, newest first.
    Past {
        /// `None` for all.
        #[serde(default)]
        kind: Option<PastKind>,
        /// Only what this agent did. `None` for everybody.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<Address>,
        /// `Past::next` of the answer before.
        #[serde(default)]
        before: Option<Timestamp>,
        limit: u16,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Findings {
    pub items: Vec<Item>,
    /// Also those that are done.
    #[serde(default)]
    pub tasks: Vec<TaskInfo>,
    /// Where to go on. `None`: all was looked at.
    #[serde(default)]
    pub next: Option<Timestamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PastKind {
    /// A yes, a no or an answer of the Human.
    Decision,
    /// What happened to tasks besides.
    Task,
    Agent,
    /// The room itself: its machines, people and settings.
    Room,
}

impl PastKind {
    pub const ALL: [Self; 4] = [Self::Decision, Self::Task, Self::Agent, Self::Room];

    pub fn word(self) -> &'static str {
        match self {
            Self::Decision => "Decisions",
            Self::Task => "Tasks",
            Self::Agent => "Agents",
            Self::Room => "Room",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Past {
    pub lines: Vec<PastLine>,
    #[serde(default)]
    pub next: Option<Timestamp>,
}

/// One thing that somebody did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PastLine {
    pub id: EntryId,
    pub at: Timestamp,
    pub kind: PastKind,
    pub by: PastBy,
    /// Where it was done.
    pub machine: Label,
    /// What was done, after who did it: "allowed a message from api@desk".
    pub what: String,
    /// The words that belong to it, such as a reason. By whoever did it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The key of the task that it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// Nobody showed the PIN for it, so perhaps a program did it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub unproven: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum PastBy {
    You,
    Agent {
        agent: Address,
    },
    Murmur,
    /// Another Human of the room.
    Other {
        name: String,
    },
}
