//! How this machine can reach the Human's other ones, and what they said last.

use std::collections::BTreeMap;

use murmur_core::{Label, MachineId};
use murmur_proto::{FACTS_PROTOCOL, RoleFacts};

use crate::hub::{Active, Hub, lock};

/// How another machine can be reached.
#[derive(Debug, Clone)]
pub(crate) enum Reach {
    Gone,
    /// Connected, and about to say what it does. That can take minutes, since a
    /// machine that was away for long gets everything else first.
    Silent,
    /// Connected. `None` if its murmur is too old to say what it does.
    Direct(Option<RoleFacts>),
    /// Only through another machine, with what it said last.
    Through(Option<RoleFacts>),
}

impl Reach {
    pub(crate) fn facts(&self) -> Option<&RoleFacts> {
        match self {
            Self::Direct(facts) | Self::Through(facts) => facts.as_ref(),
            Self::Gone | Self::Silent => None,
        }
    }

    pub(crate) fn is_there(&self) -> bool {
        !matches!(self, Self::Gone)
    }
}

/// The Human's machines in a room.
pub(crate) fn machines(active: &Active) -> BTreeMap<MachineId, Label> {
    let engine = &active.engine;
    let all = engine.machines().into_iter();
    all.filter(|(id, _)| engine.is_same_human(*id)).collect()
}

/// How `machine` can be reached. Whether it is too old to say what it does shows
/// in the protocol, and never in how long it takes.
pub(crate) fn reach(hub: &Hub, machine: MachineId) -> Reach {
    let facts = || hub.fleet.of(machine).and_then(|facts| facts.roles);
    let links = lock(&hub.links);
    match links.get(&machine).filter(|link| link.greeted) {
        Some(link) if hub.fleet.heard_since(machine, link.since) => Reach::Direct(facts()),
        Some(link) if link.protocol.is_some_and(|spoken| spoken < FACTS_PROTOCOL) => {
            Reach::Direct(None)
        }
        Some(_) => Reach::Silent,
        None => {
            let known = links.values().filter_map(|link| link.known.clone());
            let known: Vec<_> = known.collect();
            // `relay::next_batch` holds what is known while it waits for the
            // engine, and `status` holds the engine while it waits for the links.
            drop(links);
            match known.iter().any(|known| known.reaches_machine(machine)) {
                true => Reach::Through(facts()),
                false => Reach::Gone,
            }
        }
    }
}
