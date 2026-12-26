//! Finds out which Human each machine belongs to.
//!
//! Like membership, the answer must depend only on which entries there are, not
//! on the order they arrive in or on times that a machine could make up:
//!
//! 1. The founder is the owner's. So is every machine that one of the owner's
//!    admits without saying that it is an invited Human's.
//! 2. One that is admitted as an invited Human's is the first of that Human, who
//!    has its key as ID. The owner cannot add another one in their name.
//! 3. Whatever a machine of an invited Human admits is that Human's too.
//!
//! An earlier rule beats a later one, so an invited Human can never take over a
//! machine of the owner. Each machine of an invited Human says itself whom it
//! belongs to, as soon as it has joined. From then on only an admission that
//! agrees counts, so that neither the owner nor another guest can take it over
//! and decide in that Human's place. If a machine that has said nothing was admitted by two
//! Humans, the lower ID counts.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::MachineId;
use murmur_proto::{EntryId, HumanId};

/// The admitted machines. `None` is the owner of the session.
pub(crate) type Humans = BTreeMap<MachineId, Option<HumanId>>;

/// `last` is the last entry of a machine that counts.
pub(crate) fn find(
    founder: MachineId,
    joins: &BTreeMap<EntryId, MachineId>,
    claims: &BTreeMap<EntryId, (MachineId, HumanId)>,
    last: impl Fn(MachineId) -> u64,
) -> Humans {
    let span = |author| {
        let id = |sequence| EntryId { author, sequence };
        id(0)..=id(last(author))
    };
    let is_invited = |id: EntryId, machine: MachineId| {
        let first = EntryId { sequence: 0, ..id };
        let mut said = claims.range(first..id);
        said.any(|(_, (about, _))| *about == machine)
    };
    let own_word = |machine: MachineId| {
        let mut said = claims.range(span(machine));
        said.find(|(_, (about, _))| *about == machine)
            .map(|(_, (_, human))| *human)
    };

    let mut found = Humans::new();
    let mut invited: BTreeMap<MachineId, HumanId> = BTreeMap::new();
    let mut visited = BTreeSet::from([founder]);
    let mut next = vec![founder];
    while let Some(author) = next.pop() {
        for (id, machine) in joins.range(span(author)) {
            let human = HumanId(*machine);
            match own_word(*machine) {
                word if is_invited(*id, *machine) => {
                    if word.is_none_or(|word| word == human) {
                        invited.insert(*machine, human);
                    }
                    continue;
                }
                Some(_) => continue,
                None => {}
            }
            found.insert(*machine, None);
            if visited.insert(*machine) {
                next.push(*machine);
            }
        }
    }

    // One step away from the owner's machines at a time, so that the order of
    // machines within a step does not matter.
    while !invited.is_empty() {
        invited.retain(|machine, _| !visited.contains(machine));
        let mut further: BTreeMap<MachineId, HumanId> = BTreeMap::new();
        for (machine, human) in &invited {
            visited.insert(*machine);
            found.insert(*machine, Some(*human));
        }
        for (author, human) in &invited {
            for (_, machine) in joins.range(span(*author)) {
                if own_word(*machine).is_some_and(|word| word != *human) {
                    continue;
                }
                let known = further.entry(*machine).or_insert(*human);
                *known = (*human).min(*known);
            }
        }
        invited = further;
    }
    found
}
