//! Who reaches whom, and how.

use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_proto::{Failure, ReachCell, ReachRow, Reached, Reply};

use super::{FRESH, is_there, machines};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
};

/// Between two questions to Tailscale while all are here. It answers from memory, but it
/// is a program that starts.
const SELDOM: Duration = Duration::from_secs(5 * 60);
/// The same while one is gone.
const OFTEN: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy)]
struct Tail {
    is_online: bool,
    is_direct: Option<bool>,
}

/// What Tailscale says about the other machines.
#[derive(Default)]
pub(super) struct Tails {
    asked: Mutex<Option<Instant>>,
    found: Mutex<BTreeMap<MachineId, Tail>>,
}

impl Tails {
    pub(super) async fn look(&self, group: &Hub) {
        let Some(client) = group.network.client() else {
            return;
        };
        let machines = machines(group);
        if machines.is_empty() {
            return;
        }
        let is_one_gone = machines.iter().any(|(id, _)| !is_there(group, *id));
        let pause = if is_one_gone { OFTEN } else { SELDOM };
        if lock(&self.asked).is_some_and(|asked| asked.elapsed() < pause) {
            return;
        }
        *lock(&self.asked) = Some(Instant::now());
        let Ok(status) = client.status().await else {
            lock(&self.found).clear();
            return;
        };
        let places = lock(&group.addresses).clone();
        let found = machines.iter().filter_map(|(id, _)| {
            let place = places.get(id)?.ip();
            let node = status
                .peers
                .iter()
                .find(|node| node.addresses.contains(&place))?;
            let tail = Tail {
                is_online: node.online,
                is_direct: node.is_direct(),
            };
            Some((*id, tail))
        });
        *lock(&self.found) = found.collect();
    }

    pub(super) fn is_online(&self, machine: MachineId) -> Option<bool> {
        lock(&self.found).get(&machine).map(|tail| tail.is_online)
    }

    fn is_direct(&self, machine: MachineId) -> Option<bool> {
        lock(&self.found).get(&machine)?.is_direct
    }
}

/// When the connection to a machine began.
pub(super) fn met_at(group: &Hub, machine: MachineId) -> u64 {
    let links = lock(&group.links);
    let since = links.get(&machine).map(|link| link.since.elapsed());
    since.map_or(0, |since| {
        now().saturating_sub(u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
    })
}

/// How this machine reaches each of the others.
pub(super) fn own(group: &Hub) -> Vec<Reached> {
    let of = |(id, _): (MachineId, Label)| {
        let connection = {
            let links = lock(&group.links);
            let link = links.get(&id).filter(|link| link.greeted);
            link.map(|link| link.peer.connection.clone())
        };
        let Some(connection) = connection else {
            let holds = lock(&group.holds);
            let problem = holds.get(&id).and_then(|hold| hold.problem.as_ref());
            return Reached {
                machine: id,
                reached: false,
                micros: None,
                loss: 0,
                direct: None,
                since: group.fleet.left_at(id),
                code: problem
                    .map(|problem| Failure::from(problem).code)
                    .unwrap_or_default(),
            };
        };
        let path = connection.stats().path;
        let lost = path.lost_packets.saturating_mul(1000) / path.sent_packets.max(1);
        Reached {
            machine: id,
            reached: true,
            micros: u64::try_from(connection.rtt().as_micros()).ok(),
            loss: u16::try_from(lost).unwrap_or(1000).min(1000),
            direct: group.fleet.vitals.tails.is_direct(id),
            since: met_at(group, id),
            code: String::new(),
        }
    };
    machines(group).into_iter().map(of).collect()
}

/// One row for each machine of the Human, this one first.
pub(crate) fn table(house: &House) -> Result<Reply, DaemonError> {
    let Some(group) = house.own.group() else {
        return Ok(Reply::Reaches {
            machines: Vec::new(),
        });
    };
    let state = &group.fleet.vitals;
    let own_id = group.key.id();
    let others = machines(&group);
    let mut names: BTreeMap<_, _> = others.iter().cloned().collect();
    let own_name = group.machine_name(own_id).ok_or(DaemonError::NoRoom)?;
    names.insert(own_id, own_name.clone());
    let cells = |reaches: Vec<Reached>| {
        let cell = |how: Reached| {
            let to = names.get(&how.machine)?.clone();
            Some(ReachCell { to, how })
        };
        reaches.into_iter().filter_map(cell).collect()
    };
    let signs = lock(&state.own).signs.clone();
    let mut rows = vec![ReachRow {
        machine: own_name,
        at: Some(now()),
        signs: Some(signs).filter(|signs| signs.at > 0),
        to: cells(own(&group)),
    }];
    let heard = lock(&state.others);
    for (id, name) in others {
        let other = heard.get(&id).filter(|other| other.at > 0);
        let is_fresh = other.is_some_and(|other| now().saturating_sub(other.at) < FRESH);
        rows.push(ReachRow {
            machine: name,
            at: other.map(|other| other.at),
            signs: other.and_then(|other| Some(other.recent.back()?.1.clone())),
            // What it reached before it went says nothing about now.
            to: match other.filter(|_| is_fresh) {
                Some(other) => cells(other.reaches.clone()),
                None => Vec::new(),
            },
        });
    }
    Ok(Reply::Reaches { machines: rows })
}
