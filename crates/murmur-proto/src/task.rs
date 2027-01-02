//! Tasks: their states, what can be done to them and by whom.

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::{AgentRef, Author, Check, EntryId, GateSet, PlaneId, Risk, room::is_false};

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
// `default` below is about options, and asks nothing of what is in them.
#[serde(bound(deserialize = "A: Deserialize<'de>, T: Deserialize<'de>"))]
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
    /// By its reviewer, before `Accept`: what it did for each point, and what it saw.
    /// Where only the Human finishes a task, it waits for them after this.
    Proof {
        task: T,
        tried: Vec<String>,
        /// The points in the same order. The engine fills them in, unless there is only
        /// one entry for all of them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        points: Vec<String>,
        /// `TaskInfo::seen` of the text that it is about. For no other. By the engine.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// What it has to do with others. What is left out stays as it is.
    Plan {
        task: T,
        /// It is a goal: its tasks are the work.
        #[serde(default, skip_serializing_if = "is_false")]
        goal: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part_of: Option<T>,
        /// Those that have to be done before it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<Vec<T>>,
        /// Questions to the Human that have to be answered before it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        asks: Vec<EntryId>,
        /// The order in words, for those who read it in Plane. By the engine.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    /// What can go wrong with it. Only the Human says that it is less than before.
    Risk {
        task: T,
        risk: Risk,
    },
    /// By murmur, right before its worker finishes it: when the command of the project
    /// ended well for the last time. `None`: murmur could not see it.
    Checked {
        task: T,
        command: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        passed: Option<u64>,
    },
    /// By its worker: the work is done, and nobody tested it yet. It stays in work, and
    /// its worker can begin another one.
    Written {
        task: T,
        /// What is there, and what still has to be tested.
        what: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        commit: Option<String>,
    },
    /// Its worker or reviewer ran a check on a commit.
    Ran {
        task: T,
        command: String,
        commit: String,
        passed: bool,
        /// murmur saw it end well. By the daemon, whatever a client says.
        #[serde(default, skip_serializing_if = "is_false")]
        seen: bool,
    },
    /// When it is due, and how long the work should take. What is left out stays, and 0
    /// takes it away.
    Time {
        task: T,
        /// The end of that day, in Unix milliseconds.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        due: Option<u64>,
        /// In milliseconds.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expect: Option<u64>,
    },
    /// The Human turns one check on or off for this task, or lets it pass once. `None`: it
    /// is as its project says.
    Gate {
        task: T,
        check: Check,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        set: Option<GateSet>,
    },
    /// By murmur: a goal goes where its tasks are.
    Follow {
        task: T,
        to: TaskState,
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
    /// What became of an act in Plane.
    Carried {
        entry: EntryId,
        /// Set for a new one.
        task: Option<T>,
        /// Why nothing was written, if that is so.
        refused: Option<String>,
        /// What Plane calls the task, such as SHOP-12, if that is known. Plane lists open
        /// tasks only, so nobody could say it later. The engine fills it in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
    },
    /// The Human read what Plane refused, and wants to see it no longer.
    PutAway {
        task: T,
        /// The acts that were refused. The engine fills them in, so that nobody puts
        /// away what was refused later.
        #[serde(default)]
        acts: Vec<EntryId>,
    },
}

/// As clients write it.
pub type NamedAct = TaskAct<Address, String>;

/// One act in the log. It counts only from the machine of the agent in question, or
/// from one of the Human's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskEntry {
    pub by: Author,
    /// The state it had for whoever did this. If it changed since, nothing is written.
    pub saw: Option<TaskState>,
    /// It was repeated, although its form or a similar task spoke against it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sure: bool,
    /// The last act on this task that whoever did this knew. If it did not lead to
    /// `saw`, somebody moved the task in Plane since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<EntryId>,
    /// By the daemon itself, by the rules for tasks.
    #[serde(default, skip_serializing_if = "is_false")]
    pub murmur: bool,
    /// Which text the Human let agents work by, see `TaskInfo::seen`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// murmur asked nothing of its agent, since nothing is checked there.
    #[serde(default, skip_serializing_if = "is_false")]
    pub free: bool,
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
            (Self::Proof { .. }, Review) => (&[Reviewer], Review),
            // The Human can also finish what never was in review.
            (Self::Accept { .. }, Later | ToDo | InWork) => (&[Human], Done),
            (Self::Wait { .. }, ToDo | InWork) => (&[Human, Lead, Worker], from),
            (Self::Wait { .. }, Review) => (&[Human, Lead, Reviewer], from),
            (Self::Plan { .. }, Later | ToDo | InWork | Review) => (LEADS, from),
            (Self::Risk { .. }, Later | ToDo | InWork | Review) => {
                (&[Human, Lead, Worker, Reviewer], from)
            }
            (Self::Checked { .. }, InWork) => (&[Murmur], from),
            (Self::Written { .. }, InWork) => (&[Worker], from),
            (Self::Ran { .. }, InWork | Review) => (&[Worker, Reviewer], from),
            (Self::Time { .. }, Later | ToDo | InWork | Review) => (LEADS, from),
            (Self::Gate { .. }, Later | ToDo | InWork | Review) => (&[Human], from),
            (Self::Follow { to: InWork, .. }, Later | ToDo | Review) => (LEADS, InWork),
            (Self::Follow { to: Review, .. }, InWork) => (LEADS, Review),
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
