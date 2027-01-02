//! What an agent that does not lead wants to have written. It is no task before the lead
//! or the Human said so, and each one gets an answer.

use murmur_core::Address;
use serde::{Deserialize, Serialize};

/// Without an answer, of one agent. A stuck one must not flood the lead.
pub const MAX_PROPOSALS: usize = 10;

/// What became of a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Judged {
    /// There is a task for it now.
    Added,
    /// A task that was there says it now.
    Changed,
    /// Another task or proposal has the same in it.
    Joined,
    /// With a reason.
    Refused,
}

impl Judged {
    pub const ALL: [Self; 4] = [Self::Added, Self::Changed, Self::Joined, Self::Refused];

    pub fn word(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Changed => "changed",
            Self::Joined => "joined",
            Self::Refused => "refused",
        }
    }
}

/// As everybody sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    /// What people type to name it.
    pub key: String,
    /// Who proposed it. `None` if that agent left.
    pub by: Option<Address>,
    /// The key of its project, if it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The key of the task that should say this. `None`: it is to be a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    pub title: String,
    pub text: String,
    /// In Unix milliseconds.
    pub at: u64,
    /// `None` while it waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<ProposalAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalAnswer {
    pub verdict: Judged,
    /// The key of the task that it is about now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// `None`: the Human, or a lead that left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Address>,
    /// In Unix milliseconds.
    pub at: u64,
}

impl ProposalAnswer {
    /// After "Your proposal", or after its title.
    pub fn words(&self) -> String {
        let task = self.task.as_deref();
        match (self.verdict, task) {
            (Judged::Added, Some(task)) => format!("is a task now: {task}"),
            (Judged::Added, None) => "is a task now".into(),
            (Judged::Changed, Some(task)) => format!("is in {task} now"),
            (Judged::Changed, None) => "is in the task now".into(),
            (Judged::Joined, Some(task)) => format!("was joined with {task}"),
            (Judged::Joined, None) => "was joined with another one".into(),
            (Judged::Refused, _) => "was refused".into(),
        }
    }
}
