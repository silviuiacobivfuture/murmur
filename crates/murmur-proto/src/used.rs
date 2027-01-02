//! What agents used, in tokens. Each number is what Claude's API said about an answer, as
//! Claude Code passes it on to murmur's module. Nothing here is worked out or estimated, and
//! what nobody said is missing.

use std::collections::BTreeMap;

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

/// Why no screen shows money.
pub const NO_MONEY: &str = "murmur does not know what this costs. Claude Code has only an \
     estimate, and a plan has no price for each token.";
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
        match tenths < 100 && tenths % 10 != 0 {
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

    pub fn add(&mut self, other: &Self) {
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
}

/// Answers `LimitAsk::Used`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    pub agents: Vec<(Address, Spending)>,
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
            for (agent, spending) in facts.agents {
                used.room.add(&spending);
                let machine = machine.clone();
                used.agents.push((Address { agent, machine }, spending));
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
        used.tasks = tasks.into_iter().collect();
        used.projects = projects.into_iter().collect();
        let most = |spending: &Spending| std::cmp::Reverse(spending.sum().all());
        used.agents.sort_by_key(|(_, spending)| most(spending));
        used.tasks.sort_by_key(|(_, spending)| most(spending));
        used.projects.sort_by_key(|(_, spending)| most(spending));
        used
    }
}

#[cfg(test)]
#[path = "used_tests.rs"]
mod tests;
