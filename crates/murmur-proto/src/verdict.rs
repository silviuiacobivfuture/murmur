//! Answers to what another entry asks, and what happens if two machines have different
//! entries under one ID.
//!
//! Each entry is signed alone. A machine that follows no rules can sign two with one
//! number, and show a harmless one where the Human sits. So an answer names the entry
//! by its whole content too, and counts only where that is the same.

use std::fmt;

use murmur_core::{Diagnostic, Label, MachineId};
use serde::{Deserialize, Serialize};

use crate::{AgentRef, ContextAnswer, ContextEvent, DialogReply, EntryId, Event, Packed};

/// An answer to one exact entry. Until 0.6 an answer had only the ID, in the events
/// that `plain` returns. Those in the log still count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settled {
    pub request: EntryId,
    /// The mark of the entry that was shown, over all that its author signed.
    pub seen: [u8; 32],
    pub verdict: Verdict,
}

/// The fields are those of the event in the comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// `Event::Decision`.
    Message { allow: bool },
    /// `Event::ChangeAnswered`.
    Change { allow: bool, members: Vec<AgentRef> },
    /// `Event::RoleAnswered`.
    Role { allow: bool, page: bool },
    /// `Event::DialogAnswer`.
    Dialog(DialogReply),
    /// `ContextEvent::Answered`.
    Context {
        to: MachineId,
        answer: Packed<ContextAnswer>,
    },
}

/// The machine that writes this has another entry than the one that was answered, so it
/// did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Altered {
    pub request: EntryId,
    pub answer: EntryId,
}

impl Settled {
    /// The answer without what it was for.
    pub fn plain(&self) -> Event {
        let request = self.request;
        match self.verdict.clone() {
            Verdict::Message { allow } => Event::Decision {
                message: request,
                allow,
            },
            Verdict::Change { allow, members } => Event::ChangeAnswered {
                request,
                allow,
                members,
            },
            Verdict::Role { allow, page } => Event::RoleAnswered {
                request,
                allow,
                page,
            },
            Verdict::Dialog(reply) => Event::DialogAnswer {
                dialog: request,
                reply,
            },
            Verdict::Context { to, answer } => Event::Context(ContextEvent::Answered {
                wish: request,
                to,
                answer,
            }),
        }
    }
}

impl Event {
    /// What this answers, if it is an answer that only names an ID.
    pub fn verdict(&self) -> Option<(EntryId, Verdict)> {
        Some(match self.clone() {
            Self::Decision { message, allow } => (message, Verdict::Message { allow }),
            Self::ChangeAnswered {
                request,
                allow,
                members,
            } => (request, Verdict::Change { allow, members }),
            Self::RoleAnswered {
                request,
                allow,
                page,
            } => (request, Verdict::Role { allow, page }),
            Self::DialogAnswer { dialog, reply } => (dialog, Verdict::Dialog(reply)),
            Self::Context(ContextEvent::Answered { wish, to, answer }) => {
                (wish, Verdict::Context { to, answer })
            }
            _ => return None,
        })
    }

    /// Whether an answer can be about this.
    pub fn is_answerable(&self) -> bool {
        if let Self::Bond { bond, .. } = self {
            use crate::PersonBond::{AgentAsked, Knocked};
            return matches!(bond.read(), Ok(AgentAsked { .. } | Knocked { .. }));
        }
        matches!(
            self,
            Self::Message(_)
                | Self::ToSubagent { .. }
                | Self::ChangeAsked { .. }
                | Self::RoleAsked { .. }
                | Self::Dialog(_)
                | Self::Context(ContextEvent::Wished { .. })
        )
    }
}

/// What the Human reads about an `Altered`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AlteredRequest {
    /// The machine that signed the request.
    pub asked_by: Label,
    /// Where the answer was given.
    pub answered_on: Label,
    /// The machine with another request.
    pub on: Label,
}

impl fmt::Display for AlteredRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            asked_by,
            answered_on,
            on,
        } = self;
        write!(
            f,
            "your answer on {answered_on} did nothing on {on}, which has another request of \
             {asked_by} with the same number"
        )
    }
}

impl std::error::Error for AlteredRequest {}

impl Diagnostic for AlteredRequest {
    fn code(&self) -> &'static str {
        "request.altered"
    }

    fn why(&self) -> String {
        format!(
            "murmur never does that, so somebody may have {} or {}",
            self.asked_by, self.answered_on
        )
    }

    fn fix(&self) -> String {
        format!(
            "read the request again on {}, and refuse it there; if you do not know why this \
             happened, remove {} with `murmur machines remove {}`",
            self.on, self.asked_by, self.asked_by
        )
    }
}
