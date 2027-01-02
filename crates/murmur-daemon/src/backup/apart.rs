//! Two copies of a room that do not know each other. A room that went on from a backup is
//! another one than the same room on a machine of before. If that machine is found later and
//! becomes one of the Human's again, both have a room with one name and one ID, and nothing
//! passes between them. Nobody could see why, so murmur says it.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use murmur_core::MachineId;

use crate::{
    BackupError, DaemonError,
    house::House,
    hub::lock,
    own::{self, rooms_of},
};

/// The entry that lets a machine in can be on its way for a while.
const SETTLED: Duration = Duration::from_secs(10 * 60);

/// What was seen of a machine and a room: since when, and whether the Human was told.
pub(super) type Seen = HashMap<(MachineId, [u8; 16]), (Instant, bool)>;

pub(super) fn look(house: &House) -> Result<(), DaemonError> {
    let Some(group) = house.own.group() else {
        return Ok(());
    };
    let known = group.with(|active| rooms_of(&active.engine))?;
    let mut apart = Vec::new();
    for room in house.rooms() {
        let Some((id, name)) = room.hub.room().filter(|_| !room.hub.is_removed()) else {
            continue;
        };
        for (machine, key) in known.iter().filter_map(|(machine, room, key)| {
            (*room == id && *machine != group.key.id()).then_some((*machine, *key))
        }) {
            let is_in = |active: &mut crate::hub::Active| {
                Ok::<_, DaemonError>(active.engine.is_member(key))
            };
            if !room.hub.with(is_in)? && !own::is_gone(&group, machine) {
                apart.push((machine, id, name.clone()));
            }
        }
    }
    let mut seen = lock(&house.own.backup.apart);
    seen.retain(|key, _| apart.iter().any(|(machine, id, _)| (*machine, *id) == *key));
    for (machine, id, room) in apart {
        let (since, is_told) = seen
            .entry((machine, id))
            .or_insert_with(|| (Instant::now(), false));
        if *is_told || since.elapsed() < SETTLED {
            continue;
        }
        *is_told = true;
        if let Some(machine) = group.machine_name(machine) {
            house
                .first()
                .hub
                .problem(&BackupError::Apart { room, machine }.into());
        }
    }
    Ok(())
}
