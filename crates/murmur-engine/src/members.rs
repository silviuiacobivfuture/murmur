//! Who belongs to the room. Every machine derives the same answer from the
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
//! - A machine belongs to the room's owner, or to a Human who was invited.
//!   One that an invited Human's machine admits belongs to that Human too.
//!   `humans` explains how that is found out.
//! - A machine of an invited Human can only remove machines of the same Human.
//!
//! Entries without effect are still stored and passed on. Otherwise a machine
//! that heard of the removal early would hold a different log from one that
//! heard late, and the two could disagree for ever.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{EntryId, Event, HumanId};

use crate::humans::{self, Humans};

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
    /// Whose machine it is, as said by the one that admits it.
    claims: BTreeMap<EntryId, (MachineId, HumanId)>,
    /// Machines with a chain of entries from the founder, counted or not.
    vouched: BTreeSet<MachineId>,
    /// With the Human each belongs to. `None` is the owner.
    joined: Humans,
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
            claims: BTreeMap::new(),
            vouched: BTreeSet::new(),
            joined: Humans::new(),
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
            Event::MachineOf { machine, human } => {
                self.claims.insert(id, (*machine, *human)).is_none()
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
    ///
    /// Whose machine it is can depend on removals too, so in contrived cases
    /// this could go round in circles. After as many rounds as there are
    /// removals it ends with the strict side, which is the same everywhere.
    fn derive(&mut self) {
        let mut lenient = self.founding();
        let mut strict = self.cutoffs(&lenient);
        for _ in 0..=self.removals.len() {
            let next = self.cutoffs(&strict);
            if next == lenient {
                break;
            }
            lenient = next;
            strict = self.cutoffs(&lenient);
        }
        self.joined = self.reachable(&strict);
        self.vouched = self.reachable(&Cutoffs::new()).into_keys().collect();
        self.removed = strict;
    }

    /// Machines admitted by a chain of entries from the founder within `limits`.
    fn reachable(&self, limits: &Cutoffs) -> Humans {
        let last = |author| limits.get(&author).map_or(u64::MAX, |(last, _)| *last);
        humans::find(self.founder, &self.joins, &self.claims, last)
    }

    /// The removals with which a room from a backup begins: right after the founder joined
    /// and admitted the founder of before. They always count, so those machines cannot
    /// remove the new founder. Nobody can add such a removal later, also not with a stolen
    /// key, since each place in the log of a machine is taken once.
    fn founding(&self) -> Cutoffs {
        let own = |id: &EntryId| id.author == self.founder;
        let mut cutoffs = Cutoffs::new();
        // Both are in the order of the log.
        let mut joins = self.joins.iter().filter(|(id, _)| own(id));
        let (Some((first, itself)), Some((second, _))) = (joins.next(), joins.next()) else {
            return cutoffs;
        };
        let removals = self.removals.iter().filter(|(id, _)| own(id));
        if *itself != self.founder || second.sequence != first.sequence + 1 {
            return cutoffs;
        }
        for (next, (id, removal)) in (second.sequence + 1..).zip(removals) {
            if id.sequence != next || removal.machine == self.founder {
                break;
            }
            cutoffs.insert(removal.machine, (removal.last, removal.at));
        }
        cutoffs
    }

    /// The cutoffs set by all removals that count if `limits` apply.
    fn cutoffs(&self, limits: &Cutoffs) -> Cutoffs {
        let admitted = self.reachable(limits);
        let human = |machine| match admitted.get(&machine) {
            Some(human) => Some(*human),
            None => (machine == self.founder).then_some(None),
        };
        let mut cutoffs = self.founding();
        for (id, removal) in &self.removals {
            let in_time = limits
                .get(&id.author)
                .is_none_or(|(last, _)| id.sequence <= *last);
            let counts = match human(id.author) {
                Some(None) => in_time,
                Some(own) => {
                    in_time && (id.author == removal.machine || human(removal.machine) == Some(own))
                }
                None => false,
            };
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
        self.joined.contains_key(&machine) && !self.is_removed(machine)
    }

    /// Who a machine belongs to. `None` is the owner of the room. One that
    /// is not known counts as nobody's.
    pub(crate) fn human(&self, machine: MachineId) -> Option<Option<HumanId>> {
        match self.joined.get(&machine) {
            Some(human) => Some(*human),
            None => (machine == self.founder).then_some(None),
        }
    }

    /// Whether a machine has said itself whom it belongs to.
    pub(crate) fn has_declared(&self, machine: MachineId) -> bool {
        let mut claims = self.claims.iter();
        claims.any(|(id, (about, _))| id.author == machine && *about == machine)
    }

    /// Whether both belong to the same Human, who decides about both.
    pub(crate) fn same_human(&self, one: MachineId, other: MachineId) -> bool {
        let human = self.human(one);
        // A machine may not have read yet that it was admitted.
        one == other || human.is_some() && human == self.human(other)
    }

    /// Whether the room has machines of invited Humans, now or before.
    pub(crate) fn has_guests(&self) -> bool {
        self.joined.values().any(Option::is_some)
    }

    /// To notice when it changes whose machine is whose.
    pub(crate) fn humans(&self) -> Humans {
        self.joined.clone()
    }

    pub(crate) fn is_owners(&self, machine: MachineId) -> bool {
        self.human(machine) == Some(None)
    }

    pub(crate) fn is_removed(&self, machine: MachineId) -> bool {
        self.removed.contains_key(&machine)
    }

    /// How often it was removed by itself, or by one that may do that. Also if it does
    /// not count any more, since that one was removed before.
    pub(crate) fn removals_of(&self, machine: MachineId) -> usize {
        let all = self.removals.iter();
        let may = |by| self.is_owners(by) || self.same_human(by, machine);
        all.filter(|(id, removal)| removal.machine == machine && may(id.author))
            .count()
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
        if author != self.founder && !self.joined.contains_key(&author) {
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
            .keys()
            .copied()
            .filter(|id| !self.is_removed(*id))
    }

    /// The name shown and used in addresses. If two machines of a Human have the
    /// same name, the first keeps it and the other gets part of its key
    /// appended. Between Humans the time does not decide, since its author
    /// chooses it: the owner's machines keep their names and the others do not,
    /// so nobody can receive what is meant for a machine of somebody else.
    pub(crate) fn name(&self, machine: MachineId) -> Option<Label> {
        let ((at, ..), name) = self.names.get(&machine)?;
        let human = self.human(machine).flatten();
        let taken = self.iter().any(|other| {
            let same = self.names.get(&other).filter(|(_, held)| held == name);
            same.is_some_and(|((o_at, ..), _)| match self.human(other).flatten() {
                theirs if theirs == human => (o_at, other) < (at, machine),
                _ => human.is_some(),
            })
        });
        if !taken {
            return Some(name.clone());
        }
        let [a, b, ..] = machine.0;
        with_suffix(name, a, b)
    }

    pub(crate) fn find(&self, name: &Label) -> Option<MachineId> {
        let named = |&id: &MachineId| self.name(id).as_ref() == Some(name);
        let found: Vec<_> = self.iter().filter(named).collect();
        // Somebody may have chosen the name that another one got a suffix for.
        let owners = found.iter().find(|id| self.is_owners(**id));
        owners.or(found.first()).copied().filter(|first| {
            self.is_owners(*first) || found.iter().all(|id| self.same_human(*id, *first))
        })
    }
}

pub(crate) fn with_suffix(name: &Label, a: u8, b: u8) -> Option<Label> {
    let base = &name.as_str()[..name.as_str().len().min(MAX_LABEL - SUFFIX_LEN)];
    format!("{base}-{a:02x}{b:02x}").parse().ok()
}

#[cfg(test)]
mod tests;
