//! Whether another machine gets the key. Who stands in for the main machine is in the
//! log, and any of the Human's machines can write there, also one that somebody took
//! over. So whoever has the key hands it over only after the Human said so here: by
//! naming the machine on this one, or by a yes to an entry that only this one shows.

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_proto::{Author, Change, ChangeInfo, EntryId, Outcome, Refused};

use super::keep;
use crate::{
    DaemonError, changes,
    clients::By,
    hub::{Hub, lock},
};

/// No entry of a log has this number, so it stands for the machine alone.
const NUMBER: u64 = 0;

pub(crate) fn is_grant(id: EntryId) -> bool {
    id.sequence == NUMBER
}

/// Each machine that waits for the key, as a change that waits for the Human.
pub(crate) fn waiting(hub: &Hub, engine: &Engine) -> Result<Vec<ChangeInfo>, DaemonError> {
    let (at, kept) = keep::read(engine)?;
    let waiting = keep::waiting(engine, &kept, &lock(&hub.plane.live).keepers);
    let machines = engine.machines();
    let info = |id: MachineId| {
        let (_, name) = machines.iter().find(|(known, _)| *known == id)?;
        Some(ChangeInfo {
            id: EntryId {
                author: id,
                sequence: NUMBER,
            },
            by: Author::Somebody,
            machine: name.clone(),
            at,
            why: String::new(),
            change: Some(Change::PlaneKey {
                machine: name.clone(),
            }),
            outcome: Some(Outcome {
                flows: Vec::new(),
                members: Vec::new(),
                loosens: true,
                notes: Vec::new(),
                // A yes for one key is none for the next.
                guarded: true,
                seen: format!("{name} {at}"),
            }),
            blocked: None,
        })
    };
    Ok(waiting.into_iter().filter_map(info).collect())
}

pub(crate) fn answer(
    hub: &Hub,
    by: &By,
    (id, allow): (EntryId, bool),
    seen: &str,
) -> Result<(), DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        let mut all = waiting(hub, engine)?.into_iter();
        let info = all.find(|info| info.id == id);
        let outcome = info.and_then(|info| info.outcome);
        let outcome = outcome.ok_or(Refused::ChangeUnknown)?;
        if allow {
            changes::check_yes(engine, by, &outcome)?;
            if outcome.seen != seen {
                return Err(Refused::ChangeOutdated.into());
            }
        }
        keep::decide(engine, id.author, allow)
    })?;
    hub.changed();
    hub.plane.poke.notify_one();
    Ok(())
}

/// The Human named these machines here, which counts as their yes. `guard` asked for
/// the PIN of this room, if it has one. The yes for those that are `gone` ends now: the
/// next look at the order may come only after one of them is back in it.
pub(crate) fn named(hub: &Hub, names: &[Label], gone: &[Label]) -> Result<(), DaemonError> {
    if names.is_empty() && gone.is_empty() {
        return Ok(());
    }
    hub.with(|active| {
        let engine = &active.engine;
        for (id, name) in engine.machines() {
            if names.contains(&name) && engine.is_same_human(id) {
                keep::decide(engine, id, true)?;
            }
            if gone.contains(&name) {
                keep::forget(engine, &[id], &[])?;
            }
        }
        Ok::<_, DaemonError>(())
    })?;
    hub.changed();
    Ok(())
}
