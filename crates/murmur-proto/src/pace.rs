//! When agents write and when they test, for one project of Plane. The Human chooses the
//! rule. murmur tells agents what they may do now, and cannot hold their commands back.

use murmur_core::Address;
use serde::{Deserialize, Serialize};

use crate::room::is_false;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkPhase {
    /// Agents write. While many do, nobody runs tests.
    #[default]
    Write,
    /// What is written is tested, by few agents at a time.
    Test,
}

impl WorkPhase {
    pub fn word(self) -> &'static str {
        match self {
            Self::Write => "Write",
            Self::Test => "Test",
        }
    }

    /// What it means, in one sentence.
    pub fn about(self) -> &'static str {
        match self {
            Self::Write => "Agents write. While many work, nobody runs tests.",
            Self::Test => "Agents test what is written, a few at a time. No new task begins.",
        }
    }
}

/// How many agents do what at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PaceRule {
    /// Without it agents write and test as they like.
    pub on: bool,
    /// murmur changes the phase by itself.
    pub auto: bool,
    /// So many write at once at most. The next task waits.
    pub writers: u8,
    /// While more than this many work, nobody runs tests in the phase Write.
    pub quiet_above: u8,
    /// So many test at once at most, in the phase Test.
    pub testers: u8,
    /// How much of the processor all tests together should use, in percent. Agents hear
    /// it. murmur cannot enforce it.
    pub processor: u8,
}

impl Default for PaceRule {
    fn default() -> Self {
        Self {
            on: true,
            auto: true,
            writers: 5,
            quiet_above: 2,
            testers: 2,
            processor: 50,
        }
    }
}

/// Of each number of agents.
pub const MAX_AT_ONCE: u8 = 50;

impl PaceRule {
    /// Why it cannot be like this.
    pub fn problem(&self) -> Option<String> {
        let counts = [self.writers, self.testers];
        if counts
            .iter()
            .any(|count| !(1..=MAX_AT_ONCE).contains(count))
        {
            return Some(format!(
                "a number of agents has to be from 1 to {MAX_AT_ONCE}"
            ));
        }
        if self.quiet_above > MAX_AT_ONCE {
            return Some(format!(
                "a number of agents has to be {MAX_AT_ONCE} at most"
            ));
        }
        (!(5..=100).contains(&self.processor))
            .then(|| "the part of the processor has to be from 5 to 100 percent".into())
    }

    /// All of it, in one or two sentences.
    pub fn words(&self) -> String {
        if !self.on {
            return "Agents write and test as they like.".into();
        }
        let agents = |count: u8| match count {
            1 => "1 agent".to_owned(),
            _ => format!("{count} agents"),
        };
        let next = match self.auto {
            true => "murmur changes the phase by itself.",
            false => "Only you change the phase.",
        };
        format!(
            "Up to {} write at once. While more than {} write, nobody runs tests. In the test phase \
             up to {} test at once, with {} percent of the processor. {next}",
            agents(self.writers),
            self.quiet_above,
            agents(self.testers),
            self.processor
        )
    }

    /// What one agent should use while it tests, in percent.
    pub fn share(&self) -> u8 {
        (self.processor / self.testers.max(1)).max(1)
    }
}

/// What the Human changes. What is left out stays as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PaceSet {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<WorkPhase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writers: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quiet_above: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub testers: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub processor: Option<u8>,
}

impl PaceSet {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The rule with these changes.
    #[must_use]
    pub fn on(&self, rule: PaceRule) -> PaceRule {
        PaceRule {
            on: self.on.unwrap_or(rule.on),
            auto: self.auto.unwrap_or(rule.auto),
            writers: self.writers.unwrap_or(rule.writers),
            quiet_above: self.quiet_above.unwrap_or(rule.quiet_above),
            testers: self.testers.unwrap_or(rule.testers),
            processor: self.processor.unwrap_or(rule.processor),
        }
    }
}

/// What one agent may do about tests now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MayTest {
    /// Nothing is set here.
    Free,
    /// Few agents work, so tests disturb nobody.
    Yes,
    /// It is one of those that test now.
    Turn,
    /// Too many write.
    Quiet,
    /// Others test first.
    NotYet,
}

impl MayTest {
    pub fn is_yes(self) -> bool {
        matches!(self, Self::Free | Self::Yes | Self::Turn)
    }
}

/// How a project stands now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPace {
    /// Such as SHOP.
    pub project: String,
    pub phase: WorkPhase,
    pub rule: PaceRule,
    /// When the phase began, in Unix milliseconds. 0 before the first change.
    #[serde(default)]
    pub since: u64,
    /// murmur began it, and not the Human.
    #[serde(default, skip_serializing_if = "is_false")]
    pub by_murmur: bool,
    /// Who works on something that is not written yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub writing: Vec<Address>,
    /// The tasks in work that are written and not tested, the longest waiting first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub written: Vec<String>,
    /// Who may run tests now, in the phase Test.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turns: Vec<Address>,
}

impl ProjectPace {
    pub fn may_test(&self, agent: &Address) -> MayTest {
        match self.phase {
            _ if !self.rule.on => MayTest::Free,
            WorkPhase::Write if self.writing.len() > usize::from(self.rule.quiet_above) => {
                MayTest::Quiet
            }
            WorkPhase::Write => MayTest::Yes,
            WorkPhase::Test if self.turns.contains(agent) => MayTest::Turn,
            WorkPhase::Test => MayTest::NotYet,
        }
    }

    /// What goes on, for the Human, in one or two sentences.
    pub fn now(&self) -> String {
        let count = |count: usize, one: &str, more: &str| match count {
            1 => format!("1 {one}"),
            _ => format!("{count} {more}"),
        };
        let written = count(self.written.len(), "task is", "tasks are");
        let writing = count(self.writing.len(), "agent writes", "agents write");
        match self.phase {
            _ if !self.rule.on => "Agents write and test as they like.".into(),
            WorkPhase::Write if self.writing.len() > usize::from(self.rule.quiet_above) => {
                format!("{writing}, so nobody runs tests. {written} written and not tested.")
            }
            WorkPhase::Write => {
                format!("{writing}, so agents may run tests. {written} written and not tested.")
            }
            WorkPhase::Test => {
                let who: Vec<_> = self.turns.iter().map(ToString::to_string).collect();
                let who = match who.is_empty() {
                    true => "Nobody tests now".to_owned(),
                    false => format!("It is the turn of {}", who.join(" and ")),
                };
                format!("{who}. {written} written and not tested.")
            }
        }
    }
}

/// Answers `TaskAsk::Pace`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paces {
    /// By key. Those without checks are not in it.
    pub projects: Vec<ProjectPace>,
    /// How busy the processor of this machine was in the last minute, in tenths of a
    /// percent. `None` right after a start.
    #[serde(default)]
    pub load: Option<u16>,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn agent(name: &str) -> Address {
        format!("{name}@desk").parse().unwrap()
    }

    #[test]
    fn nobody_tests_while_more_than_two_write() {
        let mut pace = ProjectPace {
            writing: vec![agent("a"), agent("b")],
            ..ProjectPace::default()
        };
        assert_eq!(pace.may_test(&agent("a")), MayTest::Yes);
        pace.writing.push(agent("c"));
        assert_eq!(pace.may_test(&agent("a")), MayTest::Quiet);
        assert!(
            pace.now()
                .starts_with("3 agents write, so nobody runs tests.")
        );
        pace.rule.on = false;
        assert_eq!(pace.may_test(&agent("a")), MayTest::Free);
    }

    #[test]
    fn in_the_test_phase_only_those_whose_turn_it_is_test() {
        let pace = ProjectPace {
            phase: WorkPhase::Test,
            turns: vec![agent("a")],
            ..ProjectPace::default()
        };
        assert_eq!(pace.may_test(&agent("a")), MayTest::Turn);
        assert_eq!(pace.may_test(&agent("b")), MayTest::NotYet);
    }

    #[test]
    fn a_rule_has_limits() {
        let rule = PaceRule::default();
        assert_eq!((rule.problem(), rule.share()), (None, 25));
        for set in [
            PaceSet {
                writers: Some(0),
                ..PaceSet::default()
            },
            PaceSet {
                testers: Some(0),
                ..PaceSet::default()
            },
            PaceSet {
                processor: Some(101),
                ..PaceSet::default()
            },
            PaceSet {
                processor: Some(0),
                ..PaceSet::default()
            },
            PaceSet {
                quiet_above: Some(200),
                ..PaceSet::default()
            },
        ] {
            assert!(set.on(rule).problem().is_some(), "{set:?}");
        }
    }
}
