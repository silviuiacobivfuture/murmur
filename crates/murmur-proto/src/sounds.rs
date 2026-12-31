//! Which sounds murmur makes, and on which one of the Human's machines.
//!
//! The settings are the same on all of them, and only the volume belongs to one. They are
//! JSON between machines, so that later versions can add to them.

mod between;
mod shown;

use std::{collections::BTreeMap, fmt};

use murmur_core::{Label, MachineId, Sound};
use serde::{Deserialize, Serialize};

pub use self::{
    between::{PeerSounds, PeerSoundsReply, SoundCall, SoundRank},
    shown::{LastSound, SoundAsk, SoundMachine, SoundPlace, SoundReply, SoundState, SoundWhy},
};

/// A dialog of Claude Code is told only after this time. At first the Human may be
/// sitting in front of it.
pub const DIALOG_MILLIS: u64 = 10_000;
/// Whoever used something within this time is there.
pub const ACTIVE_MILLIS: u64 = 5 * 60 * 1000;
/// A page says at least this often that it is in front. It is forgotten after twice that.
pub const IN_FRONT_MILLIS: u64 = 45_000;
/// Of a new machine.
pub const USUAL_VOLUME: u8 = 60;

/// What a sound is about. The most urgent comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    /// An agent waits for the Human.
    Needs,
    /// The same, for another Human.
    People,
    Trouble,
    Answers,
    Machines,
    Done,
    Files,
}

impl SoundKind {
    pub const ALL: [Self; 7] = [
        Self::Needs,
        Self::People,
        Self::Trouble,
        Self::Answers,
        Self::Machines,
        Self::Done,
        Self::Files,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Needs => "needs",
            Self::People => "people",
            Self::Trouble => "trouble",
            Self::Answers => "answers",
            Self::Machines => "machines",
            Self::Done => "done",
            Self::Files => "files",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Needs => "An agent needs you",
            Self::People => "Another person needs you",
            Self::Trouble => "Something went wrong",
            Self::Answers => "An agent answered you",
            Self::Machines => "A machine is away or needs care",
            Self::Done => "Work is done",
            Self::Files => "A file arrived, or there is a new version",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Needs => {
                "Messages that need your yes, questions, permissions, changes and tasks."
            }
            Self::People => "Messages, wishes and questions of other people in your rooms.",
            Self::Trouble => "An agent or a task stopped, the lead is away, or a file failed.",
            Self::Answers => "The answer to a message that you wrote.",
            Self::Machines => "One of your machines went offline, or its disk is almost full.",
            Self::Done => "An agent ended its turn, or a task is finished.",
            Self::Files => "Files and pastes for this machine, and new versions of murmur.",
        }
    }

    /// What blocks an agent calls, and what can wait does so quietly or not at all.
    pub fn usual(self) -> Option<Sound> {
        match self {
            Self::Needs | Self::People => Some(Sound::Call),
            Self::Trouble => Some(Sound::Problem),
            Self::Answers => Some(Sound::Message),
            Self::Machines => Some(Sound::Soft),
            Self::Done | Self::Files => None,
        }
    }

    /// If the Human turns it on and says no more.
    pub fn fitting(self) -> Sound {
        self.usual().unwrap_or(match self {
            Self::Done => Sound::Done,
            _ => Sound::Soft,
        })
    }
}

impl fmt::Display for SoundKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// In minutes after midnight, by the clock of the machine that would play. It can go
/// over midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuietHours {
    pub from: u16,
    pub to: u16,
}

pub const DAY_MINUTES: u16 = 24 * 60;

impl QuietHours {
    pub fn cover(self, minute: u16) -> bool {
        match self.from <= self.to {
            true => (self.from..self.to).contains(&minute),
            false => minute >= self.from || minute < self.to,
        }
    }

    /// Reads "22:00-07:00". `None` if it is not that, or no time at all.
    pub fn parse(text: &str) -> Option<Self> {
        let (from, to) = text.split_once('-')?;
        let time = |text: &str| {
            let (hour, minute) = text.trim().split_once(':').unwrap_or((text.trim(), "0"));
            let read = |text: &str, below: u16| {
                let is_plain = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
                let value = text.parse::<u16>().ok();
                value.filter(|value| is_plain && *value < below)
            };
            Some(read(hour, 24)? * 60 + read(minute, 60)?)
        };
        let hours = Self {
            from: time(from)?,
            to: time(to)?,
        };
        (hours.from != hours.to).then_some(hours)
    }
}

impl fmt::Display for QuietHours {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { from, to } = self;
        let (a, b, c, d) = (from / 60, from % 60, to / 60, to % 60);
        write!(f, "{a:02}:{b:02}-{c:02}:{d:02}")
    }
}

/// The same on all machines of the Human.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundSettings {
    pub on: bool,
    /// Only what the Human changed. `None` is off.
    #[serde(deserialize_with = "known_kinds")]
    pub chosen: BTreeMap<SoundKind, Option<Sound>>,
    pub quiet: Option<QuietHours>,
    /// No sound while murmur is in front where the Human is.
    pub not_in_front: bool,
    /// In Unix milliseconds. 0 is no pause.
    pub paused_until: u64,
    /// Its key in the group of the Human's machines. `None`: where the Human is.
    pub machine: Option<MachineId>,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            on: true,
            chosen: BTreeMap::new(),
            quiet: None,
            not_in_front: false,
            paused_until: 0,
            machine: None,
        }
    }
}

/// Leaves out what only a later version knows.
fn known_kinds<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> Result<BTreeMap<SoundKind, Option<Sound>>, D::Error> {
    let all = BTreeMap::<String, serde_json::Value>::deserialize(from)?.into_iter();
    let read = |(kind, sound): (String, serde_json::Value)| {
        let sound = serde_json::from_value(sound).ok()?;
        Some((SoundKind::from_name(&kind)?, sound))
    };
    Ok(all.filter_map(read).collect())
}

/// Why there is no sound now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Silence {
    Off,
    /// The Human paused them.
    Paused,
    QuietHours,
    /// murmur is in front.
    InFront,
}

impl Silence {
    pub fn about(self) -> &'static str {
        match self {
            Self::Off => "Sounds are off.",
            Self::Paused => "Sounds are paused.",
            Self::QuietHours => "It is quiet time now.",
            Self::InFront => "murmur is in front of you.",
        }
    }
}

/// When a pause "until tomorrow" is over: at the next 8 in the morning that is more than
/// 4 hours away. So it does the same shortly before midnight and shortly after it.
pub fn tomorrow(now: u64, minute: u16) -> u64 {
    const EIGHT: u16 = 8 * 60;
    let away = (EIGHT + DAY_MINUTES - minute % DAY_MINUTES) % DAY_MINUTES;
    let away = match away <= 4 * 60 {
        true => away + DAY_MINUTES,
        false => away,
    };
    now - now % 60_000 + u64::from(away) * 60_000
}

impl SoundSettings {
    pub fn of(&self, kind: SoundKind) -> Option<Sound> {
        self.chosen.get(&kind).copied().unwrap_or(kind.usual())
    }

    /// `now` in Unix milliseconds, and `minute` of the day where it would play.
    pub fn silence(&self, now: u64, minute: u16) -> Option<Silence> {
        if !self.on {
            return Some(Silence::Off);
        }
        if now < self.paused_until {
            return Some(Silence::Paused);
        }
        let is_quiet = self.quiet.is_some_and(|quiet| quiet.cover(minute));
        is_quiet.then_some(Silence::QuietHours)
    }

    pub fn change(&mut self, change: SoundChange) {
        match change {
            SoundChange::On { on } => self.on = on,
            SoundChange::Kind { kind, sound } => {
                match sound == kind.usual() {
                    true => self.chosen.remove(&kind),
                    false => self.chosen.insert(kind, sound),
                };
            }
            SoundChange::Quiet { hours } => self.quiet = hours,
            SoundChange::NotInFront { on } => self.not_in_front = on,
            SoundChange::Pause { until } => self.paused_until = until,
            // Only the daemon knows the keys behind the names.
            SoundChange::Machine { .. } => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "set", rename_all = "snake_case")]
pub enum SoundChange {
    On {
        on: bool,
    },
    Kind {
        kind: SoundKind,
        sound: Option<Sound>,
    },
    Quiet {
        hours: Option<QuietHours>,
    },
    NotInFront {
        on: bool,
    },
    /// In Unix milliseconds. 0 ends a pause.
    Pause {
        until: u64,
    },
    /// `None`: where the Human is.
    Machine {
        machine: Option<Label>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_hours_can_go_over_midnight() {
        let night = QuietHours::parse("22:00-07:30").unwrap();
        assert_eq!(night.to_string(), "22:00-07:30");
        for (minute, is_quiet) in [
            (1319, false),
            (1320, true),
            (0, true),
            (449, true),
            (450, false),
        ] {
            assert_eq!(night.cover(minute), is_quiet, "{minute}");
        }
        let noon = QuietHours::parse("12-13").unwrap();
        assert!(noon.cover(12 * 60) && !noon.cover(13 * 60) && !noon.cover(0));
        for wrong in [
            "",
            "22:00",
            "24:00-07:00",
            "22:60-07:00",
            "7-7",
            "+7-8",
            "a-b",
            "7:-8",
        ] {
            assert_eq!(QuietHours::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn what_a_later_version_added_costs_only_itself() {
        let said = r#"{"on":true,"chosen":{"needs":null,"weather":"thunder","done":"harp",
            "files":"soft"},"dance":1}"#;
        let settings: SoundSettings = serde_json::from_str(said).unwrap();
        assert_eq!(settings.of(SoundKind::Needs), None);
        assert_eq!(settings.of(SoundKind::Files), Some(Sound::Soft));
        assert_eq!(settings.of(SoundKind::Done), SoundKind::Done.usual());
    }

    #[test]
    fn only_what_differs_from_the_usual_is_kept() {
        let mut settings = SoundSettings::default();
        let set = |kind, sound| SoundChange::Kind { kind, sound };
        settings.change(set(SoundKind::Needs, None));
        assert_eq!(settings.of(SoundKind::Needs), None);
        settings.change(set(SoundKind::Needs, Some(Sound::Call)));
        assert_eq!(settings, SoundSettings::default());
    }

    #[test]
    fn each_kind_can_be_off_and_changes_no_other() {
        for kind in SoundKind::ALL {
            let mut settings = SoundSettings::default();
            settings.change(SoundChange::Kind { kind, sound: None });
            for other in SoundKind::ALL {
                let expected = other.usual().filter(|_| other != kind);
                assert_eq!(settings.of(other), expected, "{kind:?} {other:?}");
            }
        }
    }

    #[test]
    fn off_comes_before_a_pause_and_that_before_the_night() {
        let mut settings = SoundSettings {
            quiet: QuietHours::parse("22-7"),
            paused_until: 100,
            ..SoundSettings::default()
        };
        assert_eq!(settings.silence(99, 0), Some(Silence::Paused));
        assert_eq!(settings.silence(100, 0), Some(Silence::QuietHours));
        assert_eq!(settings.silence(100, 720), None);
        settings.on = false;
        assert_eq!(settings.silence(99, 0), Some(Silence::Off));
    }

    #[test]
    fn a_pause_until_tomorrow_lasts_over_the_night() {
        let hours = |hour: u16| tomorrow(0, hour * 60) / 3_600_000;
        assert_eq!([hours(9), hours(23), hours(1)], [23, 9, 7]);
        assert_eq!([hours(5), hours(7), hours(8)], [27, 25, 24]);
    }
}
