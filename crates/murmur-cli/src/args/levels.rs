//! How strictly murmur checks the work in a project.

use clap::ValueEnum;
use murmur_proto::{Check, Preset};

pub const LEVEL: &str = "\
Examples:
  murmur room level                  The level and the checks of each project
  murmur room level SHOP strict
  murmur room level SHOP off         Agents work freely, without tasks

To check less needs your PIN. To check more needs nothing.";

pub const CHECK: &str = "\
Examples:
  murmur room check SHOP review off
  murmur room check SHOP you-finish on

Then the project has your own choice of checks, and no level.";

pub const PROGRAM: &str = "\
Examples:
  murmur room program SHOP \"scripts/check.sh\"
  murmur room program SHOP             Which command it is
  murmur room program SHOP --none      No command

Agents run it with their own permissions, and murmur looks whether it ended well. murmur
never runs it. To set it needs your PIN.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LevelWord {
    /// Agents work freely, and murmur moves no task
    Off,
    /// Another agent looks at each result
    Light,
    /// The reviewer tries each point and says what it saw
    Normal,
    /// You allow and finish each task
    Strict,
}

impl LevelWord {
    pub fn preset(self) -> Preset {
        match self {
            Self::Off => Preset::Off,
            Self::Light => Preset::Light,
            Self::Normal => Preset::Normal,
            Self::Strict => Preset::Strict,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CheckWord {
    /// A task says why and "done when" before it begins
    Ready,
    /// A task waits for those that come before it
    Order,
    /// Another agent reviews each task
    Review,
    /// The reviewer says what it tried, for each point
    Proof,
    /// The program that checks the project has to pass
    Program,
    /// Risky work needs your yes first
    Careful,
    /// You finish every task
    YouFinish,
    /// Agents that say nothing are reminded, and stuck work is shown
    Reminders,
}

impl CheckWord {
    pub fn check(self) -> Check {
        match self {
            Self::Ready => Check::Ready,
            Self::Order => Check::Order,
            Self::Review => Check::Review,
            Self::Proof => Check::Proof,
            Self::Program => Check::Program,
            Self::Careful => Check::Careful,
            Self::YouFinish => Check::YouFinish,
            Self::Reminders => Check::Reminders,
        }
    }
}

/// When the Human sees who gets a message before it is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AskFirst {
    /// Before every message
    Always,
    /// Only if murmur is not sure
    Unsure,
}
