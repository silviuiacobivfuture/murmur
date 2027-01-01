//! What the machines of the Human tell each other, so that one of them plays.

use murmur_core::MachineId;
use serde::{Deserialize, Serialize};

use super::{LastSound, NewsKind, SoundKind, SoundMachine, SoundWhy};

/// How good a place is for the next sound. The lowest is the best. Two machines compare
/// the same two values, so they always agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SoundRank {
    pub why: SoundWhy,
    /// Milliseconds since somebody used it, as its own machine counts them. So no two
    /// clocks are ever compared.
    pub used: u64,
    pub machine: MachineId,
}

/// Something that wants a sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundCall {
    /// The same on every machine that hears of it.
    pub key: u64,
    pub kind: SoundKind,
    /// Its exact type. Without it, its group counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub news: Option<NewsKind>,
    /// It is from a time when this machine was off or asleep.
    #[serde(default)]
    pub late: bool,
    /// It has no number of its own, so the same key can mean something new later.
    #[serde(default)]
    pub again: bool,
}

/// From machine to machine in the group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerSounds {
    /// "May I play these?"
    May {
        rank: SoundRank,
        calls: Vec<SoundCall>,
        /// Machines that gave way to this one, or that it refused.
        #[serde(default)]
        instead: Vec<MachineId>,
    },
    /// They are done, with a sound or without one.
    Done {
        calls: Vec<SoundCall>,
        #[serde(default)]
        last: Option<LastSound>,
    },
    /// The machine could not play these after all.
    Failed { calls: Vec<SoundCall> },
    /// For `murmur sounds`.
    Show,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
// These are sent at once and never stored in bulk, so their size is no concern.
#[allow(clippy::large_enum_variant)]
pub enum PeerSoundsReply {
    Yes,
    /// "I am the better one, and I play them."
    Mine,
    /// This one has my yes already.
    Given(MachineId),
    /// There was a sound for all of these, or just now for something as urgent.
    Done,
    Shown {
        machine: SoundMachine,
        #[serde(default)]
        rank: Option<(SoundRank, Option<String>)>,
        #[serde(default)]
        last: Option<LastSound>,
    },
    Noted,
}
