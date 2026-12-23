//! Who belongs to the session. Every machine derives the same answer from the
//! same log entries, whatever order they arrive in.
//!
//! - A machine is admitted by an entry of a machine that was admitted before,
//!   back to the founder.
//! - Entries a removed machine wrote after its removal count for nothing. That
//!   includes admitting or removing others. If several machines removed it, the
//!   strictest removal applies.
//! - If two machines remove each other, neither removal can be shown to be
//!   first, since a removed machine could lie about it. Both count. The same
//!   goes for one that was removed by a machine the other one admitted.
//!
//! Entries without effect are still stored and passed on. Otherwise a machine
//! that heard of the removal early would hold a different log from one that
//! heard late, and the two could disagree for ever.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{EntryId, Event};

const SUFFIX_LEN: usize = 5;
const MAX_LABEL: usize = 63;

/// When a change was made. The author and sequence number decide between equal
/// times.
pub(crate) type Moment = (Timestamp, MachineId, u64);

#[derive(Debug, Clone, Copy)]
struct Removal {
    machine: MachineId,
    last: u64,
    at: Timestamp,
}

/// The last entry that counts, and when the removal was signed.
type Cutoffs = BTreeMap<MachineId, (u64, Timestamp)>;

#[derive(Debug)]
pub(crate) struct Members {
    /// Root of trust. All other members are vouched for by a chain from here.
    founder: MachineId,
    /// Everything the log says, whether or not it counts.
    joins: BTreeMap<EntryId, MachineId>,
    removals: BTreeMap<EntryId, Removal>,
    /// Machines with a chain of entries from the founder, counted or not.
    vouched: BTreeSet<MachineId>,
    joined: BTreeSet<MachineId>,
    removed: Cutoffs,
    /// The latest name of each machine, and when it was given.
    names: BTreeMap<MachineId, (Moment, Label)>,
}

impl Members {
    pub(crate) fn new(founder: MachineId) -> Self {
        Self {
            founder,
            joins: BTreeMap::new(),
            removals: BTreeMap::new(),
            vouched: BTreeSet::new(),
            joined: BTreeSet::new(),
            removed: BTreeMap::new(),
            names: BTreeMap::new(),
        }
    }

    /// Takes note of an entry about membership. Returns whether it is one that
    /// was not known.
    pub(crate) fn learn(&mut self, id: EntryId, at: Timestamp, event: &Event) -> bool {
        let is_new = match event {
            Event::MachineJoined { machine, .. } => self.joins.insert(id, *machine).is_none(),
            Event::MachineRemoved { machine, last } => {
                let removal = Removal {
                    machine: *machine,
                    // A machine that leaves writes nothing after saying so.
                    last: if *machine == id.author {
                        id.sequence
                    } else {
                        *last
                    },
                    at,
                };
                self.removals.insert(id, removal).is_none()
            }
            _ => false,
        };
        if is_new {
            self.derive();
        }
        is_new
    }

    /// Assuming that no removal counts, more removals seem valid than are, so
    /// the cutoffs are too strict. Assuming those, too few seem valid. Repeating
    /// this closes in from both sides. What stays open is a removal whose
    /// author is removed by the very machine it removes, and it counts.
    fn derive(&mut self) {
        let mut lenient = Cutoffs::new();
        let strict = loop {
            let strict = self.cutoffs(&lenient);
            let next = self.cutoffs(&strict);
            if next == lenient {
                break strict;
            }
            lenient = next;
        };
        self.joined = self.reachable(&strict);
        self.vouched = self.reachable(&Cutoffs::new());
        self.removed = strict;
    }

    /// Machines admitted by a chain of entries from the founder within `limits`.
    fn reachable(&self, limits: &Cutoffs) -> BTreeSet<MachineId> {
        let mut found = BTreeSet::new();
        let mut visited = BTreeSet::from([self.founder]);
        let mut next = vec![self.founder];
        while let Some(author) = next.pop() {
            let last = limits.get(&author).map_or(u64::MAX, |(last, _)| *last);
            let id = |sequence| EntryId { author, sequence };
            for machine in self.joins.range(id(0)..=id(last)).map(|(_, m)| *m) {
                found.insert(machine);
                if visited.insert(machine) {
                    next.push(machine);
                }
            }
        }
        found
    }

    /// The cutoffs set by all removals that count if `limits` apply.
    fn cutoffs(&self, limits: &Cutoffs) -> Cutoffs {
        let admitted = self.reachable(limits);
        let mut cutoffs = Cutoffs::new();
        for (id, removal) in &self.removals {
            let counts = (id.author == self.founder || admitted.contains(&id.author))
                && limits
                    .get(&id.author)
                    .is_none_or(|(last, _)| id.sequence <= *last);
            if counts {
                let (last, at) = cutoffs
                    .entry(removal.machine)
                    .or_insert((removal.last, removal.at));
                *last = removal.last.min(*last);
                *at = removal.at.min(*at);
            }
        }
        cutoffs
    }

    /// Forgets names, before all entries are applied again.
    pub(crate) fn clear_names(&mut self) {
        self.names.clear();
    }

    pub(crate) fn rename(&mut self, machine: MachineId, at: Moment, name: Label) {
        if self.names.get(&machine).is_none_or(|(held, _)| *held < at) {
            self.names.insert(machine, (at, name));
        }
    }

    pub(crate) fn named_at(&self, machine: MachineId) -> Option<Timestamp> {
        self.names.get(&machine).map(|((at, ..), _)| *at)
    }

    pub(crate) fn contains(&self, machine: MachineId) -> bool {
        self.joined.contains(&machine) && !self.is_removed(machine)
    }

    pub(crate) fn is_removed(&self, machine: MachineId) -> bool {
        self.removed.contains_key(&machine)
    }

    pub(crate) fn removed_machines(&self) -> impl Iterator<Item = MachineId> + '_ {
        self.removed.keys().copied()
    }

    pub(crate) fn removed_at(&self, machine: MachineId) -> Option<Timestamp> {
        self.removed.get(&machine).map(|(_, at)| *at)
    }

    /// Whether entries by `author` are stored at all.
    pub(crate) fn is_vouched(&self, author: MachineId) -> bool {
        author == self.founder || self.vouched.contains(&author)
    }

    /// The last entry of `author` that counts.
    pub(crate) fn limit(&self, author: MachineId) -> u64 {
        if author != self.founder && !self.joined.contains(&author) {
            return 0;
        }
        self.removed
            .get(&author)
            .map_or(u64::MAX, |(last, _)| *last)
    }

    pub(crate) fn counts(&self, id: EntryId) -> bool {
        id.sequence <= self.limit(id.author)
    }

    /// The machine an entry vouches for, if it does.
    pub(crate) fn vouches_for(&self, id: EntryId) -> Option<MachineId> {
        self.joins.get(&id).copied()
    }

    /// Whether someone who has `seen` this much stores entries by `author`.
    pub(crate) fn known_after(&self, author: MachineId, seen: impl Fn(MachineId) -> u64) -> bool {
        author == self.founder
            || seen(author) > 0
            || self
                .joins
                .iter()
                .any(|(id, machine)| *machine == author && seen(id.author) >= id.sequence)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = MachineId> + '_ {
        self.joined
            .iter()
            .copied()
            .filter(|id| !self.is_removed(*id))
    }

    /// The name shown and used in addresses. If two machines chose the same
    /// name, the first keeps it and the other gets part of its key appended.
    pub(crate) fn name(&self, machine: MachineId) -> Option<Label> {
        let ((at, ..), name) = self.names.get(&machine)?;
        let taken = self.iter().any(|other| {
            self.names
                .get(&other)
                .is_some_and(|((o_at, ..), held)| held == name && (o_at, other) < (at, machine))
        });
        if !taken {
            return Some(name.clone());
        }
        let base = &name.as_str()[..name.as_str().len().min(MAX_LABEL - SUFFIX_LEN)];
        let [a, b, ..] = machine.0;
        format!("{base}-{a:02x}{b:02x}").parse().ok()
    }

    pub(crate) fn find(&self, name: &Label) -> Option<MachineId> {
        self.iter().find(|&id| self.name(id).as_ref() == Some(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: MachineId = MachineId([1; 32]);
    const B: MachineId = MachineId([2; 32]);
    const C: MachineId = MachineId([3; 32]);
    const D: MachineId = MachineId([4; 32]);

    fn at(millis: u64) -> Timestamp {
        Timestamp { millis, counter: 0 }
    }

    fn id(author: MachineId, sequence: u64) -> EntryId {
        EntryId { author, sequence }
    }

    fn join(machine: MachineId) -> Event {
        let name = "x".parse().unwrap();
        Event::MachineJoined { machine, name }
    }

    fn remove(machine: MachineId, last: u64) -> Event {
        Event::MachineRemoved { machine, last }
    }

    /// The outcome, checked to be the same for the reverse order.
    fn members(entries: &[(EntryId, Event)]) -> Members {
        let build = |entries: &mut dyn Iterator<Item = &(EntryId, Event)>| {
            let mut members = Members::new(A);
            for (id, event) in entries {
                members.learn(*id, at(id.sequence), event);
            }
            members
        };
        let one = build(&mut entries.iter());
        let two = build(&mut entries.iter().rev());
        assert_eq!((&one.joined, &one.removed), (&two.joined, &two.removed));
        one
    }

    fn list(members: &Members) -> Vec<MachineId> {
        members.iter().collect()
    }

    #[test]
    fn same_names_resolve_identically_in_any_order() {
        let laptop: Label = "laptop".parse().unwrap();
        let mut members = members(&[(id(A, 1), join(A)), (id(A, 2), join(B))]);
        members.rename(A, (at(9), A, 1), laptop.clone());
        members.rename(B, (at(5), A, 2), laptop.clone());
        assert_eq!(members.name(B), Some(laptop.clone()));
        assert_eq!(members.name(A).unwrap().as_str(), "laptop-0101");
        assert_eq!(members.find(&laptop), Some(B));
    }

    #[test]
    fn removal_beats_rejoining_and_keeps_earlier_entries() {
        let members = members(&[
            (id(A, 1), join(A)),
            (id(A, 2), join(B)),
            (id(A, 3), remove(B, 4)),
            (id(A, 4), join(B)),
        ]);
        assert!(!members.contains(B));
        assert!(members.counts(id(B, 4)) && !members.counts(id(B, 5)));
    }

    #[test]
    fn a_removed_machine_can_neither_admit_nor_remove() {
        let members = members(&[
            (id(A, 1), join(A)),
            (id(A, 2), join(B)),
            (id(A, 3), join(C)),
            (id(A, 4), remove(B, 1)),
            (id(B, 2), join(D)),
            (id(B, 3), remove(C, 0)),
            (id(D, 1), remove(C, 0)),
            // It cannot allow itself more either.
            (id(B, 4), remove(B, 99)),
        ]);
        assert_eq!(list(&members), [A, C]);
        assert_eq!(members.limit(B), 1);
    }

    #[test]
    fn machines_that_remove_each_other_are_both_removed() {
        let members = members(&[
            (id(A, 1), join(A)),
            (id(A, 2), join(B)),
            (id(A, 3), join(C)),
            (id(A, 4), remove(B, 0)),
            (id(B, 1), remove(A, 3)),
        ]);
        assert_eq!(list(&members), [C]);
    }

    #[test]
    fn an_accomplice_gains_nothing_by_removing_the_remover() {
        let members = members(&[
            (id(A, 1), join(A)),
            (id(A, 2), join(B)),
            (id(A, 3), join(C)),
            (id(A, 4), remove(B, 0)),
            (id(B, 1), join(D)),
            (id(D, 1), remove(A, 3)),
        ]);
        assert_eq!(list(&members), [C]);
    }

    #[test]
    fn the_founder_can_be_removed() {
        let members = members(&[
            (id(A, 1), join(A)),
            (id(A, 2), join(B)),
            (id(B, 1), join(C)),
            (id(B, 2), remove(A, 2)),
            (id(A, 3), join(D)),
        ]);
        assert_eq!(list(&members), [B, C]);
    }
}
