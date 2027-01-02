//! Tasks, and what the Human can do with them.

use super::{CheckWord, TaskGate};
use clap::{Args, Subcommand, ValueEnum};
use murmur_proto::{Priority, Risk, TaskState, day_end, length_of};

pub const CHECK: &str = "\
Examples:
  murmur tasks check SHOP-12 review off       Nobody has to review it
  murmur tasks check SHOP-12 program once     It passes the check command one time
  murmur tasks check SHOP-10 you-finish on    For a goal: all of its tasks
  murmur tasks check SHOP-12 review project   As its project says

To check less needs your PIN.";

pub const TASKS: &str = "\
Examples:
  murmur tasks                              What needs you first, then the rest
  murmur tasks list --project SHOP --state review
  murmur tasks flow SHOP                    The way of work of a project
  murmur tasks show SHOP-12
  murmur history --tasks api@desk           What one agent did to tasks, by day
  murmur tasks new \"Customers can pay by card\" --project SHOP
  murmur tasks plan SHOP-12 --part-of SHOP-10 --after SHOP-11 --risk money
  murmur tasks proposals                    What agents propose
  murmur tasks plan SHOP-12 --due 2027-01-05 --expect 2h
  murmur tasks finish SHOP-12
  murmur tasks give-back SHOP-12 \"The receipt is missing\"

What changes a task is yours to do: by hand in a terminal, in the window, or on the
page. Agents have tools of their own for their part.";

#[derive(Debug, Default, Args)]
pub struct TaskFilter {
    /// Only those of this project, by its key
    #[arg(long, value_name = "PROJECT")]
    pub project: Option<String>,
    /// Only those in this state
    #[arg(long, value_name = "STATE", conflicts_with = "all")]
    pub state: Option<StateWord>,
    /// Also those that are done or cancelled
    #[arg(long, short)]
    pub all: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StateWord {
    /// What only you can let go on
    NeedsYou,
    Later,
    ToDo,
    InWork,
    Review,
    Done,
    Cancelled,
}

impl StateWord {
    /// `None` for what needs the Human, whatever its state is.
    pub fn state(self) -> Option<TaskState> {
        Some(match self {
            Self::NeedsYou => return None,
            Self::Later => TaskState::Later,
            Self::ToDo => TaskState::ToDo,
            Self::InWork => TaskState::InWork,
            Self::Review => TaskState::Review,
            Self::Done => TaskState::Done,
            Self::Cancelled => TaskState::Cancelled,
        })
    }
}

/// What a task says. What is missing is asked for.
#[derive(Debug, Default, Args)]
pub struct Draft {
    /// Why it is wanted
    #[arg(long, value_name = "TEXT")]
    pub why: Option<String>,
    /// How anybody can tell that it is done
    #[arg(long, value_name = "TEXT")]
    pub done: Option<String>,
    /// What is not part of it
    #[arg(long, value_name = "TEXT")]
    pub not: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RiskWord {
    /// Nothing bad can happen
    Nothing,
    /// Money can be lost
    Money,
    /// Private data can become known
    PrivateData,
    /// The wrong people can get in
    Access,
    /// It cannot be undone
    NoWayBack,
}

impl From<RiskWord> for Risk {
    fn from(word: RiskWord) -> Self {
        match word {
            RiskWord::Nothing => Self::Nothing,
            RiskWord::Money => Self::Money,
            RiskWord::PrivateData => Self::PrivateData,
            RiskWord::Access => Self::Access,
            RiskWord::NoWayBack => Self::NoWayBack,
        }
    }
}

/// What a task has to do with others.
#[derive(Debug, Default, Args)]
pub struct PlanWords {
    /// The goal that it is a part of
    #[arg(long, value_name = "GOAL")]
    pub part_of: Option<String>,
    /// The tasks that must be done before it, with a comma between them
    #[arg(long, value_name = "TASKS", value_delimiter = ',')]
    pub after: Vec<String>,
    /// The worst that can happen if it is done wrong
    #[arg(long, value_name = "RISK")]
    pub risk: Option<RiskWord>,
    /// How important it is. Your agents get urgent tasks before high ones
    #[arg(long, value_name = "PRIORITY")]
    pub priority: Option<PriorityWord>,
    /// The day until which it has to be done, such as 2027-01-05, or `none`
    #[arg(long, value_name = "DAY", value_parser = due)]
    pub due: Option<u64>,
    /// How long the work should take, such as 90m, 2h or 1d, or `none`
    #[arg(long, value_name = "TIME", value_parser = expect)]
    pub expect: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PriorityWord {
    Urgent,
    High,
    Medium,
    Low,
    /// Takes the priority away
    None,
}

impl From<PriorityWord> for Priority {
    fn from(word: PriorityWord) -> Self {
        match word {
            PriorityWord::Urgent => Self::Urgent,
            PriorityWord::High => Self::High,
            PriorityWord::Medium => Self::Medium,
            PriorityWord::Low => Self::Low,
            PriorityWord::None => Self::None,
        }
    }
}

fn due(typed: &str) -> Result<u64, String> {
    match typed.trim() {
        "none" => Ok(0),
        day => day_end(day).ok_or_else(|| "write a day such as 2027-01-05, or none".into()),
    }
}

fn expect(typed: &str) -> Result<u64, String> {
    let typed = typed.trim();
    if typed == "none" {
        return Ok(0);
    }
    length_of(typed).ok_or_else(|| "write a time such as 90m, 2h or 1d, or none".into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Place {
    ToDo,
    Later,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AnswerWord {
    /// It is a task now
    Added,
    /// The task that it is about has the new text
    Changed,
    /// Another task has it already
    Joined,
    /// Not wanted
    Refused,
}

/// A text that is left out is asked for.
#[derive(Debug, Subcommand)]
pub enum Tasks {
    /// Show the tasks, with what needs you first
    List(TaskFilter),
    /// Show all about one task, and what you can do with it
    Show {
        /// Such as SHOP-12
        task: String,
    },
    /// Show the way of work of each project: stages, whose turn it is, what is stuck
    Flow {
        /// Only this project, by its key
        #[arg(value_name = "PROJECT")]
        project: Option<String>,
    },
    /// Write a new task
    New {
        /// What somebody can do then, in everyday words
        title: Option<String>,
        #[command(flatten)]
        draft: Draft,
        /// The key of its project, if the room has several
        #[arg(long, value_name = "PROJECT")]
        project: Option<String>,
        /// Nobody begins it until you move it to To do
        #[arg(long)]
        later: bool,
        /// It is a goal: a result that takes several tasks
        #[arg(long)]
        goal: bool,
        /// The agent that gets it at once. Without this the lead decides
        #[arg(long, value_name = "AGENT@MACHINE", conflicts_with_all = ["later", "goal"])]
        to: Option<String>,
        #[command(flatten)]
        plan: PlanWords,
    },
    /// Say what a task belongs to, what comes before it, how important it is, what can go wrong,
    /// or when it is due
    Plan {
        task: String,
        #[command(flatten)]
        plan: PlanWords,
    },
    /// Turn one check on or off for a task or a goal, or let it pass once
    #[command(after_help = CHECK)]
    Check {
        task: String,
        check: CheckWord,
        set: TaskGate,
    },
    /// Write a task again, if it was written in murmur
    Edit {
        task: String,
        title: Option<String>,
        #[command(flatten)]
        draft: Draft,
    },
    /// Let your agents begin a task that somebody else wrote
    Allow { task: String },
    /// Mark a task as done
    Finish { task: String },
    /// Say what is missing. Its agent goes on with it
    GiveBack {
        task: String,
        missing: Option<String>,
    },
    /// Give a task to an agent of its project
    Give {
        task: String,
        /// Leave it out to choose from those that can do it
        #[arg(value_name = "AGENT@MACHINE")]
        agent: Option<String>,
        /// Something to add. The agent gets the task with this message
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
    /// Choose who reviews a task
    Reviewer {
        task: String,
        /// Leave it out to choose from those that can do it
        #[arg(value_name = "AGENT@MACHINE")]
        agent: Option<String>,
    },
    /// Send a task to review that is finished, in the place of its agent
    ToReview {
        task: String,
        /// What is possible now
        result: Option<String>,
        /// How that was checked
        #[arg(long, value_name = "TEXT")]
        checked: Option<String>,
    },
    /// Show what agents propose. The lead answers, or you do
    Proposals {
        /// Also those that have an answer
        #[arg(long, short)]
        all: bool,
    },
    /// Answer a proposal in the place of the lead
    Answer {
        /// The key that `murmur tasks proposals` shows
        proposal: String,
        answer: AnswerWord,
        /// The task that it became, or that it is joined with [default for added: a new one]
        #[arg(value_name = "TASK")]
        task: Option<String>,
        /// What the agent reads. You have to say why if you refuse it
        #[arg(long, value_name = "TEXT")]
        why: Option<String>,
    },
    /// Write something about a task. It changes nothing else
    Comment { task: String, text: Option<String> },
    /// Move a task to To do or to Later, or open it again
    Move {
        task: String,
        to: Place,
        why: Option<String>,
    },
    /// Say what a task waits for. It keeps its state
    Wait { task: String, what: Option<String> },
    /// Take a task back to To do. Its agent stops
    TakeBack { task: String, why: Option<String> },
    /// Say that you do not understand a task. The lead writes it again
    Unclear { task: String, what: Option<String> },
    /// Cancel a task. You can open it again
    Cancel { task: String, why: Option<String> },
    /// Hide that Plane refused a change, once you have read why
    PutAway { task: String },
    /// Look in Plane now
    Refresh,
}
