//! Texts that tell agents how to work: one for all agents of a Human, one for a room,
//! and one for a single agent. The one of a room is `RoomSettings::rules`, with its
//! purpose and "done means". So there is one place for each of them.
//!
//! Nothing in such a text ever allows an agent anything.

mod read;
mod refused;

use murmur_core::{Address, Label, MachineId};
use serde::{Deserialize, Serialize};

pub use read::{CONTEXT_BUDGET, ContextPart, ContextTexts, context_gone, room_texts};
pub use refused::ContextRefused;

use crate::{AgentRef, Author, EntryId, HelpAsk, HelpText, Packed, Sender, room::is_false};

/// Of the text for all agents, and of the one for a single agent, in characters. The
/// same as `MAX_RULES`.
pub const MAX_CONTEXT: usize = 4_000;
/// Versions of each text that can be put back, with the one of now.
pub const KEPT_CONTEXTS: usize = 20;
/// Of what goes with an answer to a proposal, and of its reason, in characters.
pub const MAX_CONTEXT_NOTE: usize = 500;
/// Proposals of one Human for the agents of others in a day. More count for nothing.
pub const CONTEXT_WISHES_PER_DAY: usize = 10;
/// How long the one who asked is told about an answer.
pub const CONTEXT_TOLD_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;

/// Which text. `A` is an [`AgentRef`] in entries and an [`Address`] in requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextOf<A = Address> {
    /// For all agents of a Human, in all of their rooms.
    Global,
    /// `RoomSettings::rules`.
    Room,
    Agent(A),
}

impl<A> ContextOf<A> {
    pub fn map<B, E>(self, agent: impl FnOnce(A) -> Result<B, E>) -> Result<ContextOf<B>, E> {
        Ok(match self {
            Self::Global => ContextOf::Global,
            Self::Room => ContextOf::Room,
            Self::Agent(one) => ContextOf::Agent(agent(one)?),
        })
    }
}

/// One version of the text for all agents or for one, as entries hold it. The text for
/// all is the same in every room, so it says itself where and when it was written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextEntry {
    /// `None` for the text for all agents.
    #[serde(default)]
    pub agent: Option<AgentRef>,
    pub text: String,
    pub by: Author,
    pub machine: Label,
    /// In Unix milliseconds.
    pub at: u64,
    /// The version that its writer saw. Empty if there was none.
    #[serde(default)]
    pub over: Option<String>,
    /// Who proposed it, if the Human accepted a proposal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Subagents get the texts too. Only in the text for all agents.
    #[serde(default, skip_serializing_if = "is_false")]
    pub subagents: bool,
}

/// How a proposal changes the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextWay {
    /// Put it below what is there. The one who asks need not know the text of now.
    Add,
    Replace,
}

/// What somebody proposes, as entries hold it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextWish {
    pub way: ContextWay,
    pub text: String,
    #[serde(default)]
    pub why: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextEnd {
    Accepted,
    /// Accepted with another text than the proposed one.
    Changed,
    Refused,
    /// By the one who asked.
    Withdrawn,
    /// The one who asked read the answer. It says nothing to anybody else.
    Seen,
}

/// What ends a proposal, as entries hold it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextAnswer {
    pub how: ContextEnd,
    #[serde(default)]
    pub note: String,
    /// In Unix milliseconds. Filled in for display.
    #[serde(default)]
    pub at: u64,
}

/// What a machine writes into the log about texts. See `Event::Context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextEvent {
    /// The text for all agents of this Human, or for one of them.
    Set(Packed<ContextEntry>),
    /// What the other Humans of the room may read of the text of an agent.
    Shown {
        agent: AgentRef,
        text: Option<String>,
    },
    /// Wants another text. It counts for nothing before the yes of who decides.
    Wished {
        of: ContextOf<AgentRef>,
        by: Author,
        wish: Packed<ContextWish>,
    },
    /// Ends a proposal. `to` is a machine of the Human that it is for.
    Answered {
        wish: EntryId,
        to: MachineId,
        answer: Packed<ContextAnswer>,
    },
}

/// A version of a text, for display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextVersion {
    pub id: String,
    pub text: String,
    pub by: Author,
    /// Where it was written. `None` if that machine is gone.
    pub machine: Option<Label>,
    /// In Unix milliseconds.
    pub at: u64,
    /// Who proposed it, if the Human accepted a proposal.
    #[serde(default)]
    pub from: Option<String>,
    /// Its writer did not see the version before it, since both were written at about
    /// the same time on two machines. That one is still in the list.
    #[serde(default)]
    pub unseen: bool,
}

/// Answers `ContextAsk::Show`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextInfo {
    pub of: ContextOf,
    /// The newest first, which counts. Empty if nobody wrote one yet. At most
    /// `KEPT_CONTEXTS`.
    pub versions: Vec<ContextVersion>,
    /// In characters.
    pub most: usize,
    /// Whether it is this Human's to write. If not, they can propose something.
    pub may_write: bool,
    /// Other Humans of the room can read the text of this agent.
    #[serde(default)]
    pub shared: bool,
    /// Subagents get the texts too.
    #[serde(default)]
    pub subagents: bool,
    /// What the Human should know, one sentence each, such as a machine that is too old.
    #[serde(default)]
    pub notes: Vec<String>,
}

impl ContextInfo {
    /// The text that counts.
    pub fn text(&self) -> &str {
        self.versions.first().map_or("", |now| now.text.as_str())
    }

    /// What a writer names as `over`.
    pub fn version(&self) -> &str {
        self.versions.first().map_or("", |now| now.id.as_str())
    }
}

/// A proposal, for display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextProposal {
    pub id: EntryId,
    pub of: ContextOf,
    pub by: Author,
    /// Where it was made.
    pub machine: Label,
    /// The other Human who asks. `None` for this one and their agents.
    #[serde(default)]
    pub human: Option<Label>,
    /// In Unix milliseconds.
    pub at: u64,
    pub way: ContextWay,
    pub text: String,
    /// By whoever asks, so perhaps not true.
    pub why: String,
    /// This Human decides. If not, it is their own proposal for another one's agent.
    pub is_yours: bool,
    /// The text of now. Only for who decides, or if it is shared.
    #[serde(default)]
    pub now: Option<String>,
    /// The whole text after a yes. Under the same condition.
    #[serde(default)]
    pub result: Option<String>,
    /// The version that `now` is. A yes names it.
    #[serde(default)]
    pub over: String,
    /// `None` while it waits.
    #[serde(default)]
    pub answer: Option<ContextAnswer>,
}

/// What an agent gets, word for word. Answers `ContextAsk::AsRead`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContextRead {
    /// How the texts go together, and what they count for. Empty if there are none.
    pub intro: String,
    /// In their order. The later one wins.
    pub parts: Vec<ContextPart>,
    /// Subagents get the texts too.
    pub subagents: bool,
    /// What the Human should know, one sentence each.
    pub notes: Vec<String>,
}

/// Answers to `ContextAsk`.
// One at a time, and never many in a list.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum ContextReply {
    Text(ContextInfo),
    Read(ContextRead),
    /// Those that wait, and the answers to those of this Human that they did not read.
    Proposals {
        proposals: Vec<ContextProposal>,
    },
    /// Nothing changed yet.
    Waits {
        proposal: ContextProposal,
    },
    Help(HelpText),
}

/// As JSON such as `{"request":"context","ask":"show","of":"global"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum ContextAsk {
    /// A text with its versions. `ContextReply::Text`.
    Show { of: ContextOf },
    /// Exactly what an agent gets. `ContextReply::Read`.
    AsRead {
        agent: Address,
        /// Not cut for a hook, for the tool of the agent.
        #[serde(default, skip_serializing_if = "is_false")]
        whole: bool,
    },
    /// Writes a text. From an agent it becomes a proposal: `ContextReply::Waits`.
    Set {
        from: Sender,
        of: ContextOf,
        text: String,
        /// `ContextInfo::version` of what the writer saw. If that is not the text any
        /// more, nothing is written. `None` writes in any case.
        #[serde(default)]
        over: Option<String>,
    },
    /// Writes an older version again. `None` takes the one before this one.
    Back {
        of: ContextOf,
        #[serde(default)]
        version: Option<String>,
    },
    /// Leaves a proposal, also for the agent of another Human. `ContextReply::Waits`.
    Propose {
        from: Sender,
        of: ContextOf,
        way: ContextWay,
        text: String,
        #[serde(default)]
        why: String,
    },
    /// Open proposals, and the answers to those of this Human. `ContextReply::Proposals`.
    Proposals,
    /// Accepts a proposal. `text` writes something else than what was proposed.
    Accept {
        id: EntryId,
        /// `ContextProposal::over`. If the text changed since, nothing happens.
        over: String,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        note: String,
    },
    Refuse {
        id: EntryId,
        #[serde(default)]
        note: String,
    },
    /// Takes back a proposal of this Human or their agents.
    Withdraw { id: EntryId },
    /// The Human read the answer to a proposal.
    Seen { id: EntryId },
    /// Whether the other Humans of the room can read the text of an agent.
    Share { agent: Address, shared: bool },
    /// Whether subagents get the texts too. Each then costs that many tokens more.
    Subagents { on: bool },
    /// Asks Claude for a text. Nothing is saved. `ContextReply::Help`.
    Help(HelpAsk),
    /// Ends a `Help` with this ID.
    StopHelp { id: String },
}

/// Whether a text fits.
pub fn check_context(text: &str) -> Result<(), ContextRefused> {
    let count = text.chars().count();
    match count > MAX_CONTEXT {
        true => Err(ContextRefused::TooLong(count)),
        false => Ok(()),
    }
}

impl ContextWish {
    pub fn check(&self) -> Result<(), ContextRefused> {
        if self.why.chars().count() > MAX_CONTEXT_NOTE {
            return Err(ContextRefused::Note);
        }
        if self.text.trim().is_empty() && self.way == ContextWay::Add {
            return Err(ContextRefused::Empty);
        }
        check_context(&self.text)
    }

    /// The whole text once it is accepted.
    pub fn over(&self, now: &str) -> String {
        match self.way {
            ContextWay::Add if !now.trim().is_empty() => {
                format!("{}\n\n{}", now.trim_end(), self.text.trim())
            }
            _ => self.text.clone(),
        }
    }
}
