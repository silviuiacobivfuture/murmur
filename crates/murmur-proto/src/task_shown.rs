//! Tasks as they are shown: in lists, in full, and with what keeps them from going on.

use murmur_core::Address;
use serde::{Deserialize, Serialize};

use crate::{
    Failure, TaskAnswer, TaskId, TaskPart, TaskPlace, TaskProof, TaskState, room::is_false,
};

/// Why a task does not go on at the moment. It keeps its state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mark", rename_all = "snake_case")]
pub enum Mark {
    /// Something else has to happen first.
    Waits {
        what: String,
    },
    /// A question or a dialog of its agent is open.
    AsksYou,
    /// The message with it needs the Human's yes.
    NeedsYes,
    /// Somebody else wrote it, and the lead may not begin without the Human.
    Foreign,
    /// Besides `Foreign`: the Human allowed it, and somebody else changed what it
    /// says since. It waits in whatever state it is.
    Rewritten,
    AgentAway,
    /// Its agent ended a turn and said nothing about it.
    Silent,
    /// Its agent was stopped by this kind of error.
    Error {
        kind: String,
    },
    Interrupted,
    /// There is nobody left who may finish it but the Human.
    NeedsFinish,
    /// Plane did not take a change of it. Until somebody tries that again or the
    /// Human puts it away.
    Refused {
        /// What was refused and why, as sentences.
        what: String,
        /// Whose change it was. `None` for the Human's, and for murmur's own.
        #[serde(default)]
        by: Option<Address>,
        /// It was the Human's.
        #[serde(default)]
        yours: bool,
        /// The task itself was refused, so it is nowhere but here.
        #[serde(default, skip_serializing_if = "is_false")]
        unmade: bool,
    },
}

/// A task, for lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskInfo {
    /// Such as SHOP-12, or a short ID while Plane does not have it. Requests take
    /// this.
    pub key: String,
    pub title: String,
    /// The key of its project, such as SHOP.
    pub project: String,
    pub state: TaskState,
    #[serde(default)]
    pub marks: Vec<Mark>,
    #[serde(default)]
    pub worker: Option<Address>,
    #[serde(default)]
    pub reviewer: Option<Address>,
    /// When its state or marks last changed, in Unix milliseconds.
    pub since: u64,
    /// The last change of it is in Plane.
    pub sent: bool,
    /// Tells its title and text from any other. `Allow` repeats it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub seen: String,
    /// What it has to do with other tasks, and with the Human.
    #[serde(default, skip_serializing_if = "TaskPlace::is_empty")]
    pub place: TaskPlace,
}

/// A task in full. What it says comes from Plane, where others can write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    #[serde(flatten)]
    pub info: TaskInfo,
    pub text: String,
    /// The name of its author in Plane. Not proven.
    pub written_by: String,
    #[serde(default)]
    pub module: Option<String>,
    /// Its page in Plane.
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub result: String,
    /// How often it was given back.
    #[serde(default)]
    pub rounds: u8,
    /// Oldest first.
    #[serde(default)]
    pub steps: Vec<TaskStep>,
    /// What entries call it. `None` only from a machine that does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<TaskId>,
    #[serde(default, skip_serializing_if = "TaskProof::is_empty")]
    pub proof: TaskProof,
    /// Whether the command of the project ended well before it was finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<TaskProgram>,
    /// What the Human was asked about it. Only in an answer to `TaskAsk::Show`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<TaskAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskProgram {
    pub command: String,
    /// When it ended well, in Unix milliseconds. `None`: murmur could not see it.
    #[serde(default)]
    pub passed: Option<u64>,
    /// When its worker finished the task.
    pub at: u64,
}

/// `TaskStep::what` of a remark, which moves nothing.
pub const COMMENTED: &str = "Comment";

impl Task {
    /// The last thing that was done to it. A remark is none.
    pub fn last_step(&self) -> Option<&TaskStep> {
        let mut steps = self.steps.iter().rev();
        steps.find(|step| step.what != COMMENTED)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskStep {
    /// In Unix milliseconds.
    pub at: u64,
    /// `None` for what was done in Plane.
    pub by: Option<Address>,
    pub part: TaskPart,
    pub state: TaskState,
    #[serde(default)]
    pub note: String,
    /// What was done, in words, where it left the state as it was, such as "Given to
    /// api@desk". Empty where the state says it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub what: String,
}

/// Answers `Tasks`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskList {
    /// By state, then the longest waiting first.
    pub tasks: Vec<TaskInfo>,
    /// There are more than fit.
    #[serde(default)]
    pub more: bool,
    /// What agents propose, the oldest first. With `closed`, also those with an answer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proposals: Vec<crate::Proposal>,
    /// Why there are none, or why they may be old.
    #[serde(default)]
    pub problem: Option<Failure>,
}

/// What the Human is asked about a task in the Inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskWish {
    /// Answered with `Accept` or `GiveBack`.
    Finish,
    /// Somebody else wrote it, or it is risky work, see `TaskPlace::asks_first`.
    /// Answered with `Allow` or `Cancel`.
    Allow,
    /// Plane did not take what the Human did. Answered with `PutAway`, or by trying
    /// it again.
    Refused,
}
