//! How much of Claude's subscription is used. It belongs to the account with which a Claude
//! is logged in, so all agents of that account show the same.

use std::collections::BTreeMap;

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::{ContextUse, PlanWindow, Status, UsedFacts, facts, room::is_false};

/// The windows that are shown, with their names.
pub const PLAN_WINDOWS: [(&str, &str); 2] = [("five_hour", "5 hours"), ("seven_day", "7 days")];
/// Said near each of these values.
pub const PLAN_NOTE: &str = "This is the use of your whole Claude account, and not only of this \
     agent.";
/// From here on it is nearly full, in percent.
pub const NEARLY: u32 = 80;
/// An older value says little. In milliseconds.
pub const OLD_PLAN: u64 = 60 * 60 * 1000;

/// How a Claude is logged in, without who it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    /// With a subscription.
    Plan,
    /// It pays for each use.
    Key,
    /// Through the cloud of somebody else, such as Bedrock.
    Cloud,
    Nobody,
    #[default]
    #[serde(other)]
    Unknown,
}

impl AccountKind {
    /// In the words of Claude Code.
    pub fn from_claude(word: &str) -> Self {
        match word {
            "claude.ai" | "oauth-token" => Self::Plan,
            "console" | "api-key" => Self::Key,
            "bedrock" | "vertex" | "foundry" => Self::Cloud,
            "none" => Self::Nobody,
            _ => Self::Unknown,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Self::Plan => "A Claude account",
            Self::Key => "An API key, which pays for each use",
            Self::Cloud => "A cloud provider, which pays for each use",
            Self::Nobody => "Nobody is logged in",
            Self::Unknown => "Claude Code does not say it",
        }
    }

    /// It has no 5 hours and no 7 days.
    pub fn has_no_plan(self) -> bool {
        matches!(self, Self::Key | Self::Cloud | Self::Nobody)
    }
}

/// By murmur's module in a Claude. What is not known is left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountTold {
    /// As Claude Code calls it.
    pub kind: String,
    /// The ID of the account. It stays on this machine.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// When Claude answered last, in Unix milliseconds. The windows are from then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answered: Option<u64>,
}

/// What one Claude knows about the subscription.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanUse {
    #[serde(deserialize_with = "facts::readable")]
    pub kind: AccountKind,
    /// The same for each Claude with this account. It says nothing about the account.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mark: String,
    /// Empty until the first answer of Claude.
    pub windows: Vec<PlanWindow>,
    /// When Claude said it, in Unix milliseconds.
    pub at: u64,
}

/// How full something is. Each has a colour and a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    Free,
    Nearly,
    Full,
}

impl Fill {
    pub fn of(percent: u32) -> Self {
        match percent {
            0..NEARLY => Self::Free,
            NEARLY..100 => Self::Nearly,
            _ => Self::Full,
        }
    }

    /// Nothing to say while there is space.
    pub fn word(self) -> Option<&'static str> {
        match self {
            Self::Free => None,
            Self::Nearly => Some("nearly full"),
            Self::Full => Some("full"),
        }
    }
}

/// One window as screens show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowNow {
    Used {
        percent: u32,
        resets: Option<u64>,
    },
    /// It ended, and Claude did not answer since.
    Over,
    Unknown,
}

impl WindowNow {
    /// Such as "82 percent, nearly full. It begins again at 14:30."
    pub fn words(self, time: impl Fn(u64) -> String) -> String {
        match self {
            Self::Used { percent, resets } => {
                let fill = Fill::of(percent).word();
                let fill = fill.map_or_else(String::new, |word| format!(", {word}"));
                let again = resets.map(|at| format!(" It begins again at {}.", time(at)));
                format!("{percent} percent{fill}.{}", again.unwrap_or_default())
            }
            Self::Over => {
                "A new window began. Not known until the next answer of Claude.".to_owned()
            }
            Self::Unknown => NO_WINDOW.to_owned(),
        }
    }
}

/// Claude said how full another one is, and nothing about this one.
pub const NO_WINDOW: &str = "Claude said nothing about it with its last answer.";

/// Said with a value that is old.
pub const OLD_PLAN_NOTE: &str = "This is an old value. It changes with the next answer of Claude.";

/// Why there is no number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoPlan {
    /// Claude did not answer yet.
    Waits,
    /// An API key or a cloud provider.
    NoPlan,
    NobodyIn,
    /// The module of murmur does not run in this Claude.
    TooOld,
    /// Its machine is not there, and nothing is known from before.
    Away,
}

impl NoPlan {
    pub fn words(self) -> &'static str {
        match self {
            Self::Waits => "Not known until the next answer of Claude.",
            Self::NoPlan => "This agent uses an API key or a cloud provider, so it has no plan.",
            Self::NobodyIn => "Nobody is logged in to Claude there. Type /login in its terminal.",
            Self::Away => "Its machine is away, and murmur knows no value from before.",
            Self::TooOld => {
                "The Claude of this agent does not tell murmur. Run `claude update` on that \
                 machine, then restart the agent."
            }
        }
    }

    /// For a place with no space.
    pub fn short(self) -> &'static str {
        match self {
            Self::Waits => "not known yet",
            Self::NoPlan => "no plan",
            Self::NobodyIn => "no login",
            Self::TooOld => "not told",
            Self::Away => "away",
        }
    }
}

impl PlanUse {
    pub fn window(&self, kind: &str, now: u64) -> WindowNow {
        let Some(found) = self.windows.iter().find(|one| one.kind == kind) else {
            return WindowNow::Unknown;
        };
        match found.resets {
            Some(resets) if resets <= now => WindowNow::Over,
            resets => WindowNow::Used {
                percent: found.percent,
                resets,
            },
        }
    }

    pub fn is_old(&self, now: u64) -> bool {
        now.saturating_sub(self.at) >= OLD_PLAN
    }

    pub fn missing(&self) -> Option<NoPlan> {
        match self.kind {
            AccountKind::Nobody => Some(NoPlan::NobodyIn),
            kind if kind.has_no_plan() => Some(NoPlan::NoPlan),
            _ if self.windows.is_empty() => Some(NoPlan::Waits),
            _ => None,
        }
    }
}

/// What there is to show for an agent: the newest that any Claude of the same account said.
/// `speaks`: the module of murmur runs or ran in it.
pub fn plan_of<'a>(
    agent: &Address,
    speaks: bool,
    machines: impl IntoIterator<Item = (&'a Label, &'a UsedFacts)>,
) -> Result<PlanUse, NoPlan> {
    let all: BTreeMap<&Label, &UsedFacts> = machines.into_iter().collect();
    let own = all.get(&agent.machine);
    let Some(own) = own.and_then(|facts| facts.plans.get(&agent.agent)) else {
        return Err(if speaks {
            NoPlan::Waits
        } else {
            NoPlan::TooOld
        });
    };
    let others = all.values().flat_map(|facts| facts.plans.values());
    let same = others.filter(|one| !one.mark.is_empty() && one.mark == own.mark);
    let known = same.chain([own]).filter(|one| !one.windows.is_empty());
    let newest = known.max_by_key(|one| one.at).unwrap_or(own);
    newest.missing().map_or_else(|| Ok(newest.clone()), Err)
}

impl Status {
    /// For one of the Human's own agents, see `plan_of`.
    pub fn plan_of(&self, agent: &Address) -> Result<PlanUse, NoPlan> {
        let own = self.machines.iter().filter(|one| !one.is_foreign);
        let facts = |machine: &Label| {
            let found = self.machines.iter().find(|one| one.name == *machine);
            found.and_then(|one| one.facts.as_ref())
        };
        let Some(here) = facts(&agent.machine) else {
            return Err(NoPlan::Away);
        };
        let used = own.filter_map(|one| Some((&one.name, one.facts.as_ref()?.used.as_ref()?)));
        plan_of(agent, here.tunes.contains_key(&agent.agent), used)
    }

    /// How full the context of an agent is, as its machine said it last.
    pub fn context_of(&self, agent: &Address) -> Option<&ContextUse> {
        let machine = self.machines.iter().find(|one| one.name == agent.machine);
        let used = machine?.facts.as_ref()?.used.as_ref()?;
        let found = used.context.get(&agent.agent);
        found.filter(|context| context.is_known())
    }
}

/// For `AgentState`: where the agent runs and with what.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentAbout {
    pub folder: String,
    /// Of Claude Code. Empty if it did not say so.
    pub version: String,
    #[serde(deserialize_with = "facts::readable")]
    pub account: AccountKind,
    /// The names of its MCP servers, with how each of them stands.
    pub servers: Vec<(String, crate::McpState)>,
    /// The Claude said which servers it has.
    #[serde(skip_serializing_if = "is_false")]
    pub knows_servers: bool,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const HOUR: u64 = 60 * 60 * 1000;

    fn said(mark: &str, at: u64, percent: u32) -> PlanUse {
        PlanUse {
            kind: AccountKind::Plan,
            mark: mark.into(),
            windows: vec![PlanWindow {
                kind: "five_hour".into(),
                percent,
                resets: Some(5 * HOUR),
            }],
            at,
        }
    }

    fn facts(plans: &[(&str, PlanUse)]) -> UsedFacts {
        let plans = plans
            .iter()
            .map(|(name, one)| (name.parse().unwrap(), one.clone()));
        UsedFacts {
            plans: plans.collect(),
            ..UsedFacts::default()
        }
    }

    #[test]
    fn agents_of_one_account_show_the_newest_value() {
        let (desk, laptop) = ("desk".parse().unwrap(), "laptop".parse().unwrap());
        let here = facts(&[("api", said("a", 1, 10)), ("web", said("b", 9, 90))]);
        let there = facts(&[("docs", said("a", 5, 30))]);
        let of = |agent: &str| {
            plan_of(
                &agent.parse().unwrap(),
                true,
                [(&desk, &here), (&laptop, &there)],
            )
        };
        assert_eq!(of("api@desk"), Ok(said("a", 5, 30)));
        assert_eq!(of("web@desk"), Ok(said("b", 9, 90)));
        assert_eq!(of("new@desk"), Err(NoPlan::Waits));
    }

    /// Without an ID nobody knows whether two accounts are the same.
    #[test]
    fn accounts_without_a_mark_are_not_mixed() {
        let desk = "desk".parse().unwrap();
        let here = facts(&[("api", said("", 1, 10)), ("web", said("", 9, 90))]);
        let found = plan_of(&"api@desk".parse().unwrap(), true, [(&desk, &here)]);
        assert_eq!(found, Ok(said("", 1, 10)));
    }

    #[test]
    fn each_missing_value_has_its_reason() {
        let desk = "desk".parse().unwrap();
        let of = |kind, speaks| {
            let one = PlanUse {
                kind,
                ..PlanUse::default()
            };
            let here = facts(&[("api", one)]);
            plan_of(&"api@desk".parse().unwrap(), speaks, [(&desk, &here)])
        };
        assert_eq!(of(AccountKind::Key, true), Err(NoPlan::NoPlan));
        assert_eq!(of(AccountKind::Nobody, true), Err(NoPlan::NobodyIn));
        assert_eq!(of(AccountKind::Plan, true), Err(NoPlan::Waits));
        let nothing = plan_of(&"api@desk".parse().unwrap(), false, []);
        assert_eq!(nothing, Err(NoPlan::TooOld));
    }

    #[test]
    fn a_window_that_ended_has_no_number() {
        let one = said("a", 0, 99);
        let used = WindowNow::Used {
            percent: 99,
            resets: Some(5 * HOUR),
        };
        assert_eq!(one.window("five_hour", HOUR), used);
        assert_eq!(one.window("five_hour", 5 * HOUR), WindowNow::Over);
        let other = one.window("seven_day", HOUR);
        assert_eq!(other, WindowNow::Unknown);
        assert_eq!(other.words(|_| String::new()), NO_WINDOW);
        assert!(one.is_old(HOUR) && !one.is_old(HOUR - 1));
    }

    #[test]
    fn nearly_full_has_a_word_and_not_only_a_colour() {
        let words: Vec<_> = [0, 79, 80, 99, 100, 130]
            .map(|one| Fill::of(one).word())
            .into();
        let (nearly, full) = (Some("nearly full"), Some("full"));
        assert_eq!(words, [None, None, nearly, nearly, full, full]);
    }
}
