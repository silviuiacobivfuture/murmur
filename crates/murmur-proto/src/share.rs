//! A room shared with another person: what they may do with the agents of its owner.
//!
//! Nothing that a guest writes counts as the owner's. Their machine asks one of the
//! owner's, which looks at the access each time and then does it itself. A guest can
//! ask only for what `GuestAct` has, so that all else cannot even be said.

use std::collections::BTreeSet;

use murmur_core::{Label, MachineId, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{AgentState, AgentStatus, Ask, DialogReply, EntryId, Event, Item, RunAsk, SetAsk};

/// The preset: eight hours.
pub const SHARE_MILLIS: u64 = 8 * 60 * 60 * 1000;

/// Each level includes the ones before it.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ShareLevel {
    /// Sees messages, notices and questions. The owner decides.
    #[default]
    View,
    /// Also allows, denies and answers what is asked. Writes to no agent.
    Answer,
    /// Also writes to agents, starts, stops and changes them.
    Full,
}

impl ShareLevel {
    pub const ALL: [Self; 3] = [Self::View, Self::Answer, Self::Full];

    pub fn name(self) -> &'static str {
        match self {
            Self::View => "View only",
            Self::Answer => "View and answer",
            Self::Full => "Full access",
        }
    }
}

/// What an owner gave to one person in one room. The latest one counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub level: ShareLevel,
    /// Only these. A machine that joins later is never added by itself.
    pub machines: BTreeSet<MachineId>,
    /// In Unix milliseconds, by the clock of the owner. `None` until it is ended.
    pub until: Option<u64>,
    /// What a guest does without the owner. All else of `Danger` waits for them.
    pub trusted: BTreeSet<Danger>,
}

/// What asks the owner too, even with full access, unless they said otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Danger {
    /// Starts an agent that asks nobody before it runs something.
    StartUnasked,
    /// Lets messages reach an agent with fewer questions.
    LooserPolicy,
    RemoveAgent,
}

/// All that a guest can ask an owner's machine to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuestAct {
    /// Allows or denies a message between agents that waits.
    Decide {
        message: EntryId,
        allow: bool,
    },
    /// Answers a question of an agent that is still open.
    Reply {
        question: EntryId,
        text: String,
    },
    /// Answers what Claude Code itself asks.
    Dialog {
        dialog: EntryId,
        reply: DialogReply,
    },
    Write {
        agent: Label,
        text: String,
    },
    /// Without `unasked`, it starts with its questions, whatever its own setting is.
    Start {
        agent: Label,
        unasked: bool,
    },
    Stop {
        agent: Label,
    },
    Rename {
        agent: Label,
        name: Label,
    },
    /// Whether it asks less than the present one is found by the owner's machine.
    Policy {
        agent: Label,
        policy: murmur_core::Policy,
    },
    Remove {
        agent: Label,
    },
    /// Runs a command that begins with a slash.
    Run {
        agent: Label,
        #[serde(flatten)]
        run: RunAsk,
    },
    /// Another model or effort, which never starts the agent again.
    Set {
        agent: Label,
        #[serde(flatten)]
        set: SetAsk,
    },
}

impl GuestAct {
    /// The lowest level that may do it. No wildcard: a new act has to be decided here.
    pub fn needs(&self) -> ShareLevel {
        match self {
            Self::Decide { .. } | Self::Reply { .. } | Self::Dialog { .. } => ShareLevel::Answer,
            Self::Write { .. }
            | Self::Start { .. }
            | Self::Stop { .. }
            | Self::Rename { .. }
            | Self::Policy { .. }
            | Self::Remove { .. }
            | Self::Run { .. }
            | Self::Set { .. } => ShareLevel::Full,
        }
    }
}

/// From a client, about rooms shared with another person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum ShareAsk {
    /// What this Human gave and got in the room. `ShareReply::State`.
    Show,
    /// Gives access, or changes it. Needs the password of murmur each time.
    Give {
        with: Label,
        level: ShareLevel,
        /// Only machines of this Human.
        machines: Vec<Label>,
        /// From now on. `None` until it is ended.
        millis: Option<u64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        trusted: Vec<Danger>,
    },
    /// Ends it at once. That is always possible.
    End { with: Label },
    /// What a guest had done, newest first. `ShareReply::Done`.
    Done { by: Label },
    /// As a guest, on a machine of somebody else. `ShareReply::Answer`.
    Guest { machine: Label, guest: GuestAsk },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareReply {
    State {
        given: Vec<ShareInfo>,
        got: Vec<ShareInfo>,
        /// What the machines of the others showed at the last look, a few seconds ago.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        views: Vec<SharedView>,
    },
    Answer(GuestAnswer),
    Done(Vec<GuestDone>),
}

/// Something that a machine of this Human did for a guest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestDone {
    pub at: Timestamp,
    pub machine: Label,
    /// `None` if only a later version knows it.
    pub act: Option<GuestAct>,
}

/// A machine of another person, as a guest sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedView {
    /// Whose it is.
    pub human: Option<Label>,
    pub machine: Label,
    pub state: SharedState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharedState {
    Open(Box<GuestView>),
    /// It cannot be reached, so nothing can be seen or done there.
    Away,
    Ended,
}

/// A share for display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareInfo {
    /// The other person: who got it, or who gave it.
    pub human: Option<Label>,
    pub level: ShareLevel,
    pub machines: Vec<Label>,
    pub until: Option<u64>,
    pub trusted: Vec<Danger>,
}

/// What a guest's machine asks one of the owner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuestAsk {
    Look {
        /// Only what is older, for the next page of the history.
        before: Option<Timestamp>,
    },
    Act(GuestAct),
    /// The commands, model and effort of one agent. Only for who may use them.
    Drive {
        agent: Label,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuestAnswer {
    View(Box<GuestView>),
    Done,
    /// Nothing was done. It asks the owner first.
    AsksOwner(Danger),
    Refused(ShareRefusal),
    Drive(Box<AgentState>),
}

/// All that a guest sees of a machine. It is built field by field from what they may
/// see, and never by leaving things out of a whole status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestView {
    pub machine: Label,
    pub level: ShareLevel,
    pub until: Option<u64>,
    /// The clock of the owner's machine, by which it ends.
    pub now: u64,
    pub agents: Vec<GuestAgent>,
    /// What waits for the owner: messages between agents, questions, and what Claude
    /// Code asks.
    pub approvals: Vec<Item>,
    pub questions: Vec<Item>,
    pub dialogs: Vec<Item>,
    /// Messages and answers of the agents here, newest first.
    pub history: Vec<Item>,
}

impl GuestView {
    /// Leaves who is there and what waits, without a word that somebody wrote.
    pub fn without_texts(&mut self) {
        self.history.clear();
        for agent in &mut self.agents {
            agent.title.clear();
            agent.activity.clear();
        }
        let waiting = self.approvals.iter_mut().chain(&mut self.questions);
        for item in waiting.chain(&mut self.dialogs) {
            item.reason = None;
            match &mut item.event {
                Event::Message(message) => {
                    message.text.clear();
                    message.attachments.clear();
                }
                Event::Question(question) => {
                    question.text.clear();
                    question.why.clear();
                    question.options.clear();
                }
                Event::Dialog(dialog) => match &mut dialog.ask {
                    Ask::Questions(all) => all.clear(),
                    Ask::Permission(permission) => {
                        permission.detail.clear();
                        permission.is_cut = true;
                    }
                },
                _ => {}
            }
        }
    }
}

/// An agent without its folder, which is none of a guest's business.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestAgent {
    pub name: Label,
    pub title: String,
    pub status: AgentStatus,
    pub activity: String,
    pub since: u64,
    /// It is lent to this guest with this level, which counts here and not that of the
    /// view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loan: Option<ShareLevel>,
}

/// Why a guest gets nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareRefusal {
    /// Never given, or ended. From outside these look the same.
    NoAccess,
    Expired,
    /// Given, but not for the machine that was asked.
    OtherMachine,
    /// Given, but this needs a higher level.
    Level(ShareLevel),
}

/// Whether the access of a guest covers something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareVerdict {
    Allowed,
    /// The owner is asked first.
    AsksOwner(Danger),
}

impl Share {
    /// Whether it lets its person look at `machine` at `now`.
    pub fn may_look(&self, machine: MachineId, now: u64) -> Result<(), ShareRefusal> {
        if self.until.is_some_and(|until| now >= until) {
            return Err(ShareRefusal::Expired);
        }
        if !self.machines.contains(&machine) {
            return Err(ShareRefusal::OtherMachine);
        }
        Ok(())
    }

    /// Whether it lets its person see what can be run in the agents there.
    pub fn may_drive(&self, machine: MachineId, now: u64) -> Result<(), ShareRefusal> {
        self.may_look(machine, now)?;
        match self.level {
            ShareLevel::Full => Ok(()),
            _ => Err(ShareRefusal::Level(ShareLevel::Full)),
        }
    }

    /// Whether it lets its person do `act` there. `is_looser` says whether a policy
    /// asks less than the present one.
    pub fn may_act(
        &self,
        act: &GuestAct,
        is_looser: bool,
        machine: MachineId,
        now: u64,
    ) -> Result<ShareVerdict, ShareRefusal> {
        self.may_look(machine, now)?;
        if self.level < act.needs() {
            return Err(ShareRefusal::Level(act.needs()));
        }
        let danger = match act {
            GuestAct::Start { unasked: true, .. } => Some(Danger::StartUnasked),
            GuestAct::Policy { .. } if is_looser => Some(Danger::LooserPolicy),
            GuestAct::Remove { .. } => Some(Danger::RemoveAgent),
            GuestAct::Start { .. }
            | GuestAct::Policy { .. }
            | GuestAct::Decide { .. }
            | GuestAct::Reply { .. }
            | GuestAct::Dialog { .. }
            | GuestAct::Write { .. }
            | GuestAct::Stop { .. }
            | GuestAct::Rename { .. }
            | GuestAct::Run { .. }
            | GuestAct::Set { .. } => None,
        };
        Ok(match danger {
            Some(danger) if !self.trusted.contains(&danger) => ShareVerdict::AsksOwner(danger),
            _ => ShareVerdict::Allowed,
        })
    }
}

#[cfg(test)]
mod tests;
