//! What agents used, in tokens. Each number is what Claude's API said about an answer, as
//! Claude Code passes it on to murmur's module. Nothing here is worked out or estimated, and
//! what nobody said is missing.

use std::collections::BTreeMap;

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::PlanUse;

/// With each amount of money. murmur has no prices of its own.
pub const MONEY_NOTE: &str = "The amount is an estimate of Claude Code, and not a bill. On a plan \
     you do not pay this amount.";
/// Where there is none.
pub const NO_MONEY: &str = "The cost is not known. Claude Code gave no estimate.";
/// Where the numbers come from.
pub const USED_SOURCE: &str = "These are the numbers that Claude reported for each turn. Turns \
     from before murmur counted are not in them.";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tokens {
    /// Read and not from the cache.
    pub input: u64,
    pub output: u64,
    /// Read from the cache, which counts much less than `input`.
    pub cache_read: u64,
    pub cache_write: u64,
}

impl Tokens {
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }

    pub fn add(&mut self, other: &Self) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
    }

    /// All together, for an order in a list.
    pub fn all(&self) -> u64 {
        [self.output, self.cache_read, self.cache_write]
            .into_iter()
            .fold(self.input, u64::saturating_add)
    }

    /// Such as "1.2 M read, 34 k written, 8.1 M from the cache".
    pub fn words(&self) -> String {
        let read = self.input.saturating_add(self.cache_write);
        format!(
            "{} read, {} written, {} from the cache",
            short(read),
            short(self.output),
            short(self.cache_read)
        )
    }
}

/// Such as 950, 12 k or 1.2 M.
pub fn short(count: u64) -> String {
    let tenths = |unit: u64, letter: char| {
        let tenths = count / (unit / 10);
        match tenths < 100 && !tenths.is_multiple_of(10) {
            true => format!("{}.{} {letter}", tenths / 10, tenths % 10),
            false => format!("{} {letter}", tenths / 10),
        }
    };
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => tenths(1_000, 'k'),
        1_000_000..1_000_000_000 => tenths(1_000_000, 'M'),
        _ => tenths(1_000_000_000, 'G'),
    }
}

/// One turn of a Claude or of its subagent, by murmur's module in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TurnUsed {
    /// Of Claude Code, so that no turn is counted twice.
    pub id: String,
    pub model: String,
    /// `None`: Claude Code gave no number, as after an interruption.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<Tokens>,
    #[serde(skip_serializing_if = "crate::room::is_false")]
    pub subagent: bool,
}

/// What the last request of an agent filled its context with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContextUse {
    /// The output is not in the context yet, so it is 0 here.
    pub tokens: Tokens,
    pub model: String,
    /// How much fits, if Claude Code said it. Never a guess from the name of the model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<u64>,
    /// When, in Unix milliseconds. The daemon fills it in.
    pub at: u64,
}

impl ContextUse {
    /// Nothing is known after a start, or after the context was made smaller.
    pub fn is_known(&self) -> bool {
        !self.tokens.is_none()
    }

    /// In percent, without what comes after the point.
    pub fn percent(&self) -> Option<u32> {
        let window = self.window.filter(|window| *window > 0)?;
        let part = self.tokens.all().saturating_mul(100) / window;
        self.is_known()
            .then(|| u32::try_from(part).unwrap_or(u32::MAX))
    }

    /// Such as "120 k of 200 k, 60 percent".
    pub fn words(&self) -> String {
        let held = short(self.tokens.all());
        match (self.is_known(), self.window, self.percent()) {
            (false, ..) => "Not known until the next answer of Claude.".into(),
            (true, Some(window), Some(percent)) => {
                format!("{held} of {}, {percent} percent", short(window))
            }
            _ => format!("{held}. How much fits is not known."),
        }
    }
}

/// What Claude Code says that a conversation cost so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CostTold {
    /// Of a dollar, in millionths.
    pub micros: u64,
    /// The price of one of its models is not known, so that of another one is in it.
    #[serde(skip_serializing_if = "crate::room::is_false")]
    pub unsure: bool,
}

/// Such as "about $1.20".
pub fn dollars(micros: u64) -> String {
    match micros {
        1..10_000 => "less than $0.01".into(),
        _ => format!(
            "about ${}.{:02}",
            micros / 1_000_000,
            micros % 1_000_000 / 10_000
        ),
    }
}

/// What one agent used, for the chat with it and its settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSpent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<ContextUse>,
    /// In the conversation of now.
    pub talk: Spending,
    /// Since midnight on its machine.
    pub today: Spending,
    /// Since murmur counts, also in conversations before.
    pub all: Spending,
}

/// What somebody or something used.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spending {
    /// By the ID of the model.
    pub models: BTreeMap<String, Tokens>,
    /// The part of it that subagents used.
    pub subagents: Tokens,
    pub turns: u32,
    /// Turns without a number. So the sum is too small.
    #[serde(skip_serializing_if = "is_zero")]
    pub unknown: u32,
    /// The first turn that was counted, in Unix milliseconds. 0: none.
    pub since: u64,
    /// What Claude Code estimates that it cost. `None`: it said nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<CostTold>,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

impl Spending {
    pub fn sum(&self) -> Tokens {
        let mut sum = Tokens::default();
        for tokens in self.models.values() {
            sum.add(tokens);
        }
        sum
    }

    pub fn is_known(&self) -> bool {
        self.turns > self.unknown
    }

    pub fn count(&mut self, turn: &TurnUsed, now: u64) {
        self.turns = self.turns.saturating_add(1);
        if self.since == 0 {
            self.since = now;
        }
        let Some(tokens) = &turn.tokens else {
            self.unknown = self.unknown.saturating_add(1);
            return;
        };
        self.models
            .entry(turn.model.clone())
            .or_default()
            .add(tokens);
        if turn.subagent {
            self.subagents.add(tokens);
        }
    }

    /// More of Claude Code's own estimate.
    pub fn pay(&mut self, more: CostTold) {
        let held = self.cost.get_or_insert_default();
        held.micros = held.micros.saturating_add(more.micros);
        held.unsure |= more.unsure;
    }

    /// The amount with the word that it needs on every screen.
    pub fn cost_words(&self) -> String {
        match self.cost {
            None => NO_MONEY.into(),
            Some(cost) => {
                let amount = dollars(cost.micros);
                let unsure = match cost.unsure {
                    true => " One of its models has no known price.",
                    false => "",
                };
                format!("Estimate of Claude Code: {amount}.{unsure}")
            }
        }
    }

    pub fn add(&mut self, other: &Self) {
        if let Some(cost) = other.cost {
            self.pay(cost);
        }
        for (model, tokens) in &other.models {
            self.models.entry(model.clone()).or_default().add(tokens);
        }
        self.subagents.add(&other.subagents);
        self.turns = self.turns.saturating_add(other.turns);
        self.unknown = self.unknown.saturating_add(other.unknown);
        self.since = match (self.since, other.since) {
            (0, since) | (since, 0) => since,
            (one, other) => one.min(other),
        };
    }

    /// In one or two sentences.
    pub fn words(&self) -> String {
        if !self.is_known() {
            return "Not known. murmur counted no turn yet.".into();
        }
        let mut words = format!("{}.", self.sum().words());
        if self.unknown > 0 {
            let many = if self.unknown == 1 { "" } else { "s" };
            words += &format!(" {} turn{many} without a number.", self.unknown);
        }
        words
    }
}

/// What one machine counted in a room. Agents by name, tasks by key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsedFacts {
    pub agents: BTreeMap<Label, Spending>,
    /// Agents that left the room, together.
    pub gone: Spending,
    pub tasks: BTreeMap<String, Spending>,
    /// How full the context of each agent is.
    pub context: BTreeMap<Label, ContextUse>,
    /// What Claude Code estimates that the conversation of each agent cost so far.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub talks: BTreeMap<Label, CostTold>,
    /// What the Claude of each agent said of its subscription.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub plans: BTreeMap<Label, PlanUse>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentUsed {
    pub agent: Address,
    pub used: Spending,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<ContextUse>,
}

/// Answers `LimitAsk::Used`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    pub agents: Vec<AgentUsed>,
    pub gone: Spending,
    pub tasks: Vec<(String, Spending)>,
    /// By the key of the project.
    pub projects: Vec<(String, Spending)>,
    pub room: Spending,
    /// Machines whose numbers are missing, since they are away or too old.
    pub missing: Vec<Label>,
}

impl Used {
    /// Puts together what the machines counted.
    pub fn of(machines: Vec<(Label, Option<UsedFacts>)>) -> Self {
        let mut used = Self::default();
        let mut tasks = BTreeMap::<String, Spending>::new();
        for (machine, facts) in machines {
            let Some(facts) = facts else {
                used.missing.push(machine);
                continue;
            };
            let mut context = facts.context;
            let mut agents = facts.agents;
            // One that only said how full it is did not end a turn yet.
            for agent in context.keys() {
                agents.entry(agent.clone()).or_default();
            }
            for (agent, spending) in agents {
                used.room.add(&spending);
                used.agents.push(AgentUsed {
                    context: context.remove(&agent),
                    agent: Address {
                        agent,
                        machine: machine.clone(),
                    },
                    used: spending,
                });
            }
            used.room.add(&facts.gone);
            used.gone.add(&facts.gone);
            for (key, spending) in facts.tasks {
                tasks.entry(key).or_default().add(&spending);
            }
        }
        let mut projects = BTreeMap::<String, Spending>::new();
        for (key, spending) in &tasks {
            // A key is made of the project and a number.
            let project = key
                .rsplit_once('-')
                .map_or(key.as_str(), |(project, _)| project);
            projects
                .entry(project.to_owned())
                .or_default()
                .add(spending);
        }
        // Without a number it is what older tasks of the project used.
        used.tasks = tasks
            .into_iter()
            .filter(|(key, _)| key.contains('-'))
            .collect();
        used.projects = projects.into_iter().collect();
        let most = |spending: &Spending| std::cmp::Reverse(spending.sum().all());
        used.agents.sort_by_key(|one| most(&one.used));
        used.tasks.sort_by_key(|(_, spending)| most(spending));
        used.projects.sort_by_key(|(_, spending)| most(spending));
        used
    }
}

#[cfg(test)]
#[path = "used_tests.rs"]
mod tests;
