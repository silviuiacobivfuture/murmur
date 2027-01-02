//! Rules that end by themselves. Then what was set before counts again.

use murmur_core::{Address, Label, MachineId, Policy};
use serde::{Deserialize, Serialize};

use crate::{AgentRef, ApprovalOf, EndProblem, EntryId, LimitRefused, TaskId};

const MINUTE: u64 = 60_000;
/// The longest that a rule with an end can count.
pub const MAX_RULE_MILLIS: u64 = 366 * 24 * 60 * MINUTE;
/// The Human hears of the end this long before.
pub const RULE_SOON_MILLIS: u64 = 10 * MINUTE;
/// And afterwards for this long.
pub const RULE_ENDED_MILLIS: u64 = 24 * 60 * MINUTE;

/// When a rule ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Ends {
    /// So many minutes after the yes.
    After { minutes: u32 },
    /// In Unix milliseconds.
    At { at: u64 },
    /// When a task is done, or cancelled.
    Task {
        /// Such as SHOP-7. For display.
        key: String,
        /// The daemon fills it in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<TaskId>,
    },
}

impl Ends {
    /// The moment of the end, for a yes at that time. `None` for a task.
    pub fn moment(&self, yes: u64) -> Option<u64> {
        match self {
            Self::After { minutes } => Some(yes.saturating_add(u64::from(*minutes) * MINUTE)),
            Self::At { at } => Some(*at),
            Self::Task { .. } => None,
        }
    }

    /// Whether a yes at that time makes sense.
    pub fn check(&self, yes: u64) -> Result<(), LimitRefused> {
        match self.moment(yes) {
            Some(at) if at <= yes => Err(LimitRefused::End(EndProblem::Past)),
            Some(at) if at - yes > MAX_RULE_MILLIS => Err(LimitRefused::End(EndProblem::TooFar)),
            _ => Ok(()),
        }
    }

    /// Such as "ends after 2 hours". `date` writes a time as the screen does.
    pub fn words(&self, date: impl FnOnce(u64) -> String) -> String {
        match self {
            Self::After { minutes } => format!("ends {} after your yes", length(*minutes)),
            Self::At { at } => format!("ends {}", date(*at)),
            Self::Task { key, .. } => format!("ends when {key} is done"),
        }
    }
}

/// Such as "90 minutes", "2 hours" or "3 days".
pub fn length(minutes: u32) -> String {
    let (count, unit) = match minutes {
        m if m >= 1440 && m % 1440 == 0 => (m / 1440, "day"),
        m if m >= 60 && m % 60 == 0 => (m / 60, "hour"),
        m => (m, "minute"),
    };
    let many = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{many}")
}

/// Reads what people type: `90m`, `2h`, `3d`, `2w`.
pub fn read_length(typed: &str) -> Option<u32> {
    let typed = typed.trim();
    let (at, unit) = typed.char_indices().last()?;
    let each = match unit {
        'm' => 1,
        'h' => 60,
        'd' => 1_440,
        'w' => 10_080,
        _ => return None,
    };
    let count: u32 = typed[..at].trim().parse().ok()?;
    count.checked_mul(each).filter(|minutes| *minutes > 0)
}

/// A rule that counts now and ends by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimedRule<A = AgentRef, M = MachineId> {
    /// The request that the Human allowed.
    pub id: EntryId,
    pub of: ApprovalOf<A, M>,
    pub policy: Policy,
    pub ends: Ends,
    /// When it began, in Unix milliseconds.
    pub since: u64,
    /// The moment of its end, if that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
}

pub type NamedRule = TimedRule<Address, Label>;

impl<A, M> TimedRule<A, M> {
    /// Whether the Human should hear of the end now. Not for one that is short anyway.
    pub fn is_soon(&self, now: u64) -> bool {
        self.at.is_some_and(|at| {
            at.saturating_sub(self.since) > 2 * RULE_SOON_MILLIS
                && now < at
                && at - now <= RULE_SOON_MILLIS
        })
    }
}

impl NamedRule {
    /// What it lets happen, in one sentence.
    pub fn what(&self) -> String {
        rule_words(&self.of, self.policy)
    }
}

pub fn rule_words(of: &ApprovalOf<Address, Label>, policy: Policy) -> String {
    let whom = match of {
        ApprovalOf::Agent(agent) => format!("for {agent}"),
        ApprovalOf::Machine(machine) => format!("for the agents on {machine}"),
        ApprovalOf::Room => "between the agents of the room".into(),
    };
    match policy {
        Policy::Auto => format!("Messages {whom} arrive at once, without a question to you."),
        Policy::Ask => format!("Messages {whom} wait for your yes."),
        Policy::Inbox => format!("Messages {whom} arrive with the next turn."),
        Policy::Block => format!("Messages {whom} are refused."),
    }
}

/// That a rule ends soon or ended, for the inbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleNotice {
    pub rule: NamedRule,
    /// When it ended, in Unix milliseconds. `None`: soon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_ends_after_a_time_that_comes() {
        let after = Ends::After { minutes: 90 };
        assert_eq!(after.moment(1_000), Some(1_000 + 90 * MINUTE));
        assert_eq!(after.check(1_000), Ok(()));
        for (ends, problem) in [
            (Ends::After { minutes: 0 }, EndProblem::Past),
            (Ends::At { at: 5 }, EndProblem::Past),
            (Ends::At { at: 10 }, EndProblem::Past),
            (Ends::After { minutes: u32::MAX }, EndProblem::TooFar),
            (Ends::At { at: u64::MAX }, EndProblem::TooFar),
        ] {
            assert_eq!(ends.check(10), Err(LimitRefused::End(problem)), "{ends:?}");
        }
    }

    #[test]
    fn times_are_read_as_people_type_them() {
        for (typed, minutes) in [("90m", 90), ("2h", 120), ("3d", 4_320), (" 1w ", 10_080)] {
            assert_eq!(read_length(typed), Some(minutes), "{typed}");
        }
        for typed in [
            "",
            "h",
            "2",
            "0h",
            "-1h",
            "2y",
            "99999999999d",
            "4000000000w",
            "2é",
        ] {
            assert_eq!(read_length(typed), None, "{typed}");
        }
        for (minutes, words) in [
            (1, "1 minute"),
            (90, "90 minutes"),
            (60, "1 hour"),
            (2_880, "2 days"),
        ] {
            assert_eq!(length(minutes), words);
        }
    }

    #[test]
    fn the_human_hears_of_the_end_shortly_before_it() {
        let mut rule = TimedRule::<AgentRef, MachineId> {
            id: EntryId {
                author: MachineId([1; 32]),
                sequence: 1,
            },
            of: ApprovalOf::Room,
            policy: Policy::Auto,
            ends: Ends::After { minutes: 60 },
            since: 0,
            at: Some(60 * MINUTE),
        };
        assert!(!rule.is_soon(49 * MINUTE));
        assert!(rule.is_soon(50 * MINUTE) && rule.is_soon(59 * MINUTE));
        assert!(!rule.is_soon(60 * MINUTE));
        // One of a quarter of an hour would tell it almost at once.
        rule.at = Some(15 * MINUTE);
        assert!(!rule.is_soon(10 * MINUTE));
    }
}
