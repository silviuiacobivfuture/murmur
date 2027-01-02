//! What a machine counted about itself, so that murmur can choose where a lead starts. Each
//! machine tells it to the other ones of its Human. It only sorts machines: whether anything
//! may start on one is for that machine alone.
//!
//! All of it is in whole numbers, so that each machine comes to the same order.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

const HOUR: u32 = 60;
const DAY: u32 = 24 * HOUR;
pub const WEEK_MINUTES: u32 = 7 * DAY;
pub const MONTH_MINUTES: u32 = 30 * DAY;
/// What is not known yet counts as so much time that was online by half. So a new machine
/// does not win because nothing went wrong there yet.
const UNKNOWN: u32 = 3 * DAY;
/// More than any machine loses or restarts in a month.
const MAX_COUNT: u32 = 100_000;

/// What was counted in the last days. Times are in minutes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Span {
    /// Since murmur counts there, and at most the whole span.
    pub known: u32,
    /// Of that, with murmur on and on the network.
    pub online: u32,
    /// How often the connection was lost.
    pub lost: u32,
    /// How often murmur started again.
    pub restarts: u32,
    /// The longest time without a break.
    pub longest: u32,
}

/// Why no Claude could start there now, although the Human allowed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unready {
    NoClaude,
    NoPlugin,
    NoLogin,
    Limit,
}

impl Unready {
    /// What is so on `machine`, and what to do.
    pub fn words(self, machine: &Label) -> String {
        match self {
            Self::NoClaude => format!(
                "Claude Code was not found on {machine}. Install it there, and murmur starts a \
                 lead."
            ),
            Self::NoPlugin => format!(
                "Claude Code on {machine} does not have the murmur plugin. Run `murmur setup` \
                 there."
            ),
            Self::NoLogin => {
                format!("Claude Code on {machine} is not logged in. Run `claude` there and log in.")
            }
            Self::Limit => format!(
                "The Claude account on {machine} is at its limit. murmur starts a lead when it \
                 works again, or on another machine where you allow it."
            ),
        }
    }
}

/// How a machine did, and how it is now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub week: Span,
    pub month: Span,
    /// The present time without a break, in minutes.
    pub run: u32,
    /// How much is used, in tenths of a percent.
    pub memory: u16,
    pub cpu: u16,
    /// It runs on its battery.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub battery: bool,
    /// Lost packets to the other machines, in tenths of a percent.
    pub loss: u16,
    /// It reaches the others only through a relay.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub relayed: bool,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::facts::readable"
    )]
    pub unready: Option<Unready>,
}

impl Span {
    fn is_sound(&self, most: u32) -> bool {
        self.known <= most
            && self.online <= self.known
            && self.longest <= self.online
            && self.lost <= MAX_COUNT
            && self.restarts <= MAX_COUNT
    }

    /// In tenths of a percent, drawn to the middle as long as little is known.
    fn share(&self) -> i64 {
        let (online, known) = (i64::from(self.online), i64::from(self.known));
        let unknown = i64::from(UNKNOWN);
        (online * 1000 + unknown * 500) / (known + unknown)
    }

    /// A part of `most` for a long time without a break. A week is all that counts.
    fn for_run(run: u32, most: i64) -> i64 {
        i64::from(run.min(WEEK_MINUTES)) * most / i64::from(WEEK_MINUTES)
    }
}

/// So many in a week, by the week and the month. The week counts twice.
fn weekly(week: u32, month: u32) -> i64 {
    (2 * i64::from(week) * 30 + i64::from(month) * 7) / 90
}

impl Record {
    /// Whether these numbers can be true. Ones that cannot count as none.
    pub fn is_sound(&self) -> bool {
        let (week, month) = (&self.week, &self.month);
        week.is_sound(WEEK_MINUTES)
            && month.is_sound(MONTH_MINUTES)
            && week.known <= month.known
            && week.online <= month.online
            && week.lost <= month.lost
            && week.restarts <= month.restarts
            && week.longest <= month.longest
            && [self.memory, self.cpu, self.loss]
                .iter()
                .all(|share| *share <= 1000)
    }

    /// The more, the better for a lead. `is_at_work`: agents of the room are there, and so
    /// its projects.
    pub fn points(&self, is_at_work: bool) -> i64 {
        if !self.is_sound() {
            return Self::default().points(is_at_work) - 1;
        }
        let share = (2 * self.week.share() + self.month.share()) / 3;
        let lost = weekly(self.week.lost, self.month.lost).min(30) * 5;
        let restarts = weekly(self.week.restarts, self.month.restarts).min(20) * 4;
        let runs = Span::for_run(self.month.longest, 50) + Span::for_run(self.run, 50);
        let memory = match self.memory {
            900.. => 150,
            800.. => 50,
            _ => 0,
        };
        let cpu = match self.cpu {
            900.. => 80,
            700.. => 30,
            _ => 0,
        };
        let net = (i64::from(self.loss) * 2).min(150) + if self.relayed { 30 } else { 0 };
        let battery = if self.battery { 200 } else { 0 };
        let work = if is_at_work { 40 } else { 0 };
        share + runs + work - lost - restarts - memory - cpu - net - battery
    }

    /// As in "desk was online 99.8 % of 30 days and lost its connection twice".
    fn words(&self) -> Option<String> {
        let Span {
            known,
            online,
            lost,
            ..
        } = self.month;
        if !self.is_sound() || known < HOUR {
            return None;
        }
        let share = u64::from(online) * 1000 / u64::from(known);
        let share = match share % 10 {
            0 => format!("{} %", share / 10),
            rest => format!("{}.{rest} %", share / 10),
        };
        let time = match known {
            0..120 => "the last hour".into(),
            120..2880 => format!("the last {} hours", known / HOUR),
            _ => format!("{} days", known / DAY),
        };
        let lost = match lost {
            0 => "never lost its connection".into(),
            1 => "lost its connection once".into(),
            2 => "lost its connection twice".into(),
            count => format!("lost its connection {count} times"),
        };
        Some(format!("it was online {share} of {time} and {lost}"))
    }
}

/// Why murmur started the lead on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceWhy {
    /// No other machine that was there could start one.
    Only,
    /// By what the machines counted.
    Best,
}

impl PlaceWhy {
    /// One sentence for screens.
    pub fn words(self, machine: &Label, record: &Record) -> String {
        match (self, record.words()) {
            (Self::Only, _) => format!(
                "It is on {machine}, because no other machine that was on could start a lead."
            ),
            (Self::Best, Some(words)) => format!("It is on {machine}, because {words}."),
            (Self::Best, None) => {
                format!("It is on {machine}, because that fitted best. All machines are new.")
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn span(known: u32, online: u32, lost: u32) -> Span {
        Span {
            known,
            online,
            lost,
            restarts: 0,
            longest: online / 2,
        }
    }

    fn steady(days: u32, permille: u32, lost: u32) -> Record {
        let of = |most: u32| {
            let known = (days * DAY).min(most);
            span(known, known / 1000 * permille, lost)
        };
        Record {
            week: Span {
                lost: lost / 4,
                ..of(WEEK_MINUTES)
            },
            month: of(MONTH_MINUTES),
            run: DAY,
            ..Record::default()
        }
    }

    #[test]
    fn a_new_machine_does_not_win_because_nothing_went_wrong_yet() {
        let old = steady(30, 990, 2);
        let new = steady(1, 1000, 0);
        assert!(old.points(false) > new.points(false));
        // But one that is hardly ever there is worse than an unknown one.
        let rare = steady(30, 200, 2);
        assert!(new.points(false) > rare.points(false));
    }

    #[test]
    fn each_thing_that_hurts_a_lead_counts_against_the_machine() {
        let good = steady(30, 990, 0);
        let all = [
            steady(30, 900, 0),
            steady(30, 990, 40),
            Record {
                battery: true,
                ..good
            },
            Record {
                memory: 950,
                ..good
            },
            Record { cpu: 950, ..good },
            Record { loss: 50, ..good },
            Record {
                relayed: true,
                ..good
            },
            Record {
                week: Span {
                    restarts: 9,
                    ..good.week
                },
                month: Span {
                    restarts: 9,
                    ..good.month
                },
                ..good
            },
        ];
        for worse in all {
            assert!(worse.is_sound(), "{worse:?}");
            assert!(worse.points(false) < good.points(false), "{worse:?}");
        }
        assert!(good.points(true) > good.points(false));
    }

    /// Newer days count more.
    #[test]
    fn a_bad_week_counts_more_than_a_bad_week_long_ago() {
        let good = steady(30, 1000, 0);
        let online = MONTH_MINUTES - WEEK_MINUTES / 2;
        let month = Span {
            online,
            longest: WEEK_MINUTES,
            ..good.month
        };
        let long_ago = Record { month, ..good };
        let now = Record {
            week: span(WEEK_MINUTES, WEEK_MINUTES / 2, 0),
            month,
            ..good
        };
        assert!(long_ago.points(false) > now.points(false));
    }

    #[test]
    fn numbers_that_cannot_be_true_are_worth_less_than_none() {
        let good = steady(30, 990, 0);
        let more = Span {
            online: u32::MAX,
            ..good.month
        };
        let long = Span {
            known: u32::MAX,
            online: u32::MAX,
            longest: u32::MAX,
            ..good.month
        };
        let forged = [
            Record {
                month: more,
                ..good
            },
            Record {
                month: long,
                ..good
            },
            Record { week: long, ..good },
            Record { loss: 1001, ..good },
            Record {
                week: good.month,
                month: good.week,
                ..good
            },
        ];
        for record in forged {
            assert!(!record.is_sound(), "{record:?}");
            assert!(record.points(false) < Record::default().points(false));
        }
    }

    #[test]
    fn the_reason_is_in_plain_words() {
        let desk: Label = "desk".parse().unwrap();
        let record = Record {
            month: Span {
                known: MONTH_MINUTES,
                online: 43_114,
                lost: 2,
                ..Span::default()
            },
            ..Record::default()
        };
        assert_eq!(
            PlaceWhy::Best.words(&desk, &record),
            "It is on desk, because it was online 99.8 % of 30 days and lost its connection twice."
        );
        for why in [PlaceWhy::Only, PlaceWhy::Best] {
            for record in [record, Record::default()] {
                assert!(
                    why.words(&desk, &record)
                        .starts_with("It is on desk, because")
                );
            }
        }
    }

    #[test]
    fn what_a_newer_version_says_does_not_hide_the_rest() {
        let json = r#"{"run":5,"unready":"on_fire","mood":1}"#;
        let record: Record = serde_json::from_str(json).unwrap();
        assert_eq!((record.run, record.unready), (5, None));
    }
}
