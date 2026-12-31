//! Who is in a room that is not shown, for the map of all rooms.

use murmur_engine::Engine;
use murmur_proto::{AgentStatus, RoomAgent, RoomMachine, TurnEnd};

use crate::hub::{Hub, lock};

/// Nothing for the shown room: its status says all of it, and more.
pub(crate) fn all(hub: &Hub, engine: &Engine, is_shown: bool) -> Vec<RoomMachine> {
    if is_shown {
        return Vec::new();
    }
    let links = lock(&hub.links);
    let has_guests = engine.has_guests();
    let machines = engine.machines().into_iter().map(|(id, name)| {
        let is_this = id == engine.id();
        let online = is_this || links.contains_key(&id);
        let (agents, facts) = match is_this {
            true => (engine.agents(), Some(hub.fleet.own(engine))),
            false => (engine.agents_on(id), hub.fleet.of(id)),
        };
        // What it said last does not count while it is away.
        let facts = facts.filter(|_| online);
        let agent = |agent: murmur_proto::AgentInfo| RoomAgent {
            status: if online {
                agent.status
            } else {
                AgentStatus::Offline
            },
            is_stopped: facts.as_ref().is_some_and(|facts| {
                let turn = facts.turns.get(&agent.name);
                turn.is_some_and(|turn| matches!(turn.end, TurnEnd::Error { .. }))
            }),
            subagents: facts.as_ref().map_or(0, |facts| {
                facts.subagents.get(&agent.name).map_or(0, Vec::len)
            }),
            name: agent.name,
            title: agent.title,
        };
        let whose = has_guests.then(|| engine.human_name(engine.human_of(id)));
        RoomMachine {
            id,
            name,
            is_this,
            online,
            is_foreign: !engine.is_same_human(id),
            human: whose.flatten(),
            agents: agents.into_iter().map(agent).collect(),
        }
    });
    let mut machines: Vec<_> = machines.collect();
    machines.sort_by(|a, b| (!a.is_this, &a.name).cmp(&(!b.is_this, &b.name)));
    machines
}
