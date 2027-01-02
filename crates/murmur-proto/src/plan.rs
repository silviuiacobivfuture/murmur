//! What a task has to do with others: the goal that it is a part of, and what comes
//! before it. And what can go wrong with it, and what the Human has to answer first.

use serde::{Deserialize, Serialize};

use crate::{AgentRef, EntryId, Gate, Priority, TaskAct, TaskId, TaskTime, room::is_false};

/// Of one goal. More are two goals.
pub const MAX_GOAL_TASKS: usize = 12;
/// Of one task.
pub const MAX_AFTER: usize = 8;
pub const MAX_TASK_QUESTIONS: usize = 3;
/// New ones by the lead within a day that belong to no goal, where results are proven.
pub const LOOSE_TASKS: usize = 3;

/// The worst that can happen if a task is done wrong. Everything but `Nothing` makes it
/// risky work, which the Human allows before and finishes after.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Nothing,
    /// Somebody can lose money.
    Money,
    /// Others can see what is private.
    PrivateData,
    /// Somebody gets in who should not, or nobody does any more.
    Access,
    /// It cannot be undone.
    NoWayBack,
}

impl Risk {
    pub const ALL: [Self; 5] = [
        Self::Nothing,
        Self::Money,
        Self::PrivateData,
        Self::Access,
        Self::NoWayBack,
    ];

    pub fn is_risky(self) -> bool {
        self != Self::Nothing
    }

    /// After "because", or alone.
    pub fn words(self) -> &'static str {
        match self {
            Self::Nothing => "nothing bad can happen",
            Self::Money => "money can be lost",
            Self::PrivateData => "private data can become known",
            Self::Access => "the wrong people can get in",
            Self::NoWayBack => "it cannot be undone",
        }
    }
}

/// How a client says it, together with a new task or about one that is there. What is
/// left out stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct TaskPlan<T = String> {
    /// It is a goal: its tasks are the work, and nobody works on it directly.
    #[serde(default, skip_serializing_if = "is_false")]
    pub goal: bool,
    /// The goal that it is a part of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_of: Option<T>,
    /// Those that have to be done before it. In place of what was there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Vec<T>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<Risk>,
    /// Nobody begins it before the Human answered these.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<TaskQuestion>,
    /// The end of the day on which it is due, in Unix milliseconds. 0 takes it away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<u64>,
    /// How long the work should take, in milliseconds. 0 takes it away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<u64>,
    /// How important it is. `Priority::None` takes it away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
}

impl<T> Default for TaskPlan<T> {
    fn default() -> Self {
        Self {
            goal: false,
            part_of: None,
            after: None,
            risk: None,
            questions: Vec::new(),
            due: None,
            expect: None,
            priority: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskQuestion {
    pub ask: String,
    /// What whoever asks would do without an answer.
    pub proposed: String,
}

/// What everybody sees of that.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPlace {
    #[serde(default, skip_serializing_if = "is_false")]
    pub goal: bool,
    /// The key of the goal that it is a part of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_of: Option<String>,
    /// The keys of those that come before it and are still open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
    /// Why it is risky work, if it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub careful: Option<Risk>,
    /// Every task of its project is, whatever can go wrong.
    #[serde(default, skip_serializing_if = "is_false")]
    pub all_careful: bool,
    /// The Human has to allow it before somebody goes on with it. Answered with `Allow`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub asks_first: bool,
    /// Questions about it that the Human has not answered.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<EntryId>,
    /// Why nobody can begin it now, as a sentence without a point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_ready: Option<String>,
    /// Of a goal: how many of its tasks are done, and how many there are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<(usize, usize)>,
    #[serde(default, skip_serializing_if = "Priority::is_none")]
    pub priority: Priority,
    /// When it is due, and where its time went.
    #[serde(default, skip_serializing_if = "TaskTime::is_empty")]
    pub time: TaskTime,
    /// The checks that are not as its project says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gates: Vec<Gate>,
}

impl TaskPlace {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether only the Human finishes it, whatever is set for its project.
    pub fn is_yours(&self) -> bool {
        self.goal || self.careful.is_some() || self.all_careful
    }
}

/// What the Human was asked about a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAnswer {
    pub ask: String,
    /// `None` until they said something.
    #[serde(default)]
    pub answer: Option<String>,
}

/// A new task that is not in the log yet, or one that is there. `A` and `T` are as in
/// [`TaskAct`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Planned<A = AgentRef, T = TaskId> {
    New(TaskAct<A, T>),
    Known(T),
}

impl<A, T> TaskAct<A, T> {
    /// Which task it is about. `None` for a new one, and for what became of an act.
    pub fn task(&self) -> Option<&T> {
        match self {
            Self::Edit { task, .. }
            | Self::Give { task, .. }
            | Self::Begin { task }
            | Self::Finish { task, .. }
            | Self::GiveBack { task, .. }
            | Self::Accept { task }
            | Self::Proof { task, .. }
            | Self::Wait { task, .. }
            | Self::Stop { task, .. }
            | Self::Review { task, .. }
            | Self::Move { task, .. }
            | Self::Cancel { task, .. }
            | Self::Unclear { task, .. }
            | Self::PutAway { task, .. }
            | Self::Plan { task, .. }
            | Self::Risk { task, .. }
            | Self::Follow { task, .. }
            | Self::Checked { task, .. }
            | Self::Comment { task, .. }
            | Self::Written { task, .. }
            | Self::Ran { task, .. }
            | Self::Time { task, .. }
            | Self::Priority { task, .. }
            | Self::Gate { task, .. }
            | Self::Allow { task, .. } => Some(task),
            Self::New { .. } | Self::Carried { .. } | Self::Propose { .. } | Self::Judge { .. } => {
                None
            }
        }
    }

    /// The same, to write another name for it.
    pub fn task_mut(&mut self) -> Option<&mut T> {
        match self {
            Self::Edit { task, .. }
            | Self::Give { task, .. }
            | Self::Begin { task }
            | Self::Finish { task, .. }
            | Self::GiveBack { task, .. }
            | Self::Accept { task }
            | Self::Proof { task, .. }
            | Self::Wait { task, .. }
            | Self::Stop { task, .. }
            | Self::Review { task, .. }
            | Self::Move { task, .. }
            | Self::Cancel { task, .. }
            | Self::Unclear { task, .. }
            | Self::PutAway { task, .. }
            | Self::Plan { task, .. }
            | Self::Risk { task, .. }
            | Self::Follow { task, .. }
            | Self::Checked { task, .. }
            | Self::Comment { task, .. }
            | Self::Written { task, .. }
            | Self::Ran { task, .. }
            | Self::Time { task, .. }
            | Self::Priority { task, .. }
            | Self::Gate { task, .. }
            | Self::Allow { task, .. } => Some(task),
            Self::New { .. } | Self::Carried { .. } | Self::Propose { .. } | Self::Judge { .. } => {
                None
            }
        }
    }
}
