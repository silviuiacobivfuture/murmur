//! The log of murmur itself.

use clap::{Args, ValueEnum};
use murmur_proto::{LogLevel, LogPart};

pub const LOGS: &str = "\
Examples:
  murmur logs                            The newest from all your machines
  murmur logs --level error --since 1h   What went wrong in the last hour
  murmur logs --machines desk --part files
  murmur logs --text plan.txt            All about one file, on both machines

It needs your murmur password each time. The log has names of files and machines, and
never the text of messages, what you copied, or a password.

Your agents may read it too, and each reading is in the log. `murmur logs --agents off`
ends that on all your machines.";

#[derive(Debug, Args)]
pub struct Logs {
    /// Only these machines of yours [default: all]
    #[arg(long, value_name = "MACHINE", value_delimiter = ',')]
    pub machines: Vec<String>,
    /// Only these parts of murmur
    #[arg(long = "part", value_enum, value_name = "PART", value_delimiter = ',')]
    pub parts: Vec<PartWord>,
    /// This level and worse ones
    #[arg(long, value_enum, default_value_t = LogWord::Info)]
    pub level: LogWord,
    /// Only the last while, such as 30m, 8h or 7d
    #[arg(long, value_name = "TIME", value_parser = super::share::millis)]
    pub since: Option<u64>,
    /// Only records with this in them
    #[arg(long, value_name = "TEXT")]
    pub text: Option<String>,
    /// Let your agents read the log, or not, on all your machines
    #[arg(long, value_enum, value_name = "on|off", exclusive = true)]
    pub agents: Option<OnOff>,
    /// Show at most this many
    #[arg(long, short = 'n', default_value_t = 50, value_name = "COUNT",
          value_parser = clap::value_parser!(u16).range(1..=1000))]
    pub limit: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OnOff {
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LogWord {
    Detail,
    Info,
    Warning,
    Error,
}

impl LogWord {
    pub fn level(self) -> LogLevel {
        match self {
            Self::Detail => LogLevel::Detail,
            Self::Info => LogLevel::Info,
            Self::Warning => LogLevel::Warning,
            Self::Error => LogLevel::Error,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PartWord {
    Murmur,
    Connections,
    Nets,
    Files,
    Clipboard,
    Messages,
    Agents,
    Tasks,
    Rooms,
    Login,
    Screens,
    Notices,
    Update,
    Machine,
}

impl PartWord {
    pub fn part(self) -> LogPart {
        match self {
            Self::Murmur => LogPart::Murmur,
            Self::Connections => LogPart::Connections,
            Self::Nets => LogPart::Nets,
            Self::Files => LogPart::Files,
            Self::Clipboard => LogPart::Clipboard,
            Self::Messages => LogPart::Messages,
            Self::Agents => LogPart::Agents,
            Self::Tasks => LogPart::Tasks,
            Self::Rooms => LogPart::Rooms,
            Self::Login => LogPart::Login,
            Self::Screens => LogPart::Screens,
            Self::Notices => LogPart::Notices,
            Self::Update => LogPart::Update,
            Self::Machine => LogPart::Machine,
        }
    }
}
