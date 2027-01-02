//! How strictly murmur checks the work in a project.

use clap::ValueEnum;
use murmur_proto::{Check, GateSet, PaceSet, Preset, WorkPhase};

use super::Switch;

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
  murmur room check SHOP program once    Each task that is open now passes it once

Then the project has your own choice of checks, and no level.";

pub const PROGRAM: &str = "\
Examples:
  murmur room program SHOP \"scripts/check.sh\"
  murmur room program SHOP             Which command it is
  murmur room program SHOP --none      No command

Agents run it with their own permissions, and murmur looks whether it ended well. murmur
never runs it. To set it needs your PIN.";

pub const PACE: &str = "\
Examples:
  murmur room pace                   The phase and the rule of each project
  murmur room pace SHOP test         Agents test what is written, a few at a time
  murmur room pace SHOP write
  murmur room pace SHOP --writers 5 --quiet-above 2 --testers 2 --processor 50
  murmur room pace SHOP --auto off   Only you change the phase
  murmur room pace SHOP --rule off   Agents write and test as they like

murmur tells your agents what they may do now. It cannot stop a command that they run.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PhaseWord {
    /// Agents write. While many do, nobody runs tests
    Write,
    /// Agents test what is written, a few at a time
    Test,
}

/// What is left out stays as it is.
#[derive(Debug, Default, clap::Args)]
pub struct PaceWords {
    /// How many agents write at once at most
    #[arg(long, value_name = "AGENTS")]
    pub writers: Option<u8>,
    /// Nobody runs tests while more agents than this write
    #[arg(long, value_name = "AGENTS")]
    pub quiet_above: Option<u8>,
    /// How many agents test at once in the test phase
    #[arg(long, value_name = "AGENTS")]
    pub testers: Option<u8>,
    /// How much of the processor tests should use, in percent
    #[arg(long, value_name = "PERCENT")]
    pub processor: Option<u8>,
    /// Whether murmur changes the phase by itself
    #[arg(long, value_name = "ON|OFF")]
    pub auto: Option<Switch>,
    /// Without the rule, agents write and test as they like
    #[arg(long, value_name = "ON|OFF")]
    pub rule: Option<Switch>,
}

impl PaceWords {
    pub fn set(&self, phase: Option<PhaseWord>) -> PaceSet {
        let is_on = |switch: Switch| switch == Switch::On;
        PaceSet {
            phase: phase.map(|phase| match phase {
                PhaseWord::Write => WorkPhase::Write,
                PhaseWord::Test => WorkPhase::Test,
            }),
            on: self.rule.map(is_on),
            auto: self.auto.map(is_on),
            writers: self.writers,
            quiet_above: self.quiet_above,
            testers: self.testers,
            processor: self.processor,
        }
    }
}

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

/// For one check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GateWord {
    On,
    Off,
    /// Off until the task is past this check
    Once,
}

/// For one check of one task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TaskGate {
    On,
    Off,
    /// Off until the task is past this check
    Once,
    /// As its project says
    Project,
}

impl TaskGate {
    pub fn set(self) -> Option<GateSet> {
        match self {
            Self::On => Some(GateSet::On),
            Self::Off => Some(GateSet::Off),
            Self::Once => Some(GateSet::Once),
            Self::Project => None,
        }
    }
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
