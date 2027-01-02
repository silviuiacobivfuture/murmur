//! Holds agents back that reached a limit of the Human, and tells the Human and the lead.
//! Nothing is ended: such an agent gets nothing more from murmur, until the Human writes to
//! it, lets it go on or changes the limit. What the Human writes always arrives.
//!
//! - `meter`: what each agent did, and whether that is a limit.
//! - `hold`: what an agent gets at a limit, and who may begin.
//! - `words`: what the agent itself and the lead hear of it.
//! - `spread`: limits for all rooms, and rules that end by themselves.
//! - `used`: the tokens of each turn. This counts whether there is a limit or not.
//! - `ask`: what the Human sets.
//!
//! Without a limit nothing is measured against one.

mod ask;
mod hold;
mod meter;
mod plans;
mod spread;
mod used;
mod words;

use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
    time::Instant,
};

use murmur_engine::Engine;
use murmur_proto::{Event, Item, LimitNotice, Sender, Waiting};

pub(crate) use self::{
    ask::handle,
    hold::{may_wake, stops},
    meter::{facts, starts_subagent, word},
    plans::kind_of,
    spread::run,
    used::{count, facts as used_facts, spent},
    words::{Told, confirm, news},
};
use crate::hub::{Active, Hub, now};

/// Part of each room.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// When the time of each agent that works was counted last, by Claude session.
    ticks: Mutex<HashMap<String, Instant>>,
}

/// Shared by all rooms of this machine, by the place of each in memory. One room must not
/// wait for the lock of another.
#[derive(Debug, Default)]
pub(crate) struct AtWork {
    rooms: Mutex<BTreeMap<usize, Busy>>,
}

/// Agents that work in one room.
#[derive(Debug, Default)]
struct Busy {
    working: u32,
    /// Those that were just woken, by Claude session, and do not work yet.
    woken: HashMap<String, Instant>,
}

/// Whether the Human of this machine wrote it, or somebody whom they gave access.
pub(crate) fn is_word(item: &Item) -> bool {
    let from_user = matches!(
        &item.event,
        Event::Message(message) if message.from == Sender::User
    );
    from_user && item.other_human.is_none() && !item.by_murmur
}

/// What the inbox says of limits and of rules with an end, in this room.
pub(crate) fn waiting(hub: &Hub, active: &Active) -> Vec<(u64, Waiting)> {
    let engine = &active.engine;
    let reached = all_reached(hub, engine).into_iter();
    let rules = engine.rule_notices(now()).into_iter();
    let rules = rules.map(|notice| {
        let since = notice.ended.or(notice.rule.at).unwrap_or_default();
        (since.min(now()), Waiting::Rule { notice })
    });
    reached
        .map(|notice| (notice.reached.since, Waiting::Limit { notice }))
        .chain(rules)
        .collect()
}

/// Agents at a limit, on all machines of the Human that are there.
fn all_reached(hub: &Hub, engine: &Engine) -> Vec<LimitNotice> {
    let lead = engine.lead();
    let mut found = Vec::new();
    for (machine, name) in engine.machines() {
        let all = match machine == engine.id() {
            true => facts(engine),
            false if engine.is_same_human(machine) => hub
                .fleet
                .of(machine)
                .map(|facts| facts.limits)
                .unwrap_or_default(),
            false => continue,
        };
        for (agent, facts) in all {
            let Some(reached) = facts.reached else {
                continue;
            };
            let agent = murmur_core::Address {
                agent,
                machine: name.clone(),
            };
            found.push(LimitNotice {
                leads: lead.as_ref() == Some(&agent),
                agent,
                reached,
            });
        }
    }
    found
}

/// The same agent in a new conversation, see `murmur_engine::Engine::carry_agent`.
pub(crate) fn carry(
    engine: &Engine,
    from: &str,
    to: &str,
) -> Result<(), murmur_engine::EngineError> {
    used::carry(engine, from, to)?;
    meter::carry(engine, from, to)?;
    plans::carry(engine, from, to)
}
