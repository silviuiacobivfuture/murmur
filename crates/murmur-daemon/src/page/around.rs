//! What this machine knows of the Human's other ones, and how the page looks from here.

use std::net::SocketAddr;

use murmur_core::{Label, MachineId};
use murmur_proto::{PageInfo, PageMachine, RoleFacts};

use super::rule::Seat;
use crate::{
    hub::{Hub, lock},
    seen::{Reach, reach},
};

/// How it looks from here, for screens and for devices that go on to another machine.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Picture {
    pub(super) on: bool,
    pub(super) holder: Option<MachineId>,
    pub(super) since: Option<u64>,
    pub(super) url: Option<String>,
    pub(super) picked: Option<MachineId>,
    pub(super) machines: Vec<(MachineId, PageMachine)>,
}

/// Another machine of the Human, as it is now.
pub(super) struct Other {
    pub(super) facts: RoleFacts,
    pub(super) is_there: bool,
    pub(super) url: Option<String>,
}

impl Other {
    pub(super) fn look(hub: &Hub, id: MachineId) -> Self {
        let reach = reach(hub, id);
        // Of one that is away, what it said last: its address stays the same.
        let facts = match &reach {
            Reach::Gone | Reach::Silent => hub.fleet.of(id).and_then(|facts| facts.roles),
            reach => reach.facts().cloned(),
        };
        let facts = facts.unwrap_or_default();
        Self {
            is_there: matches!(reach, Reach::Direct(_) | Reach::Through(_)),
            url: facts.page_url.clone().filter(|url| is_its(hub, id, url)),
            facts,
        }
    }

    pub(super) fn since(&self) -> Option<u64> {
        // One from before 0.9 does not say it. It keeps the page until it is updated.
        let since = self.facts.page.map_or(0, |page| page.since);
        self.facts.serving.then_some(since)
    }

    pub(super) fn seat(&self, id: MachineId) -> Seat {
        Seat {
            id,
            good: self.is_there && self.facts.able && self.url.is_some(),
            serves: self.since(),
            rank: self.facts.page.unwrap_or_default(),
        }
    }
}

/// Whether an address belongs to the machine that names it. The connection proves who it
/// is, and the tailnet lets nobody send from the address of another machine. So one whose
/// murmur was changed cannot send browsers to a page of somebody else.
fn is_its(hub: &Hub, id: MachineId, url: &str) -> bool {
    let host = url
        .strip_prefix("http://")
        .map(|host| host.trim_end_matches('/'));
    let Some(says) = host.and_then(|host| host.parse::<SocketAddr>().ok()) else {
        return false;
    };
    let from = lock(&hub.links)
        .get(&id)
        .map(|link| link.peer.connection.remote_address().ip().to_canonical());
    let says = says.ip().to_canonical();
    // Each machine has one address of each kind, and the page uses only the first.
    from.is_none_or(|from| from == says || from.is_ipv4() != says.is_ipv4())
}

impl Picture {
    fn name(&self, id: Option<MachineId>) -> Option<Label> {
        let mut machines = self.machines.iter();
        let (_, machine) = machines.find(|(known, _)| Some(*known) == id)?;
        Some(machine.name.clone())
    }

    pub(super) fn info(&self, own: MachineId) -> PageInfo {
        PageInfo {
            on: self.on,
            machine: self.name(self.holder),
            is_here: self.holder == Some(own),
            since: self.since.filter(|since| *since > 0),
            picked: self.name(self.picked),
            machines: self.machines.iter().map(|(_, one)| one.clone()).collect(),
            new: Vec::new(),
        }
    }
}
