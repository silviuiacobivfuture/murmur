//! Who leads next when the lead is gone. murmur does that by itself, so the log says why.
//!
//! The Human's own choice is `Event::Lead`. Whatever murmur does about it names that choice
//! in `after`, and counts only as long as it is the Human's latest one. So machines that
//! were apart agree afterwards, and the Human always wins.

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::EntryId;

/// Of the notes of a lead, in bytes.
pub const MAX_LEAD_NOTES: usize = 4 * 1024;

/// Why the lead cannot lead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeadGone {
    /// Its machine is off, asleep, or on the other side of a network that is split.
    MachineAway,
    /// Its Claude ended.
    Closed,
    /// It is not in the room any more.
    Left,
    /// The Human removed it. Only for screens: in the log and between machines it is
    /// `Left`, since older versions cannot read this.
    Removed,
    /// Claude Code says that the account is at its limit.
    Limit,
    /// Its last turn ended with this error, and no other one came.
    Failed(String),
    /// It works for very long without doing anything that murmur sees.
    Stuck,
}

impl LeadGone {
    /// By what Claude Code calls the error.
    pub fn of_error(kind: &str) -> Self {
        let kind = kind.to_ascii_lowercase();
        let is_limit = ["limit", "billing", "quota", "credit"];
        match is_limit.iter().any(|word| kind.contains(word)) {
            true => Self::Limit,
            false => Self::Failed(kind),
        }
    }

    /// After "because".
    pub fn words(&self, agent: &Address) -> String {
        match self {
            Self::MachineAway => format!("{} cannot be reached", agent.machine),
            Self::Closed => format!("the Claude of {agent} is closed"),
            Self::Left => format!("{agent} is not in the room any more"),
            Self::Removed => format!("you removed {agent}"),
            Self::Limit => format!("the Claude account of {agent} is at its limit"),
            Self::Failed(kind) => format!("{agent} was stopped by an error ({kind})"),
            Self::Stuck => format!("{agent} does nothing more"),
        }
    }
}

/// What murmur does about the lead, written by the machine where it happens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum LeadStep {
    /// An agent of this machine leads now.
    Takes {
        agent: Label,
        /// The Human's latest choice, or the first lead of the room.
        after: EntryId,
        /// The choice that was in force until now.
        replaces: EntryId,
        why: LeadGone,
        /// murmur started it for this.
        started: bool,
    },
    /// The lead is here and has another name.
    Renamed {
        agent: Label,
        after: EntryId,
        replaces: EntryId,
    },
    /// This machine is about to start a Claude in place of the lead of `replaces`. The first
    /// one counts, so that only one starts.
    Starts { replaces: EntryId, why: LeadGone },
    /// The Human removed the lead of this choice from the room, so it does not lead again
    /// by itself. Versions before 0.9 do not know this, and then it is only gone.
    Removed { replaces: EntryId },
}

/// Who leads after the lead that the Human removes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NextLead {
    Agent(Address),
    /// Nobody for now: murmur neither asks nor chooses one.
    Nobody,
}

/// What a lead knows that the next one needs. The latest ones of each agent count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeadNotes {
    pub agent: Label,
    pub text: String,
}

/// Notes as they are shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownNotes {
    pub by: Address,
    /// In Unix milliseconds.
    pub at: u64,
    pub text: String,
}

/// Why the present one leads, if murmur chose it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeadChange {
    /// In Unix milliseconds.
    pub at: u64,
    /// Who led until then, by the last known name.
    pub before: Address,
    pub why: LeadGone,
    /// murmur started it for this.
    pub started: bool,
    /// All of it in one or two sentences.
    pub words: String,
}

impl LeadChange {
    pub fn new(at: u64, now: &Address, before: Address, why: LeadGone, started: bool) -> Self {
        let how = match started {
            true => "murmur started it as the new lead",
            false => "It took over as the lead",
        };
        let words = format!("{now} leads. {how}, because {}.", why.words(&before));
        Self {
            at,
            before,
            why,
            started,
            words,
        }
    }
}

/// Why nobody could take over. Each one has what the Human can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeadLack {
    /// Nothing can start without one.
    NoPin,
    /// No machine that is on allows that Claudes start there.
    NotAllowed,
    /// One started, or should have, and it did not become the lead. Another one would cost
    /// again, so the Human decides.
    StartFailed(Label),
    /// So many were started within an hour.
    TooMany(usize),
    /// Other agents run, and all of them are in the middle of something.
    Busy,
    /// No other agent runs, or all of them are stopped by an error.
    NoAgent,
}

impl LeadLack {
    pub fn words(&self) -> String {
        match self {
            Self::NoPin => "The room has no PIN, so murmur may start no Claude. Set a PIN in the \
                            settings, or with `murmur pin set`."
                .into(),
            Self::NotAllowed => {
                "No machine that is on lets murmur start a Claude. Allow it in the \
                                 settings of a machine, or with `murmur agents allow-start on`."
                    .into()
            }
            Self::StartFailed(machine) => format!(
                "A new lead did not start on {machine}. Look there, and then start one yourself."
            ),
            Self::TooMany(count) => format!(
                "murmur started {count} leads within one hour, so it waits. Look why they stop, \
                 or start one yourself."
            ),
            Self::Busy => "All other agents are busy. The first one that is free leads.".into(),
            Self::NoAgent => {
                "No other agent of yours can lead now. Start a new lead here, or with \
                 `murmur lead --start`."
                    .into()
            }
        }
    }

    /// The same about the router, which is in no room.
    pub fn of_router(&self) -> String {
        match self {
            Self::NoPin | Self::NotAllowed => Self::NotAllowed.words(),
            Self::StartFailed(machine) => {
                format!("It did not start on {machine}. Look there, and turn the router on again.")
            }
            Self::TooMany(count) => {
                format!("murmur started {count} within one hour, so it waits. Look why they stop.")
            }
            Self::Busy => "The others are busy.".into(),
            // There is never another one that could do it.
            Self::NoAgent => String::new(),
        }
    }
}
