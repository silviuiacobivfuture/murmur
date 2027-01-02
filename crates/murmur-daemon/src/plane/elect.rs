//! Which machine reads the tasks for all others in a room. There is no main one: who
//! begins says so, and goes on until it is gone. Then the next one begins.
//!
//! Two that do not see each other both read. That costs requests, and nothing else:
//! reading changes nothing in Plane. Every machine writes, see `asker`.

use std::time::Duration;

use murmur_core::MachineId;
use murmur_proto::is_same_version;

use crate::{hub::Hub, main_role::reach};

/// Who reads, as seen from here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Elected {
    Own,
    Other(MachineId),
    /// Somebody is about to begin.
    #[default]
    Waiting,
    /// No machine that is there has the key.
    Nobody,
}

/// One machine that is there, this one among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Seat {
    pub(super) id: MachineId,
    pub(super) has_key: bool,
    /// Since when it reads.
    pub(super) reads: Option<u64>,
    pub(super) fails: bool,
}

/// `settled`: every other machine is there, or was away for a whole lease. `quiet`: for
/// how long nobody has been reading.
pub(super) fn elect(
    seats: &[Seat],
    own: MachineId,
    settled: bool,
    (quiet, lease): (Duration, Duration),
) -> Elected {
    let mut able: Vec<_> = seats.iter().filter(|seat| seat.has_key).collect();
    if able.is_empty() {
        return match settled {
            true => Elected::Nobody,
            false => Elected::Waiting,
        };
    }
    // One that gets no answer makes place, if another may have more luck.
    if able.iter().any(|seat| !seat.fails) {
        able.retain(|seat| !seat.fails);
    }
    let reading = able.iter().filter_map(|seat| Some((seat.reads?, seat.id)));
    if let Some((_, id)) = reading.min() {
        return match id == own {
            true => Elected::Own,
            false => Elected::Other(id),
        };
    }
    able.sort_by_key(|seat| seat.id);
    let place = able.iter().position(|seat| seat.id == own);
    let place = place.and_then(|place| u32::try_from(place).ok());
    match place {
        // The ones before it may see somebody reading that this one does not.
        Some(place) if settled && quiet >= lease * place => Elected::Own,
        _ => Elected::Waiting,
    }
}

pub(super) fn is_there(hub: &Hub, machine: MachineId) -> bool {
    let facts = hub.fleet.of(machine);
    // One with another version gets no tasks.
    let is_same = facts.is_none_or(|facts| is_same_version(&facts.version, hub.fleet.version()));
    is_same && reach(hub, machine).is_there()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEASE: Duration = Duration::from_secs(15);

    fn id(number: u8) -> MachineId {
        MachineId([number; 32])
    }

    fn seat(number: u8, reads: Option<u64>) -> Seat {
        Seat {
            id: id(number),
            has_key: true,
            reads,
            fails: false,
        }
    }

    fn by(own: u8, seats: &[Seat], quiet: u64) -> Elected {
        elect(seats, id(own), true, (Duration::from_secs(quiet), LEASE))
    }

    #[test]
    fn whoever_reads_goes_on_also_if_another_comes() {
        let seats = [seat(1, None), seat(2, Some(50)), seat(3, None)];
        assert_eq!(by(1, &seats, 0), Elected::Other(id(2)));
        assert_eq!(by(2, &seats, 0), Elected::Own);
        // Two sides met again: all see the same one, which began first.
        let seats = [seat(1, Some(70)), seat(2, Some(50))];
        assert_eq!(by(1, &seats, 0), Elected::Other(id(2)));
        assert_eq!(by(2, &seats, 0), Elected::Own);
    }

    #[test]
    fn the_next_one_begins_and_never_all_at_once() {
        let seats = [seat(1, None), seat(2, None), seat(3, None)];
        assert_eq!(by(1, &seats, 0), Elected::Own);
        assert_eq!(by(2, &seats, 14), Elected::Waiting);
        // The first one does not begin, whatever its reason.
        assert_eq!(by(2, &seats, 15), Elected::Own);
        assert_eq!(by(3, &seats, 15), Elected::Waiting);
        // One is away, but not for a whole lease yet.
        let soon = elect(&seats, id(1), false, (LEASE * 9, LEASE));
        assert_eq!(soon, Elected::Waiting);
    }

    #[test]
    fn without_the_key_or_an_answer_another_one_reads() {
        let without = Seat {
            has_key: false,
            ..seat(1, Some(1))
        };
        assert_eq!(by(1, &[without], 99), Elected::Nobody);
        assert_eq!(by(2, &[without, seat(2, None)], 0), Elected::Own);
        let failing = Seat {
            fails: true,
            ..seat(1, Some(1))
        };
        assert_eq!(by(2, &[failing, seat(2, None)], 0), Elected::Own);
        assert_eq!(by(1, &[failing, seat(2, None)], 0), Elected::Waiting);
        // If nobody gets an answer, it stays as it is.
        let both = [
            failing,
            Seat {
                fails: true,
                ..seat(2, None)
            },
        ];
        assert_eq!(by(1, &both, 0), Elected::Own);
    }
}
