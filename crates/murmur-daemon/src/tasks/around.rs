//! Who is there and what they do, as far as tasks are concerned.

use std::{collections::BTreeMap, time::Instant};

use murmur_core::{Address, Label, MachineId};
use murmur_engine::{AgentSeen, Engine, Look};
use murmur_proto::{AgentInfo, AgentStatus, Event, LastTurn, TurnEnd};

use super::turns;
use crate::{
    DaemonError,
    hub::{Active, Hub, lock, now},
    main_role::{Reach, reach},
};

/// What is known of a machine of the Human.
enum There {
    /// With what it says about its agents.
    Here(Vec<AgentInfo>, BTreeMap<Label, LastTurn>),
    /// It is connected, and did not tell yet.
    Silent,
    /// Since when, in Unix milliseconds.
    Gone(u64),
}

pub(super) struct Around {
    own: MachineId,
    machines: BTreeMap<Label, (MachineId, There)>,
    /// Agents that wait for an answer of the Human.
    asking: Vec<Address>,
    /// This machine is on the network for long enough to say that others are not.
    pub(super) is_sure: bool,
}

impl Around {
    pub(super) fn look(hub: &Hub) -> Result<Self, DaemonError> {
        let others = hub.with(|active| {
            let engine = &active.engine;
            let machines = engine.machines().into_iter();
            let is_other =
                |(id, _): &(MachineId, Label)| *id != engine.id() && engine.is_same_human(*id);
            Ok::<_, DaemonError>(machines.filter(is_other).collect::<Vec<_>>())
        })?;
        // Not while the engine is held, see `main_role::reach`.
        let others = others
            .into_iter()
            .map(|(id, name)| (id, name, reach(hub, id)));
        let others: Vec<_> = others.collect();
        let is_sure = is_sure(hub);
        hub.with(|active| {
            let engine = &active.engine;
            let mut gone = lock(&hub.board.gone);
            gone.retain(|id, _| others.iter().any(|(other, ..)| other == id));
            let mut machines = BTreeMap::new();
            for (id, name, reach) in others {
                let there = if !reach.is_there() {
                    There::Gone(*gone.entry(id).or_insert_with(now))
                } else {
                    gone.remove(&id);
                    match (reach, engine.agents_on(id)) {
                        (Reach::Silent, _) => There::Silent,
                        (_, agents) => {
                            let facts = hub.fleet.of(id).unwrap_or_default();
                            There::Here(agents, facts.turns)
                        }
                    }
                };
                machines.insert(name, (id, there));
            }
            let own = engine.id();
            if let Some(name) = engine.last_name(own) {
                machines.insert(
                    name,
                    (own, There::Here(engine.agents(), turns::own(engine))),
                );
            }
            date(&mut lock(&hub.board.off), &mut machines);
            Ok::<_, DaemonError>(Self {
                own,
                machines,
                asking: asking(active),
                is_sure,
            })
        })
    }

    /// `None` if there is no such agent any more.
    pub(super) fn agent(&self, agent: &Address, fits: bool) -> Option<AgentSeen> {
        let seen = |look, since| Some(AgentSeen { look, since, fits });
        let (_, there) = self.machines.get(&agent.machine)?;
        let (agents, last) = match there {
            There::Gone(since) => return seen(Look::Away, *since),
            // Nothing is wrong as long as nobody says so.
            There::Silent => return seen(Look::Working, now()),
            There::Here(agents, turns) => (agents, turns.get(&agent.agent)),
        };
        let info = agents.iter().find(|info| info.name == agent.agent)?;
        let end = last.map(|last| &last.end);
        if let Some(last) = last.filter(|last| last.end == TurnEnd::Silent)
            && info.status != AgentStatus::Offline
            && !self.asking.contains(agent)
        {
            return seen(Look::Silent, last.at);
        }
        let look = match info.status {
            AgentStatus::Offline => Look::Away,
            _ if self.asking.contains(agent) => Look::Asks,
            AgentStatus::Working => Look::Working,
            AgentStatus::Idle => match end {
                None | Some(TurnEnd::Silent | TurnEnd::Closed | TurnEnd::Gone) => Look::Idle,
                // It wakes by itself.
                Some(TurnEnd::Later) => Look::Working,
                Some(TurnEnd::Error { kind, .. }) => Look::Failed(kind.clone()),
                Some(TurnEnd::Interrupted) => Look::Interrupted,
            },
        };
        seen(look, info.since)
    }

    /// Whether a machine cannot be reached for at least so long, in milliseconds.
    pub(super) fn is_gone(&self, id: MachineId, limit: u64) -> bool {
        let is_gone = |(one, there): &(MachineId, There)| {
            let There::Gone(since) = there else {
                return false;
            };
            *one == id && since.saturating_add(limit) <= now()
        };
        self.is_sure && self.machines.values().any(is_gone)
    }

    /// Whether this machine acts for all. Two that do so at the same time do no
    /// harm, since only the first act fits.
    pub(super) fn acts(&self, engine: &Engine) -> bool {
        let is_there = |id: MachineId| {
            let mut machines = self.machines.values();
            machines.any(|(one, there)| *one == id && !matches!(there, There::Gone(_)))
        };
        let lead = engine.last_lead().map(|lead| lead.machine);
        let first = || {
            let there = self.machines.values();
            let there = there.filter(|(_, there)| !matches!(there, There::Gone(_)));
            there.map(|(id, _)| *id).min()
        };
        lead.filter(|lead| is_there(*lead)).or_else(first) == Some(self.own)
    }
}

/// An agent that does not say since when it is off counts from now on. Else it
/// would lose its task whenever its daemon starts.
fn date(
    known: &mut BTreeMap<(MachineId, Label), u64>,
    machines: &mut BTreeMap<Label, (MachineId, There)>,
) {
    let mut present = BTreeMap::new();
    for (id, there) in machines.values_mut() {
        let There::Here(agents, _) = there else {
            continue;
        };
        for agent in agents {
            if agent.status == AgentStatus::Offline && agent.since == 0 {
                let key = (*id, agent.name.clone());
                agent.since = known.get(&key).copied().unwrap_or_else(now);
                present.insert(key, agent.since);
            }
        }
    }
    *known = present;
}

fn is_sure(hub: &Hub) -> bool {
    let is_on = hub.network.client().is_none() || lock(&hub.active_net).is_some();
    let mut on_net = lock(&hub.board.on_net);
    if !is_on {
        *on_net = None;
        return false;
    }
    let since = *on_net.get_or_insert_with(Instant::now);
    since.elapsed() >= hub.board.timing().own_net
}

pub(crate) fn asking(active: &Active) -> Vec<Address> {
    let engine = &active.engine;
    let open = engine.questions().into_iter().chain(engine.dialogs());
    let who = open.filter_map(|item| {
        let agent = match item.event {
            Event::Question(question) => question.from,
            Event::Dialog(dialog) => dialog.from,
            _ => return None,
        };
        let machine = item.machine;
        Some(Address { agent, machine })
    });
    who.collect()
}
