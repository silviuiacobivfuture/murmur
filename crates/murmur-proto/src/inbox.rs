//! What waits for the Human in all rooms of a machine.

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::{
    ChangeInfo, ContextProposal, Item, KnockInfo, LimitNotice, NetAsked, RoleRequest, RuleNotice,
    TaskInfo, TaskWish, UpdateNotice, Versions, WishInfo,
};

pub const INBOX_ITEMS: usize = 200;
/// The answers a machine remembers as read. The newest ones stay.
pub const MAX_READ: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxItem {
    /// The ID that `Request::Select` takes. An answer goes to this room,
    /// whichever one a screen shows. Empty for the router, which is in no room.
    #[serde(rename = "session")]
    pub room: String,
    #[serde(rename = "session_name")]
    pub room_name: Label,
    pub what: Waiting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
// These are sent at once and never stored in bulk, so their size is no concern.
#[allow(clippy::large_enum_variant)]
pub enum Waiting {
    /// A message between agents that needs an answer.
    Approval {
        item: Item,
    },
    Question {
        item: Item,
    },
    Dialog {
        item: Item,
    },
    Role {
        request: RoleRequest,
    },
    /// The lead is away, or the Human removed it.
    Leaderless {
        agent: Address,
        since: u64,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        removed: bool,
    },
    /// The newest answer of an agent, if the Human has not read it yet. Reading
    /// it covers the earlier ones. Of a long text only the beginning is here,
    /// which then ends with "…".
    Answer {
        item: Item,
    },
    // Only for clients that read 2: an older one could read nothing of the whole
    // inbox.
    /// A change that needs the Human.
    Change {
        change: ChangeInfo,
    },
    Task {
        task: TaskInfo,
        wish: TaskWish,
    },
    /// Machines have different versions. One for all of them.
    Versions {
        versions: Versions,
    },
    /// A new version can be installed. Not while `Versions` waits.
    Update {
        notice: UpdateNotice,
    },
    // Only for clients that read 3.
    /// Somebody proposes another text for agents. With an answer: the Human proposed it
    /// for another one's agent, and has not read the answer yet.
    Context {
        proposal: ContextProposal,
    },
    // Only for clients that read 6.
    /// Another person asks for an agent.
    Wish {
        wish: WishInfo,
    },
    /// Somebody on the net asks to join, or for an agent.
    Knock {
        knock: KnockInfo,
    },
    /// What became of such a request of this Human.
    NetAnswer {
        asked: NetAsked,
    },
    /// An agent reached a limit of the Human.
    Limit {
        notice: LimitNotice,
    },
    /// A rule ends soon, or ended.
    Rule {
        notice: RuleNotice,
    },
}

impl InboxItem {
    /// Whether it is an answer of the router. Only for clients that read 7.
    pub fn is_of_router(&self) -> bool {
        self.room.is_empty() && matches!(self.what, Waiting::Answer { .. })
    }
}

impl Waiting {
    /// Whether a client with this `Asked::reads` knows this kind.
    pub fn is_known_to(&self, reads: u16) -> bool {
        match self {
            Self::Approval { .. }
            | Self::Question { .. }
            | Self::Dialog { .. }
            | Self::Role { .. }
            | Self::Leaderless { .. }
            | Self::Answer { .. } => true,
            Self::Change { .. }
            | Self::Task { .. }
            | Self::Versions { .. }
            | Self::Update { .. } => reads >= 2,
            Self::Context { .. } => reads >= 3,
            Self::Wish { .. }
            | Self::Knock { .. }
            | Self::NetAnswer { .. }
            | Self::Limit { .. }
            | Self::Rule { .. } => reads >= 6,
        }
    }
}
