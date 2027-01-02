//! What the Human limits: how much agents do without them. Off until somebody sets one, and
//! then nothing is ended: an agent stops after its present turn.

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::{AgentRef, EntryId, LimitRefused, facts, room::is_false};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitKind {
    /// Agents that work at the same time.
    AtOnce,
    /// Minutes of work without a word of the Human.
    Minutes,
    /// Subagents since the last word of the Human. Agents cannot start agents in murmur.
    Starts,
    /// Percent of the plan in the window of five hours, as Claude Code says.
    FiveHour,
    /// The same in the window of a week.
    Week,
}

impl LimitKind {
    pub const ALL: [Self; 5] = [
        Self::AtOnce,
        Self::Minutes,
        Self::Starts,
        Self::FiveHour,
        Self::Week,
    ];

    /// As commands name it.
    pub fn word(self) -> &'static str {
        match self {
            Self::AtOnce => "agents",
            Self::Minutes => "minutes",
            Self::Starts => "subagents",
            Self::FiveHour => "five-hours",
            Self::Week => "week",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.word() == word)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::AtOnce => "Agents that work at once",
            Self::Minutes => "Minutes without a word from you",
            Self::Starts => "Subagents without a word from you",
            Self::FiveHour => "Claude usage in 5 hours, in percent",
            Self::Week => "Claude usage in a week, in percent",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::AtOnce => {
                "A message for one more agent waits until another one ends its turn. What you \
                 write always arrives."
            }
            Self::Minutes => {
                "Only the time in which the agent works counts. A message from you starts it again."
            }
            Self::Starts => {
                "How many subagents one agent may start. A message from you starts the count again."
            }
            Self::FiveHour => {
                "The agent stops when so much of your plan is used. Claude Code reports the number."
            }
            Self::Week => "The same for the limit of a week.",
        }
    }

    /// The largest number that makes sense.
    pub fn most(self) -> u32 {
        match self {
            Self::AtOnce => 100,
            Self::Minutes => 7 * 24 * 60,
            Self::Starts => 1_000,
            Self::FiveHour | Self::Week => 100,
        }
    }

    pub fn is_usage(self) -> bool {
        matches!(self, Self::FiveHour | Self::Week)
    }

    /// Such as "60 minutes of work".
    pub fn amount(self, count: u32) -> String {
        let many = if count == 1 { "" } else { "s" };
        match self {
            Self::AtOnce => format!("{count} agent{many} at work"),
            Self::Minutes => format!("{count} minute{many} of work"),
            Self::Starts => format!("{count} subagent{many}"),
            Self::FiveHour => format!("{count} percent of the usage in 5 hours"),
            Self::Week => format!("{count} percent of the usage in a week"),
        }
    }
}

/// For whom a limit counts. The first of these that says something counts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum LimitOf<A = AgentRef> {
    Agent(A),
    Room,
    /// Every room of the Human.
    All,
}

impl<A> LimitOf<A> {
    pub fn map<B, E>(self, agent: impl FnOnce(A) -> Result<B, E>) -> Result<LimitOf<B>, E> {
        Ok(match self {
            Self::Agent(one) => LimitOf::Agent(agent(one)?),
            Self::Room => LimitOf::Room,
            Self::All => LimitOf::All,
        })
    }
}

impl LimitOf<Address> {
    pub fn words(&self) -> String {
        match self {
            Self::Agent(agent) => agent.to_string(),
            Self::Room => "each agent of this room".into(),
            Self::All => "each agent of all rooms".into(),
        }
    }
}

/// The limits at one place. `None` leaves it to the next place, and 0 is "no limit", also if
/// the next place has one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WorkLimits {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_once: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starts: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub five_hour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub week: Option<u32>,
}

impl WorkLimits {
    pub fn get(&self, kind: LimitKind) -> Option<u32> {
        match kind {
            LimitKind::AtOnce => self.at_once,
            LimitKind::Minutes => self.minutes,
            LimitKind::Starts => self.starts,
            LimitKind::FiveHour => self.five_hour,
            LimitKind::Week => self.week,
        }
    }

    pub fn set(&mut self, kind: LimitKind, most: Option<u32>) {
        let field = match kind {
            LimitKind::AtOnce => &mut self.at_once,
            LimitKind::Minutes => &mut self.minutes,
            LimitKind::Starts => &mut self.starts,
            LimitKind::FiveHour => &mut self.five_hour,
            LimitKind::Week => &mut self.week,
        };
        *field = most;
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Why it cannot be like this, for a place that is one agent or not.
    pub fn check(&self, for_agent: bool) -> Result<(), LimitRefused> {
        if for_agent && self.at_once.is_some() {
            return Err(LimitRefused::OfOneAgent);
        }
        for kind in LimitKind::ALL {
            if self.get(kind).is_some_and(|most| most > kind.most()) {
                return Err(LimitRefused::Number(kind));
            }
        }
        Ok(())
    }

    /// One line for each that is set.
    pub fn lines(&self) -> Vec<String> {
        let set = LimitKind::ALL.into_iter();
        let set = set.filter_map(|kind| Some((kind, self.get(kind)?)));
        set.map(|(kind, most)| match most {
            0 => format!("{}: no limit", kind.title()),
            _ => format!("{}: {most}", kind.title()),
        })
        .collect()
    }
}

/// What is set at one place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitRow {
    pub of: LimitOf<Address>,
    pub limits: WorkLimits,
}

/// A limit that counts for an agent, and where it is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counting<A = AgentRef> {
    pub kind: LimitKind,
    pub most: u32,
    pub of: LimitOf<A>,
}

/// What counts for one agent, from the place that is nearest to it. Not the number of agents
/// at work, which is counted for a room and for all rooms.
pub fn counting<A: Clone + PartialEq>(
    places: &[(LimitOf<A>, WorkLimits)],
    agent: &A,
) -> Vec<Counting<A>> {
    let order = [LimitOf::Agent(agent.clone()), LimitOf::Room, LimitOf::All];
    let of_kind = |kind: LimitKind| {
        order.iter().find_map(|of| {
            let (_, limits) = places.iter().find(|(place, _)| place == of)?;
            limits.get(kind).map(|most| (of, most))
        })
    };
    let kinds = LimitKind::ALL.into_iter();
    kinds
        .filter(|kind| *kind != LimitKind::AtOnce)
        .filter_map(|kind| {
            let (of, most) = of_kind(kind).filter(|(_, most)| *most > 0)?;
            Some(Counting {
                kind,
                most,
                of: of.clone(),
            })
        })
        .collect()
}

/// An agent that stopped, or stops after its present turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtLimit {
    pub agent: Label,
    pub limit: LimitKind,
    /// The limit.
    pub most: u32,
    pub used: u32,
    /// In Unix milliseconds, by the clock of its machine. A yes to go on names it.
    pub since: u64,
    /// When Claude's own window ends, and this with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    /// Its turn still goes on.
    #[serde(default, skip_serializing_if = "is_false")]
    pub works: bool,
    /// Messages that wait for it.
    #[serde(default)]
    pub waits: u32,
}

impl AtLimit {
    /// What happened, in one sentence.
    pub fn what(&self, agent: &str) -> String {
        match self.limit {
            LimitKind::AtOnce => format!(
                "{agent} waits for a free place. {} work now, and the limit is {}.",
                self.used, self.most
            ),
            kind if self.works => format!(
                "{agent} stops after this turn. It reached its limit of {}.",
                kind.amount(self.most)
            ),
            kind => format!(
                "{agent} stopped. It reached its limit of {}.",
                kind.amount(self.most)
            ),
        }
    }

    /// What goes on by itself, and what to do.
    pub fn next(&self) -> &'static str {
        match self.limit {
            LimitKind::AtOnce => {
                "It goes on by itself when another agent ends its turn. Or let it go on now."
            }
            LimitKind::Minutes | LimitKind::Starts => {
                "Nothing was ended. Messages for it wait. Write to it, let it go on once, or \
                 change the limit."
            }
            LimitKind::FiveHour | LimitKind::Week => {
                "Nothing was ended. It goes on by itself when Claude begins a new window. Or let \
                 it go on now."
            }
        }
    }

    /// What "Go on once" does.
    pub fn once(&self) -> &'static str {
        match self.limit {
            LimitKind::AtOnce => "It works for one turn, also if that is one agent too many.",
            LimitKind::Minutes | LimitKind::Starts => "The count begins again from zero.",
            LimitKind::FiveHour | LimitKind::Week => {
                "This limit does not count for it until the window ends."
            }
        }
    }
}

/// `AtLimit` for the inbox, with the full name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitNotice {
    pub agent: Address,
    pub reached: AtLimit,
    /// It leads the room, so the others wait for it too.
    #[serde(default, skip_serializing_if = "is_false")]
    pub leads: bool,
}

/// One window of the plan, as Claude Code said it last.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanWindow {
    /// `five_hour` or `seven_day`.
    pub kind: String,
    /// Without what comes after the point.
    pub percent: u32,
    /// In Unix milliseconds.
    pub resets: Option<u64>,
}

/// How much an agent did since the last word of the Human.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LimitUse {
    pub minutes: u32,
    pub starts: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub five_hour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub week: Option<u32>,
}

impl LimitUse {
    /// `None` if nobody can know it.
    pub fn of(&self, kind: LimitKind) -> Option<u32> {
        match kind {
            LimitKind::AtOnce => None,
            LimitKind::Minutes => Some(self.minutes),
            LimitKind::Starts => Some(self.starts),
            LimitKind::FiveHour => self.five_hour,
            LimitKind::Week => self.week,
        }
    }
}

/// What a machine says of an agent for which a limit counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LimitFacts {
    pub used: LimitUse,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "facts::readable"
    )]
    pub reached: Option<AtLimit>,
}

/// Limits, by the Human alone. Each needs the PIN, also where one becomes stricter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum LimitAsk {
    /// All limits of this place from now on. An empty one sets none there.
    Set {
        of: LimitOf<Address>,
        limits: WorkLimits,
    },
    /// The agent goes on, and the limit stays.
    GoOn { agent: Address, limit: LimitKind },
    /// The Human has seen that a rule ends, or ended.
    Seen { rule: EntryId },
    /// What agents, tasks and projects used. `Reply::Used`.
    Used,
}

#[cfg(test)]
#[path = "limit_tests.rs"]
mod tests;
