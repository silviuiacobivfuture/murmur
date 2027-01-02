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

const BO: HumanId = HumanId(B);
const CY: HumanId = HumanId(C);

fn of(machine: MachineId, human: HumanId) -> Event {
    Event::MachineOf { machine, human }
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

/// As a room from a backup begins: D goes on for A, B and C.
#[test]
fn nobody_of_before_can_remove_the_new_founder() {
    let removed = |from: u64| {
        members(&[
            (id(A, 1), join(A)),
            (id(A, 2), join(B)),
            (id(A, from), remove(B, 7)),
            (id(A, from + 1), remove(C, 9)),
            (id(B, 8), remove(A, 0)),
            (id(B, 9), join(D)),
            (id(C, 10), remove(A, 0)),
        ])
    };
    assert_eq!(list(&removed(3)), [A]);
    // Later removals are judged as all others, since a stolen key can write them.
    assert!(!removed(4).contains(A));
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

#[test]
fn machines_of_an_invited_human_admit_only_for_that_human() {
    let members = members(&[
        (id(A, 1), join(A)),
        (id(A, 2), of(B, BO)),
        (id(A, 3), join(B)),
        // Neither silence nor a claim makes it anyone else's.
        (id(B, 1), join(C)),
        (id(B, 2), of(D, CY)),
        (id(B, 3), join(D)),
        // Nor can it take a machine over, or make itself the owner's.
        (id(B, 4), of(A, BO)),
        (id(B, 5), join(A)),
        (id(B, 6), join(B)),
    ]);
    assert_eq!(list(&members), [A, B, C, D]);
    assert!(members.is_owners(A));
    for machine in [B, C, D] {
        assert_eq!(members.human(machine), Some(Some(BO)));
    }
}

#[test]
fn an_invited_human_removes_only_their_own_machines() {
    let start = [
        (id(A, 1), join(A)),
        (id(A, 2), join(C)),
        (id(A, 3), of(B, BO)),
        (id(A, 4), join(B)),
        (id(B, 1), join(D)),
        (id(B, 2), remove(A, 0)),
        (id(B, 3), remove(C, 0)),
    ];
    assert_eq!(list(&members(&start)), [A, B, C, D]);
    let removed = |entry| list(&members(&[start.as_slice(), &[entry]].concat()));
    assert_eq!(removed((id(B, 4), remove(D, 0))), [A, B, C]);
    assert_eq!(removed((id(A, 5), remove(D, 0))), [A, B, C]);
    assert_eq!(removed((id(B, 4), remove(B, 0))), [A, C, D]);
}

/// A stolen machine of the owner and an invited Human work together. The stolen
/// one could remove A by itself, so both are out, as always when machines remove
/// each other. The guest stays a guest.
#[test]
fn a_removed_machine_cannot_make_a_guest_the_owner() {
    let members = members(&[
        (id(A, 1), join(A)),
        (id(A, 2), join(C)),
        (id(A, 3), of(B, BO)),
        (id(A, 4), join(B)),
        (id(A, 5), remove(C, 0)),
        (id(C, 1), join(B)),
        (id(B, 1), remove(A, 4)),
    ]);
    assert_eq!(list(&members), [B]);
    assert_eq!(members.human(B), Some(Some(BO)));
}

/// Not even the owner can add a machine in the name of an invited Human.
#[test]
fn each_invitation_makes_a_new_human() {
    let members = members(&[
        (id(A, 1), of(B, BO)),
        (id(A, 2), join(B)),
        (id(A, 3), of(D, BO)),
        (id(A, 4), join(D)),
    ]);
    assert_eq!(members.human(D), Some(Some(HumanId(D))));
    assert!(!members.same_human(B, D));
}

#[test]
fn an_invited_human_cannot_take_over_a_machine_of_another() {
    let start = [
        (id(A, 1), of(B, BO)),
        (id(A, 2), join(B)),
        (id(A, 3), of(C, CY)),
        (id(A, 4), join(C)),
    ];
    // Whoever has the lower ID, once the machine has said whose it is.
    for (owner, thief) in [(B, C), (C, B)] {
        let taken = [
            (id(owner, 1), join(D)),
            (id(D, 1), of(D, HumanId(owner))),
            (id(thief, 1), join(D)),
        ];
        let members = members(&[start.as_slice(), &taken].concat());
        assert_eq!(members.human(D), Some(Some(HumanId(owner))));
    }
    // Saying so does not make it anyone's.
    let claimed = [(id(D, 1), of(D, BO))];
    assert_eq!(
        list(&members(&[start.as_slice(), &claimed].concat())),
        [B, C]
    );
}

/// Otherwise the owner could decide about the agents of a guest after all.
#[test]
fn the_owner_cannot_turn_a_guest_into_one_of_their_machines() {
    let members = members(&[
        (id(A, 1), of(B, BO)),
        (id(A, 2), join(B)),
        (id(B, 1), of(B, BO)),
        (id(A, 3), join(B)),
        (id(A, 4), join(C)),
        (id(C, 1), join(B)),
    ]);
    assert_eq!(members.human(B), Some(Some(BO)));
    assert_eq!(members.human(C), Some(None));
}
