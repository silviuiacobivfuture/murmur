//! Tasks: their states, what can be done to them and by whom.

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::{AgentRef, Author, EntryId, Failure, PlaneId, room::is_false};

/// Open tasks that machines tell each other, and that a status has.
pub const MAX_TASKS: usize = 500;
/// Of a task's text, in bytes.
pub const MAX_TASK_TEXT: usize = 8 * 1024;
/// Of a result, a reason or a comment, in characters.
pub const MAX_TASK_NOTE: usize = 2_000;
/// Of a title, in characters.
pub const MIN_TITLE: usize = 10;
pub const MAX_TITLE: usize = 80;
/// After so many times that a reviewer gave it back, only the Human can finish it.
pub const REVIEW_ROUNDS: u8 = 3;
/// New ones by the lead without the Human.
pub const TASKS_PER_HOUR: usize = 20;

/// Which one, in entries.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum TaskId {
    Plane {
        project: PlaneId,
        item: PlaneId,
    },
    /// The entry that made it, until Plane has it. Both name the same task.
    New(EntryId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Later,
    ToDo,
    InWork,
    Review,
    Done,
    Cancelled,
}

impl TaskState {
    pub const ALL: [Self; 6] = [
        Self::Later,
        Self::ToDo,
        Self::InWork,
        Self::Review,
        Self::Done,
        Self::Cancelled,
    ];

    pub fn is_open(self) -> bool {
        !matches!(self, Self::Done | Self::Cancelled)
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Later => "Later",
            Self::ToDo => "To do",
            Self::InWork => "In work",
            Self::Review => "Review",
            Self::Done => "Done",
            Self::Cancelled => "Cancelled",
        }
    }
}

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

/// What a task says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskDraft {
    /// What somebody can do or gets afterwards.
    pub title: String,
    pub why: String,
    /// How anybody can tell that it is done.
    pub done_when: String,
    /// What is not part of it. May be empty.
    #[serde(default)]
    pub not: String,
}

/// One thing that somebody does to a task. `A` and `T` are [`AgentRef`] and
/// [`TaskId`] in entries. In requests they are an address and what people type,
/// such as SHOP-12.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "snake_case", deny_unknown_fields)]
pub enum TaskAct<A = AgentRef, T = TaskId> {
    /// By an agent that is not the lead, it is a wish that the lead gets.
    New {
        /// Until 0.4 a task was for a team. Only read, to know that it was one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        team: Option<Label>,
        /// `None` if the room has only one.
        project: Option<PlaneId>,
        draft: TaskDraft,
        module: Option<PlaneId>,
        /// To Later, instead of To do.
        #[serde(default)]
        later: bool,
    },
    Edit {
        task: T,
        draft: TaskDraft,
    },
    /// To a worker, with a message for it only.
    Give {
        task: T,
        to: A,
        note: String,
    },
    /// By murmur, when the task reaches its worker in a turn.
    Begin {
        task: T,
    },
    Finish {
        task: T,
        /// What is possible now.
        result: String,
        /// How that was checked.
        checked: String,
    },
    /// To its worker, from review.
    GiveBack {
        task: T,
        missing: String,
    },
    Accept {
        task: T,
    },
    Wait {
        task: T,
        what: String,
    },
    /// Its worker cannot do it, or somebody takes it back to To do.
    Stop {
        task: T,
        why: String,
    },
    /// Names who reviews it.
    Review {
        task: T,
        by: A,
    },
    /// Between Later and To do, and from Done or Cancelled to To do.
    Move {
        task: T,
        to: TaskState,
        why: String,
    },
    Cancel {
        task: T,
        why: String,
    },
    /// The Human does not understand the text. The lead writes it again.
    Unclear {
        task: T,
        what: String,
    },
    /// The Human allows the lead to begin what somebody else wrote.
    Allow {
        task: T,
        /// `TaskInfo::seen` of the text that they saw. The yes is for no other.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// By the machine that asks Plane: what became of an act there.
    Carried {
        entry: EntryId,
        /// Set for a new one.
        task: Option<T>,
        /// Why nothing was written, if that is so.
        refused: Option<String>,
    },
    /// The Human read what Plane refused, and wants to see it no longer.
    PutAway {
        task: T,
        /// The acts that were refused. The engine fills them in, since only it knows
        /// them, and so nobody puts away what was refused later.
        #[serde(default)]
        acts: Vec<EntryId>,
    },
}

/// As clients write it.
pub type NamedAct = TaskAct<Address, String>;

/// One act in the log. It counts only if the machine that signed it is that of
/// the agent in question, or one of the Human's for the Human.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskEntry {
    pub by: Author,
    /// The state it had for whoever did this. If Plane has another one by now,
    /// nothing is written.
    pub saw: Option<TaskState>,
    /// The form or a similar task spoke against it, and it was repeated.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sure: bool,
    /// The last act on this task that whoever did this knew. If `saw` is not the
    /// state that it led to, somebody moved the task in Plane since. Without this,
    /// two acts at the same time could not be told from that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<EntryId>,
    /// By the daemon itself, by the rules for tasks, and by nobody in particular.
    #[serde(default, skip_serializing_if = "is_false")]
    pub murmur: bool,
    /// Which text the Human let agents work by, see `TaskInfo::seen`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub act: TaskAct,
}

/// What somebody is to a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPart {
    Human,
    Lead,
    /// The one that it is given to.
    Worker,
    /// The one who reviews it, and never worked on it.
    Reviewer,
    /// The daemon by itself.
    Murmur,
}

impl<A, T> TaskAct<A, T> {
    /// Who may do this to a task in a state, and into which state it goes. The
    /// one table for the engine, the tools and the screens. `None`: nobody, in
    /// this state. A new task has no state yet, so its answer is the same for all.
    pub fn allowed(&self, from: TaskState) -> Option<(&'static [TaskPart], TaskState)> {
        use TaskPart::{Human, Lead, Murmur, Reviewer, Worker};
        use TaskState::{Cancelled, Done, InWork, Later, Review, ToDo};
        const LEADS: &[TaskPart] = &[Human, Lead];
        Some(match (self, from) {
            (Self::New { later: true, .. }, _) => (LEADS, Later),
            (Self::New { .. }, _) => (LEADS, ToDo),
            (Self::Edit { .. }, Later | ToDo | InWork | Review) => (LEADS, from),
            (Self::Give { .. }, ToDo) => (LEADS, ToDo),
            (Self::Begin { .. }, ToDo) => (&[Murmur], InWork),
            (Self::Finish { .. }, InWork) => (&[Human, Worker], Review),
            (Self::GiveBack { .. }, Review) => (&[Human, Reviewer], InWork),
            (Self::Accept { .. }, Review) => (&[Human, Reviewer], Done),
            // The Human can also finish what never was in review.
            (Self::Accept { .. }, Later | ToDo | InWork) => (&[Human], Done),
            (Self::Wait { .. }, ToDo | InWork) => (&[Human, Lead, Worker], from),
            (Self::Wait { .. }, Review) => (&[Human, Lead, Reviewer], from),
            (Self::Stop { .. }, InWork) => (&[Human, Lead, Worker, Murmur], ToDo),
            (Self::Stop { .. }, ToDo) => (&[Human, Lead, Worker, Murmur], ToDo),
            (Self::Review { .. }, InWork | Review) => (LEADS, from),
            (Self::Move { to: ToDo, .. }, Later | Done | Cancelled) => (LEADS, ToDo),
            (Self::Move { to: Later, .. }, ToDo) => (LEADS, Later),
            // The lead only what an agent created. The engine knows which.
            (Self::Cancel { .. }, Later | ToDo | InWork | Review) => (LEADS, Cancelled),
            (Self::Unclear { .. }, Later | ToDo | InWork | Review) => (&[Human], from),
            (Self::Allow { .. }, Later | ToDo | InWork | Review) => (&[Human], from),
            (Self::Carried { .. }, _) => (&[Murmur], from),
            (Self::PutAway { .. }, _) => (&[Human], from),
            _ => return None,
        })
    }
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
    /// Why there are none, or why they may be old.
    #[serde(default)]
    pub problem: Option<Failure>,
}

/// What the Human is asked about a task on Home.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskWish {
    /// Answered with `Accept` or `GiveBack`.
    Finish,
    /// Somebody else wrote it. Answered with `Allow` or `Cancel`.
    Allow,
    /// Plane did not take what the Human did. Answered with `PutAway`, or by trying
    /// it again.
    Refused,
}
