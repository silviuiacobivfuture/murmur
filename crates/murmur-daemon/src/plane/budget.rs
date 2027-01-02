//! Plane allows a key so many requests a minute, and all machines of the Human use the
//! same one. Each has an equal part that is always its own, also while it is alone and
//! cannot know what the others do. So together they never send too many.
//!
//! Most only write, which takes little. Such a machine lends the rest of its part to
//! one that reads. Whoever lends says to whom, so nothing is lent twice. What changes
//! hands rests for a minute, since Plane looks back that far.

use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use murmur_core::MachineId;
use murmur_proto::AccountId;

use crate::{
    fleet::Fleet,
    house::House,
    hub::{Hub, lock},
};

/// For writing, in a minute. It is a seventh of what Plane allows.
const LOW: usize = 8;
const REST: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
pub(crate) struct State(Mutex<BTreeMap<AccountId, Part>>);

/// The part of this machine in the requests to one account.
#[derive(Debug, Clone, Default)]
struct Part {
    to: Option<MachineId>,
    /// Until when what it lent is not its own again.
    resting: Option<Instant>,
    /// Who lends to this machine, and since when.
    from: BTreeMap<MachineId, Instant>,
}

/// What others are doing, as far as this machine is connected to them.
#[derive(Debug, Default)]
struct Around {
    reads: Vec<MachineId>,
    lend_here: Vec<MachineId>,
}

impl Part {
    fn turn(&mut self, is_reading: bool, around: &Around, now: Instant) {
        let to = around.reads.iter().min().filter(|_| !is_reading).copied();
        if self.to.is_some() && to != self.to {
            self.resting = Some(now + REST);
        }
        // To another one only once the first one has stopped.
        self.to = to.filter(|_| self.resting.is_none_or(|until| until <= now));
        self.from.retain(|id, _| around.lend_here.contains(id));
        for id in &around.lend_here {
            self.from.entry(*id).or_insert(now);
        }
    }

    fn allowed(&self, total: usize, machines: usize, now: Instant) -> usize {
        let own = (total / machines.max(1)).max(1);
        let low = own.min(LOW.max(total / 7));
        let has_lent = self.to.is_some() || self.resting.is_some_and(|until| until > now);
        if has_lent {
            return low;
        }
        let lent = self.from.values().filter(|since| **since + REST <= now);
        own + lent.count() * (own - low)
    }
}

/// Looks anew at who reads and who lends.
pub(super) fn turn(house: &House, group: &Hub) {
    let first = house.first();
    let state = &first.hub.fleet.accounts;
    let own = group.key.id();
    let reads: Vec<_> = lock(&state.reads).values().cloned().collect();
    let online: Vec<_> = lock(&group.links).keys().copied().collect();
    let mut is_new = false;
    let now = Instant::now();
    for (one, _) in state.now().kept.present() {
        let mut around = Around::default();
        for (id, said) in lock(&state.heard)
            .iter()
            .filter(|(id, _)| online.contains(id))
        {
            if said.reads.contains(&one.id) {
                around.reads.push(*id);
            }
            if said.lends.get(&one.id) == Some(&own) {
                around.lend_here.push(*id);
            }
        }
        let mut parts = lock(&state.budget.0);
        let part = parts.entry(one.id.clone()).or_default();
        let before = part.to;
        part.turn(reads.contains(&one.id), &around, now);
        is_new |= part.to != before;
    }
    if is_new {
        group.changed();
    }
}

pub(super) fn lends(state: &State) -> BTreeMap<AccountId, MachineId> {
    let parts = lock(&state.0);
    let all = parts
        .iter()
        .filter_map(|(id, part)| Some((id.clone(), part.to?)));
    all.collect()
}

/// How many requests this machine may send with a key in a minute. `total`: all together.
pub(super) fn allowed(fleet: &Fleet, account: &AccountId, total: usize) -> usize {
    let machines = fleet.accounts.now().machines;
    let parts = lock(&fleet.accounts.budget.0);
    let part = parts.get(account).cloned().unwrap_or_default();
    part.allowed(total, machines, Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(number: u8) -> MachineId {
        MachineId([number; 32])
    }

    fn around(reads: &[u8], lend_here: &[u8]) -> Around {
        Around {
            reads: reads.iter().map(|one| id(*one)).collect(),
            lend_here: lend_here.iter().map(|one| id(*one)).collect(),
        }
    }

    #[test]
    fn alone_or_apart_each_keeps_to_its_own_part() {
        let now = Instant::now();
        let part = Part::default();
        for machines in 1..=56 {
            assert!(part.allowed(56, machines, now) * machines <= 56);
        }
        // Also if nobody knows how many there are.
        assert_eq!(part.allowed(56, 0, now), 56);
    }

    #[test]
    fn what_is_lent_is_never_used_by_two() {
        let start = Instant::now();
        let (mut reader, mut writer) = (Part::default(), Part::default());
        let total = |reader: &Part, writer: &Part, at| {
            reader.allowed(56, 2, at) + writer.allowed(56, 2, at)
        };
        // The writer gives at once, and the reader takes it a minute later.
        writer.turn(false, &around(&[1], &[]), start);
        reader.turn(true, &around(&[], &[2]), start);
        assert_eq!(writer.allowed(56, 2, start), LOW);
        assert_eq!(reader.allowed(56, 2, start), 28);
        let later = start + REST;
        reader.turn(true, &around(&[], &[2]), later);
        assert_eq!(reader.allowed(56, 2, later), 48);
        assert_eq!(total(&reader, &writer, later), 56);
        // They lose each other: the reader stops at once, the writer waits.
        writer.turn(false, &around(&[], &[]), later);
        reader.turn(true, &around(&[], &[]), later);
        assert!(total(&reader, &writer, later) <= 56);
        assert_eq!(writer.allowed(56, 2, later), LOW);
        assert_eq!(writer.allowed(56, 2, later + REST), 28);
    }

    #[test]
    fn nobody_lends_to_two() {
        let start = Instant::now();
        let mut writer = Part::default();
        writer.turn(false, &around(&[1, 3], &[]), start);
        assert_eq!(writer.to, Some(id(1)));
        // The first one is gone. The other has to wait until that one surely stopped.
        writer.turn(false, &around(&[3], &[]), start);
        assert_eq!(writer.to, None);
        writer.turn(false, &around(&[3], &[]), start + REST);
        assert_eq!(writer.to, Some(id(3)));
        // Whoever reads itself keeps its part.
        writer.turn(true, &around(&[3], &[]), start + REST);
        assert_eq!(writer.to, None);
    }
}
