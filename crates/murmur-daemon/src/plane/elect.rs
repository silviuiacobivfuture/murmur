//! Which machine asks Plane, see `asker`.

use murmur_core::MachineId;
use murmur_proto::is_same_version;

use crate::{hub::Hub, main_role::reach};

/// Who asks Plane, as seen from here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Elected {
    Own,
    Other(MachineId),
    /// One is away, but not for long enough.
    #[default]
    Waiting,
    /// None of those that should have the key is there with it.
    Nobody,
}

/// The first that is there. `None` for a machine that is away for less than it
/// takes to count as gone.
pub(super) fn elect(
    keepers: &[MachineId],
    own: MachineId,
    has_key: bool,
    mut is_gone: impl FnMut(MachineId) -> Option<bool>,
) -> Elected {
    for id in keepers {
        match is_gone(*id) {
            _ if *id == own && has_key => return Elected::Own,
            // It gets the key from another one.
            _ if *id == own => {}
            Some(false) => return Elected::Other(*id),
            None => return Elected::Waiting,
            Some(true) => {}
        }
    }
    Elected::Nobody
}

pub(super) fn is_there(hub: &Hub, machine: MachineId) -> bool {
    let facts = hub.fleet.of(machine);
    // One with another version gets neither the key nor the tasks.
    let is_same =
        facts.is_none_or(|facts| is_same_version(&facts.version, env!("CARGO_PKG_VERSION")));
    is_same && reach(hub, machine).is_there()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_that_is_there_asks() {
        let id = |n: u8| MachineId([n; 32]);
        let keepers = [id(1), id(2), id(3)];
        let gone = |list: &'static [(u8, Option<bool>)]| {
            move |machine: MachineId| {
                let mut all = list.iter();
                all.find(|(n, _)| id(*n) == machine).and_then(|(_, is)| *is)
            }
        };
        let own = |list, has_key| elect(&keepers, id(2), has_key, gone(list));
        assert_eq!(own(&[(1, Some(false))], true), Elected::Other(id(1)));
        // It is away, but perhaps only restarts.
        assert_eq!(own(&[(1, None)], true), Elected::Waiting);
        assert_eq!(own(&[(1, Some(true))], true), Elected::Own);
        // Without the key the next one asks, if it is there.
        let others: &[_] = &[(1, Some(true)), (3, Some(false))];
        assert_eq!(own(others, false), Elected::Other(id(3)));
        let nobody: &[_] = &[(1, Some(true)), (3, Some(true))];
        assert_eq!(own(nobody, false), Elected::Nobody);
        // One that nobody named never asks, whatever it has.
        let stranger = elect(&keepers, id(9), true, gone(nobody));
        assert_eq!(stranger, Elected::Waiting);
        assert_eq!(elect(&[], id(1), true, |_| None), Elected::Nobody);
    }
}
