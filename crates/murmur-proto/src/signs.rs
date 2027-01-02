//! How the machines of a Human are, who reaches whom, and why one is gone. They tell each
//! other, so that the others know it when one dies.

use murmur_core::{Label, MachineId};
use serde::{Deserialize, Serialize};

use crate::{LogLevel, room::is_false};

/// A short look at a machine. Shares are in tenths of a percent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Signs {
    /// Unix milliseconds, by its own clock.
    pub at: u64,
    pub cpu: u16,
    pub memory: u16,
    pub swap: u16,
    /// Of the fullest disk.
    pub disk: u16,
    /// Tenths of a degree, of the hottest part, and whether that is over its limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heat: Option<i32>,
    #[serde(skip_serializing_if = "is_false")]
    pub too_hot: bool,
    /// In percent, only while the machine uses it up.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery: Option<u8>,
    /// Seconds since the computer started.
    pub uptime: u64,
    /// Bytes that murmur itself uses.
    pub own_memory: u64,
}

impl Signs {
    /// Something is near its limit, so the next look is soon.
    pub fn is_tight(&self) -> bool {
        self.is_memory_full() || self.is_disk_full() || self.too_hot || self.is_battery_empty()
    }

    pub fn is_memory_full(&self) -> bool {
        self.memory >= 950
    }

    pub fn is_disk_full(&self) -> bool {
        self.disk >= 985
    }

    pub fn is_battery_empty(&self) -> bool {
        self.battery.is_some_and(|left| left <= 5)
    }
}

/// How one machine reaches another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reached {
    /// By its key in the group of the own machines.
    pub machine: MachineId,
    pub reached: bool,
    /// There and back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub micros: Option<u64>,
    /// Lost packets, in tenths of a percent.
    #[serde(default)]
    pub loss: u16,
    /// `false`: through a relay of Tailscale. `None`: not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct: Option<bool>,
    /// Since when it is so, in Unix milliseconds. 0 if it was never otherwise.
    #[serde(default)]
    pub since: u64,
    /// The code of what failed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code: String,
}

/// What a machine tells the others every now and then.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SignsTold {
    pub signs: Signs,
    pub reaches: Vec<Reached>,
}

/// One row of who reaches whom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReachRow {
    pub machine: Label,
    /// When it said this, by the clock here. `None` if it said nothing since this murmur
    /// started.
    pub at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signs: Option<Signs>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<ReachCell>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReachCell {
    pub to: Label,
    pub how: Reached,
}

/// Why a machine is gone. It is never more certain than the facts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gone {
    /// It said that the computer shuts down.
    SwitchedOff,
    /// It said that murmur stops.
    Stopped,
    /// This machine reaches no other one.
    HereOffline,
    /// These still reach it.
    OnlyHere {
        others: Vec<Label>,
    },
    /// Tailscale still sees the computer.
    NoMurmur,
    /// So many starts without a stop in the last hour.
    Crashes {
        times: u32,
    },
    MemoryFull,
    DiskFull,
    TooHot,
    BatteryEmpty,
    /// These went at the same moment.
    Together {
        others: Vec<Label>,
    },
    /// Nothing unusual was seen.
    Unknown,
    /// It belongs to somebody else, who alone sees more.
    Theirs,
}

/// Answers why a machine is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhyGone {
    pub machine: Label,
    /// `None`: it is there.
    pub gone: Option<Gone>,
    /// Since when, in Unix milliseconds. 0 if it was not here since murmur started.
    pub since: u64,
    pub what: String,
    pub means: String,
    pub next: String,
    /// What was seen, one sentence each.
    pub facts: Vec<String>,
}

/// The signs of one minute, or the worst of several.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SignsPoint {
    /// By the clock of the machine that answers.
    pub at: u64,
    pub cpu: u16,
    pub memory: u16,
    pub disk: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heat: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery: Option<u8>,
}

/// A time without signs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignsGap {
    pub from: u64,
    pub until: u64,
    /// The machine was away. Else nobody knows, for example because murmur did not run here.
    pub away: bool,
}

/// One machine, for the screen of the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineLook {
    pub machine: Label,
    /// How good that is: `Info` is well.
    pub level: LogLevel,
    /// How it is now. If it is away, the most likely cause.
    pub says: String,
    /// Since when it is away. 0 if it was never here since murmur started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<u64>,
    /// Only for one that is away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<WhyGone>,
    /// The last signs, and when they came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signs: Option<Signs>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<SignsPoint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<SignsGap>,
    /// Whom it reaches, as it said at `at`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<ReachCell>,
    /// That says nothing about now.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_old: bool,
}

/// One sentence about where the cause is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookNote {
    pub level: LogLevel,
    pub title: String,
    pub text: String,
    /// 0 if nobody knows.
    #[serde(default)]
    pub since: u64,
}

/// Answers `LogAsk::Look`. This machine is the first one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLook {
    /// The time that `points` are about.
    pub from: u64,
    pub until: u64,
    pub machines: Vec<MachineLook>,
    pub notes: Vec<LookNote>,
}
