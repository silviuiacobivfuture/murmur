//! What clients ask the daemon about sounds, and what they show.

use murmur_core::{Label, Sound};
use serde::{Deserialize, Serialize};

use super::{Silence, SoundChange, SoundKind, SoundSettings};
use crate::Failure;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum SoundAsk {
    Show,
    /// For all machines of the Human.
    Set {
        change: SoundChange,
    },
    /// Of this machine, from 0 to 100.
    Volume {
        volume: u8,
    },
    /// Plays one on this machine now, whatever the settings say.
    Test {
        #[serde(default)]
        sound: Option<Sound>,
    },
    /// By the desktop part, which can tell when somebody used this machine. The daemon
    /// answers `SoundReply::Measure` each time that it wants to know.
    Desk,
    /// Its answer, in milliseconds since the last key or movement. `None`: the system
    /// does not say.
    Used {
        ago: Option<u64>,
    },
    /// A window or page of murmur is in front, or no longer.
    Here {
        /// Chosen by the page, so that two in one browser differ. Empty for the window.
        #[serde(default)]
        place: String,
        /// What the Human calls the device.
        #[serde(default)]
        name: String,
        front: bool,
        /// Milliseconds since somebody touched it.
        ago: u64,
        /// It can play a sound. A browser wants one touch first.
        #[serde(default)]
        ready: bool,
    },
    /// By a page that was told to play.
    Played {
        id: u64,
        done: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "sounds", rename_all = "snake_case")]
pub enum SoundReply {
    State(Box<SoundState>),
    Measure,
}

/// Where the next sound plays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundPlace {
    pub machine: Label,
    /// The device, if it is a page that this machine serves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    pub why: SoundWhy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundWhy {
    /// The Human chose this machine.
    Chosen,
    /// The Human used it last.
    Used,
    /// Nobody used any of them just now, and it is the main machine.
    Main,
    /// Neither, but none of the others can play.
    Left,
    /// It cannot play, and asks only so that another one does.
    Mute,
}

impl SoundWhy {
    pub fn about(self) -> &'static str {
        match self {
            Self::Chosen => "you chose it",
            Self::Used => "you used it last",
            Self::Main => "it is your main machine, and you used none in the last 5 minutes",
            Self::Left => "no better one can play now",
            Self::Mute => "it cannot play",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundMachine {
    pub name: Label,
    #[serde(default)]
    pub is_this: bool,
    pub online: bool,
    /// `None`: it did not say, for example because its murmur is too old.
    #[serde(default)]
    pub volume: Option<u8>,
    /// Milliseconds since somebody used it, if the system can tell.
    #[serde(default)]
    pub used: Option<u64>,
    /// Why it cannot play.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<Failure>,
    /// What plays the sounds there.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub player: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastSound {
    /// In Unix milliseconds.
    pub at: u64,
    pub kind: SoundKind,
    pub machine: Label,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundState {
    pub settings: SoundSettings,
    /// The name of `settings.machine`.
    #[serde(default)]
    pub chosen: Option<Label>,
    #[serde(default)]
    pub silence: Option<Silence>,
    /// `None`: no machine can play now.
    #[serde(default)]
    pub plays: Option<SoundPlace>,
    /// This one first.
    pub machines: Vec<SoundMachine>,
    #[serde(default)]
    pub last: Option<LastSound>,
}
