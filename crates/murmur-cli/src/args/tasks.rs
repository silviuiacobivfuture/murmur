//! Tasks, and what the Human can do with them.

use clap::{Args, Subcommand, ValueEnum};
use murmur_proto::TaskState;

pub const TASKS: &str = "\
Examples:
  murmur tasks                              What needs you first, then the rest
  murmur tasks list --team shop --state review
  murmur tasks show SHOP-12
  murmur tasks new \"Customers can pay by card\" --team shop
  murmur tasks finish SHOP-12
  murmur tasks give-back SHOP-12 \"The receipt is missing\"

What changes a task is yours to do: by hand in a terminal, in the window, or on the
page. Agents have tools of their own for their part.";

#[derive(Debug, Default, Args)]
pub struct TaskFilter {
    /// Only those of this team
    #[arg(long, value_name = "TEAM")]
    pub team: Option<String>,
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
pub enum Place {
    ToDo,
    Later,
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
    /// Write a new task
    New {
        /// What somebody can do then, in everyday words
        title: Option<String>,
        #[command(flatten)]
        draft: Draft,
        /// The team that does it, if several work with tasks
        #[arg(long, value_name = "TEAM")]
        team: Option<String>,
        /// The key of its project, if the team has several
        #[arg(long, value_name = "PROJECT")]
        project: Option<String>,
        /// Nobody begins it until you move it to To do
        #[arg(long)]
        later: bool,
    },
    /// Write a task again
    Edit {
        task: String,
        title: Option<String>,
        #[command(flatten)]
        draft: Draft,
    },
    /// Let your agents begin a task that somebody else wrote
    Allow { task: String },
    /// Mark a task as done
    #[command(alias = "accept")]
    Finish { task: String },
    /// Say what is missing. Its agent goes on with it
    GiveBack {
        task: String,
        missing: Option<String>,
    },
    /// Give a task to an agent of its team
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
