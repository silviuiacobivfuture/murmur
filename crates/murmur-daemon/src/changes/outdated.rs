//! Machines whose murmur is too old for a change.

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_proto::{ApprovalOf, Change, NamedChange};

use crate::hub::Hub;

/// The first version that knows settings of rooms.
const KNOWS_ROOMS: (u64, u64) = (0, 5);

/// Machines that go on as before, since their murmur knows no settings of rooms.
pub(super) fn outdated(hub: &Hub, engine: &Engine, change: &NamedChange) -> Vec<String> {
    let is_of_room = matches!(
        change,
        Change::Include { .. }
            | Change::Approval {
                of: ApprovalOf::Room,
                ..
            }
    );
    let is_old = |(id, _): &(MachineId, Label)| {
        let facts = hub.fleet.of(*id);
        facts.is_some_and(|facts| is_older(&facts.version, hub.fleet.version()))
            && engine.is_same_human(*id)
    };
    let machines = engine.machines().into_iter().filter(|_| is_of_room);
    let old = machines.filter(is_old);
    old.map(|(_, name)| format!("{name} needs an update before this counts there."))
        .collect()
}

/// Whether a machine has another version than this one, and one that is too old.
fn is_older(version: &str, own: &str) -> bool {
    let mut parts = version.split('.').map(|part| part.parse::<u64>().ok());
    let version_of = (parts.next().flatten(), parts.next().flatten());
    version != own && matches!(version_of, (Some(a), Some(b)) if (a, b) < KNOWS_ROOMS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_versions_before_rooms_had_settings_are_too_old() {
        for (version, own, expected) in [
            ("0.4.0", "0.5.0", true),
            ("0.2.0", "0.3.1", true),
            ("0.3.1", "0.3.1", false),
            ("0.5.0", "0.5.1", false),
            ("1.0.0", "0.5.0", false),
            ("later", "0.5.0", false),
        ] {
            assert_eq!(is_older(version, own), expected, "{version}");
        }
    }
}
