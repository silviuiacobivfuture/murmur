//! Limits of agents, and rules that end by themselves.

use clap::{Args, Subcommand};
use murmur_proto::{Ends, LimitKind, WorkLimits, read_length};

pub const LIMITS: &str = "\
Examples:
  murmur limit                                 What is set, and who waits at a limit
  murmur limit set --agents 3 --minutes 60     For this room
  murmur limit set api@laptop --subagents 5
  murmur limit set --all-rooms --five-hours 80 --week 90
  murmur limit set api@laptop --minutes off    No limit for it, whatever the room says
  murmur limit set api@laptop --minutes usual  As the room says
  murmur limit go-on api@laptop                Once. The limit stays

At a limit nothing is ended. The agent stops after its turn, and its messages wait.
What you write always arrives. Only you can set limits, never an agent.";

/// A number, or a word for none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Most {
    Number(u32),
    Off,
    Usual,
}

fn most(typed: &str) -> Result<Most, String> {
    match typed.trim().to_ascii_lowercase().as_str() {
        "off" => Ok(Most::Off),
        "usual" => Ok(Most::Usual),
        number => match number.parse() {
            Ok(number) if number > 0 => Ok(Most::Number(number)),
            _ => Err("write a number from 1, off for no limit, or usual".into()),
        },
    }
}

/// What is left out stays as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Args)]
pub struct LimitWords {
    /// How many agents work at once
    #[arg(long, value_name = "NUMBER", value_parser = most)]
    pub agents: Option<Most>,
    /// How many minutes an agent works without a word from you
    #[arg(long, value_name = "MINUTES", value_parser = most)]
    pub minutes: Option<Most>,
    /// How many subagents an agent starts without a word from you
    #[arg(long, value_name = "NUMBER", value_parser = most)]
    pub subagents: Option<Most>,
    /// How much of your Claude plan may be used in its window of 5 hours
    #[arg(long, value_name = "PERCENT", value_parser = most)]
    pub five_hours: Option<Most>,
    /// The same for its window of a week
    #[arg(long, value_name = "PERCENT", value_parser = most)]
    pub week: Option<Most>,
}

impl LimitWords {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn on(&self, mut limits: WorkLimits) -> WorkLimits {
        for (kind, most) in [
            (LimitKind::AtOnce, self.agents),
            (LimitKind::Minutes, self.minutes),
            (LimitKind::Starts, self.subagents),
            (LimitKind::FiveHour, self.five_hours),
            (LimitKind::Week, self.week),
        ] {
            match most {
                Some(Most::Number(number)) => limits.set(kind, Some(number)),
                Some(Most::Off) => limits.set(kind, Some(0)),
                Some(Most::Usual) => limits.set(kind, None),
                None => {}
            }
        }
        limits
    }
}

/// For whom. Without one of these it is the room.
#[derive(Debug, Default, Args)]
pub struct LimitPlace {
    /// One agent, instead of each agent of the room
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: Option<String>,
    /// Each agent of all your rooms
    #[arg(long, conflicts_with = "agent")]
    pub all_rooms: bool,
}

#[derive(Debug, Subcommand)]
pub enum Limits {
    /// Show the limits, and who waits at one
    List,
    /// Set a limit for the room, one agent or all rooms
    #[command(after_help = LIMITS)]
    Set {
        #[command(flatten)]
        place: LimitPlace,
        #[command(flatten)]
        words: LimitWords,
    },
    /// Take away all limits that are set for the room, one agent or all rooms
    Clear {
        #[command(flatten)]
        place: LimitPlace,
    },
    /// Let an agent go on once that stopped at a limit
    GoOn {
        #[arg(value_name = "AGENT@MACHINE")]
        agent: String,
    },
}

/// When a policy ends by itself. Without one of these it stays.
#[derive(Debug, Clone, Default, Args)]
pub struct End {
    /// It ends after this time, such as 90m, 2h or 3d
    #[arg(long = "for", value_name = "TIME", value_parser = length, conflicts_with_all = ["until", "until_task"])]
    pub after: Option<u32>,
    /// It ends at this time here, such as 18:30 or "2027-01-05 18:30"
    #[arg(long, value_name = "TIME", conflicts_with = "until_task")]
    pub until: Option<String>,
    /// It ends when this task is done, such as SHOP-7
    #[arg(long, value_name = "TASK")]
    pub until_task: Option<String>,
}

fn length(typed: &str) -> Result<u32, String> {
    read_length(typed).ok_or_else(|| "write a time such as 90m, 2h or 3d".into())
}

impl End {
    /// `moment` reads a time of this computer.
    pub fn ends<E>(&self, moment: impl FnOnce(&str) -> Result<u64, E>) -> Result<Option<Ends>, E> {
        Ok(match self {
            Self {
                after: Some(minutes),
                ..
            } => Some(Ends::After { minutes: *minutes }),
            Self {
                until: Some(typed), ..
            } => Some(Ends::At { at: moment(typed)? }),
            Self {
                until_task: Some(key),
                ..
            } => Some(Ends::Task {
                key: key.trim().to_ascii_uppercase(),
                id: None,
            }),
            _ => None,
        })
    }
}
