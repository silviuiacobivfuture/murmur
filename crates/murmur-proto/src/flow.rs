//! The way of work of each project as a picture needs it: which stages there are,
//! what is in each, whose turn it is and where it is stuck. There is no number about
//! an agent in here, so that nothing can rank them.

use murmur_core::Address;
use serde::{Deserialize, Serialize};

use crate::{Failure, Finisher, REVIEW_ROUNDS, RoomSettings, TaskInfo, WorkRole};

/// Of the trend, and how far back finished tasks count.
pub const FLOW_DAYS: usize = 14;
/// Tasks that a stage lists. Its count is of all.
pub const MAX_FLOW_TASKS: usize = 50;
/// With fewer finished tasks nothing is called usual.
pub const FLOW_ENOUGH: usize = 5;

/// Answers `TaskAsk::Flow`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskFlows {
    /// Those that agents of the room have. By key.
    pub projects: Vec<ProjectFlow>,
    /// The one agent that creates tasks and gives them out.
    #[serde(default)]
    pub lead: Option<Address>,
    /// When Plane last answered, in Unix milliseconds. All below is from then.
    #[serde(default)]
    pub at: Option<u64>,
    /// Why there are none, or why they may be old.
    #[serde(default)]
    pub problem: Option<Failure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFlow {
    /// Such as SHOP.
    pub project: String,
    pub name: String,
    pub rules: FlowRules,
    /// In order, and only those that this project has.
    pub stages: Vec<FlowStage>,
    /// Who has this project, by name.
    pub people: Vec<FlowAgent>,
    /// What only the Human can do, the longest waiting first.
    pub for_you: Vec<ForYou>,
    /// What does not go on, or is slow, the longest first.
    pub stuck: Vec<Stuck>,
    /// `None` as long as fewer than `FLOW_ENOUGH` tasks were finished.
    #[serde(default)]
    pub trend: Option<Trend>,
}

/// What murmur makes sure of in this project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowRules {
    pub preset: Preset,
    /// Every check there is, on or off.
    pub checks: Vec<FlowCheck>,
    /// The lead may begin what somebody else wrote, without the Human.
    pub lead_begins: bool,
    /// After so many returns only the Human finishes a task.
    pub most_rounds: u8,
}

/// Which checks go together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// Agents work free of all this. Its tasks are shown as Plane has them.
    Off,
    Light,
    Normal,
    Strict,
    /// The Human chose each check.
    Own,
}

impl Preset {
    pub fn word(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Light => "Light",
            Self::Normal => "Normal",
            Self::Strict => "Strict",
            Self::Own => "Own choice",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowCheck {
    pub check: Check,
    pub on: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// A task says why and "done when" before anybody begins it.
    Ready,
    /// It waits for the tasks that come before it.
    Order,
    /// Another agent reviews it.
    Review,
    /// The reviewer says what it tried, for each point.
    Proof,
    /// The program that checks the project has to pass.
    Program,
    /// Risky work needs the Human's yes first.
    Careful,
    /// The Human finishes every task.
    YouFinish,
    /// Whoever says nothing about a task is reminded, and stuck work is shown.
    Reminders,
}

impl Check {
    pub const ALL: [Self; 8] = [
        Self::Ready,
        Self::Order,
        Self::Review,
        Self::Proof,
        Self::Program,
        Self::Careful,
        Self::YouFinish,
        Self::Reminders,
    ];
}

impl FlowRules {
    pub fn has(&self, check: Check) -> bool {
        self.checks.iter().any(|one| one.check == check && one.on)
    }

    /// What murmur makes sure of in every project of a room, as long as there is
    /// no setting for each.
    pub fn of_room(settings: &RoomSettings) -> Self {
        let is_on = |check: &Check| match check {
            Check::Ready | Check::Review | Check::Reminders => true,
            Check::YouFinish => settings.finisher == Finisher::Human,
            Check::Order | Check::Proof | Check::Program | Check::Careful => false,
        };
        let checks = Check::ALL.iter().map(|check| FlowCheck {
            check: *check,
            on: is_on(check),
        });
        Self {
            preset: Preset::Light,
            checks: checks.collect(),
            lead_begins: settings.lead_begins,
            most_rounds: REVIEW_ROUNDS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Later,
    ToDo,
    InWork,
    Review,
    /// In Plane it is still in review. Only the Human can finish it.
    You,
    Done,
}

impl Stage {
    pub fn word(self) -> &'static str {
        match self {
            Self::Later => "Later",
            Self::ToDo => "To do",
            Self::InWork => "In work",
            Self::Review => "Review",
            Self::You => "You finish it",
            Self::Done => "Done",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowStage {
    pub stage: Stage,
    /// In Done, those of the last `FLOW_DAYS`.
    pub count: usize,
    /// The longest waiting first. In Done, the latest first.
    pub tasks: Vec<FlowTask>,
    /// How long tasks were in it, the median of those that are done.
    #[serde(default)]
    pub usual_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowTask {
    #[serde(flatten)]
    pub info: TaskInfo,
    /// Since when it is in this stage, in Unix milliseconds.
    pub entered: u64,
    /// `None` in Later and Done.
    #[serde(default)]
    pub turn: Option<Turn>,
    /// How often it was given back.
    #[serde(default)]
    pub rounds: u8,
}

/// Who has to do something so that a task goes on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "turn", rename_all = "snake_case")]
pub enum Turn {
    You,
    Lead,
    Agent {
        agent: Address,
    },
    /// It does not have the task yet, and agents are told of it after that.
    Plane,
    /// Something that nobody in the room does.
    Outside,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowAgent {
    pub agent: Address,
    pub roles: Vec<WorkRole>,
    /// The keys of what it works on and reviews now.
    #[serde(default)]
    pub doing: Vec<String>,
    #[serde(default)]
    pub reviewing: Vec<String>,
    /// Its Claude ended, or its machine cannot be reached.
    #[serde(default)]
    pub away: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForYou {
    pub key: String,
    pub what: Wanted,
    pub since: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wanted {
    /// See `TaskWish`, for the first three.
    Finish,
    Allow,
    Refused,
    /// Its agent asked something.
    Answer,
    /// The message with it needs a yes.
    Message,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stuck {
    pub key: String,
    #[serde(flatten)]
    pub why: StuckWhy,
    /// When it came into its stage, or when this began, if that is known.
    pub since: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum StuckWhy {
    /// Its agent cannot be reached.
    Away,
    /// The machine of the lead cannot be reached, and only the lead can go on.
    LeadAway,
    Error {
        kind: String,
    },
    Interrupted,
    Silent,
    /// Plane did not take a change of an agent.
    Refused,
    Outside {
        what: String,
    },
    /// It was given back so often.
    Rounds {
        times: u8,
    },
    /// Much longer in its stage than usual.
    Longer,
}

/// Of the last `FLOW_DAYS`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trend {
    /// How many were done in each span of 24 hours. The last one ends now.
    pub done: Vec<usize>,
    /// From the first work on a task until it was done, the median.
    #[serde(default)]
    pub median_ms: Option<u64>,
    /// How long a task waited until the Human finished it, the median.
    #[serde(default)]
    pub you_ms: Option<u64>,
    /// Of those that were reviewed, how many were never given back.
    #[serde(default)]
    pub first_try_percent: Option<u8>,
    /// Were done, and had to be opened again.
    #[serde(default)]
    pub came_back: usize,
}
