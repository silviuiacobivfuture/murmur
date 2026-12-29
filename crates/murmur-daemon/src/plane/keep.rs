//! The key of Plane. It is kept, encrypted like the PIN's hash, by the main
//! machine and those that the Human named to stand in for it, and it is never in
//! the log, since the log cannot forget.
//!
//! - The latest change wins, as for the PIN. Each has a stamp.
//! - It goes only to machines that should have it. A machine that got it from the
//!   Human but is none of them passes it on, and deletes it once one of them says
//!   that it has it. The same happens to one that no longer stands in.
//! - Which machines should have it is in the log, where each of the Human's machines
//!   can write, also one that somebody took over. So the Human says so once more on a
//!   machine that has the key, and that is kept here and not in the log.
//! - Whoever it was given to is noted. When such a machine is removed, the Human
//!   learns that they need a new key.

use std::collections::BTreeSet;

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_pair::PairError;
use murmur_proto::{PlaneKey, SharedSecret};
use serde::{Deserialize, Serialize};

use crate::{
    DaemonError,
    hub::{Hub, now},
    shared::{self, MAX_AHEAD, Stamped},
};

const KEPT: &str = "plane";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum What {
    /// Nobody ever said anything about Plane.
    #[default]
    Nothing,
    /// Other machines have the key.
    Elsewhere,
    Here(PlaneKey),
    /// Plane was disconnected.
    Off,
}

impl What {
    /// Decides between two with the same stamp.
    fn rank(&self) -> u8 {
        match self {
            Self::Nothing => 0,
            Self::Elsewhere => 1,
            Self::Here(_) => 2,
            Self::Off => 3,
        }
    }

    pub(super) fn key(&self) -> Option<&PlaneKey> {
        match self {
            Self::Here(key) => Some(key),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Kept {
    pub(super) what: What,
    /// Other machines that had this very key, with their names then.
    holders: Vec<(MachineId, String)>,
    /// Machines that the Human let have it, here.
    #[serde(default)]
    granted: BTreeSet<MachineId>,
    /// The same as whoever gave this very key says. It ends with that key, or a
    /// machine that sends a false one could choose who gets the next.
    #[serde(default)]
    passed: BTreeSet<MachineId>,
    #[serde(default)]
    refused: BTreeSet<MachineId>,
}

impl Kept {
    pub(super) fn may_have(&self, machine: MachineId) -> bool {
        self.granted.contains(&machine) || self.passed.contains(&machine)
    }
}

/// What became of something that another machine said.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Taken {
    /// Something is different now.
    New,
    /// Whoever should have the key with this stamp has it.
    Confirmed(u64),
    Known,
    /// The clock here or there is wrong. It may be right later.
    Ahead,
}

/// It is JSON, since its parts have fields that can be left out.
pub(super) fn read(engine: &Engine) -> Result<Stamped<Kept>, DaemonError> {
    let Some((stamp, text)) = shared::load::<String>(engine, KEPT)? else {
        return Ok(Stamped::default());
    };
    // The text itself must not get into the error.
    let kept = serde_json::from_str(&text).map_err(|_| PairError::Internal)?;
    Ok((stamp, kept))
}

fn text(kept: &Kept) -> Result<String, DaemonError> {
    Ok(serde_json::to_string(kept).map_err(|_| PairError::Internal)?)
}

fn write(engine: &Engine, stamp: u64, kept: &Kept) -> Result<(), DaemonError> {
    shared::save(engine, KEPT, &(stamp, text(kept)?))
}

/// Keeps what the Human chose here, so that it wins on every machine.
pub(super) fn choose(hub: &Hub, what: What) -> Result<(), DaemonError> {
    let (_, before) = hub.with(|active| read(&active.engine))?;
    let kept = Kept {
        what,
        holders: Vec::new(),
        passed: BTreeSet::new(),
        ..before
    };
    shared::change_here(hub, KEPT, text(&kept)?)
}

/// Takes what another machine of the Human said.
pub(super) fn take(
    engine: &Engine,
    from: MachineId,
    said: &SharedSecret,
) -> Result<Taken, DaemonError> {
    let limit = now().saturating_add(MAX_AHEAD);
    if said.changed > limit {
        return Ok(Taken::Ahead);
    }
    let what = match &said.plane {
        _ if said.off => What::Off,
        Some(key) => What::Here(key.clone()),
        None => What::Elsewhere,
    };
    let (stamp, mut kept) = read(engine)?;
    let is_same = stamp == said.changed;
    // An impossible stamp here must not block all later changes.
    let is_newer = stamp > limit || (said.changed, what.rank()) > (stamp, kept.what.rank());
    if is_newer {
        let is_key = what.key().is_some();
        // What it was called, for the day when it is gone.
        let holder = name(engine, from).filter(|_| is_key);
        let before = if is_same { kept.holders } else { Vec::new() };
        let mut holders = before;
        holders.retain(|(id, _)| *id != from);
        holders.extend(holder.map(|name| (from, name)));
        let passed = match is_key {
            true => said.granted.iter().copied().chain([from]).collect(),
            false => BTreeSet::new(),
        };
        let kept = Kept {
            what,
            holders,
            passed,
            ..kept
        };
        write(engine, said.changed, &kept)?;
        return Ok(Taken::New);
    }
    // Whoever sends another key with this stamp does not have this one.
    if is_same && what.key().is_some() && kept.what == what {
        let before = kept.passed.len();
        kept.passed
            .extend(said.granted.iter().copied().chain([from]));
        let is_more = kept.passed.len() > before;
        return match hold(engine, &mut kept, from) || is_more {
            true => write(engine, stamp, &kept).map(|()| Taken::Known),
            false => Ok(Taken::Known),
        };
    }
    match is_same && what == What::Elsewhere {
        true => Ok(Taken::Confirmed(stamp)),
        false => Ok(Taken::Known),
    }
}

fn name(engine: &Engine, machine: MachineId) -> Option<String> {
    let machines = engine.machines().into_iter();
    let mut found = machines.filter(|(id, _)| *id == machine);
    found.next().map(|(_, name)| name.to_string())
}

fn hold(engine: &Engine, kept: &mut Kept, machine: MachineId) -> bool {
    if kept.holders.iter().any(|(id, _)| *id == machine) {
        return false;
    }
    let Some(name) = name(engine, machine) else {
        return false;
    };
    kept.holders.push((machine, name));
    true
}

/// Notes that a machine was given the key with this stamp.
pub(super) fn gave(engine: &Engine, stamp: u64, to: MachineId) -> Result<(), DaemonError> {
    let (now, mut kept) = read(engine)?;
    if now == stamp && kept.what.key().is_some() && hold(engine, &mut kept, to) {
        write(engine, now, &kept)?;
    }
    Ok(())
}

/// What to tell another machine of the Human.
pub(super) fn share(
    engine: &Engine,
    keepers: &[MachineId],
    peer: MachineId,
) -> Result<Option<SharedSecret>, DaemonError> {
    let (changed, kept) = read(engine)?;
    let may_have = kept.may_have(peer);
    let is_keeper = keepers.contains(&peer);
    let granted = kept.granted.union(&kept.passed).copied().collect();
    let say = |plane, off, granted| SharedSecret {
        changed,
        plane,
        off,
        refresh: None,
        granted,
    };
    Ok(match kept.what {
        What::Off => Some(say(None, true, Vec::new())),
        What::Here(key) if is_keeper && may_have => Some(say(Some(key), false, granted)),
        // Only one that keeps it may say so, or the last copy would be deleted. One
        // that waits for the key has none to delete, and tells the Human.
        What::Here(_) if is_keeper || keepers.contains(&engine.id()) => {
            Some(say(None, false, Vec::new()))
        }
        _ => None,
    })
}

/// Deletes the key if this machine should not have it and `confirmed` says that
/// another one that should has the same.
pub(super) fn release(
    engine: &Engine,
    keepers: &[MachineId],
    confirmed: u64,
) -> Result<bool, DaemonError> {
    let (stamp, kept) = read(engine)?;
    let is_over = kept.what.key().is_some()
        && !keepers.is_empty()
        && !keepers.contains(&engine.id())
        && confirmed >= stamp;
    if is_over {
        let kept = Kept {
            what: What::Elsewhere,
            holders: Vec::new(),
            passed: BTreeSet::new(),
            ..kept
        };
        write(engine, stamp, &kept)?;
    }
    Ok(is_over)
}

/// Keeps what the Human said here about a machine.
pub(super) fn decide(engine: &Engine, machine: MachineId, allow: bool) -> Result<(), DaemonError> {
    let (stamp, mut kept) = read(engine)?;
    let (to, from) = match allow {
        true => (&mut kept.granted, &mut kept.refused),
        false => (&mut kept.refused, &mut kept.granted),
    };
    from.remove(&machine);
    match to.insert(machine) {
        true => write(engine, stamp, &kept),
        false => Ok(()),
    }
}

/// Those that no longer should have the key need a new yes if they should again.
pub(super) fn forget(
    engine: &Engine,
    before: &[MachineId],
    keepers: &[MachineId],
) -> Result<(), DaemonError> {
    let is_over = |id: &MachineId| before.contains(id) && !keepers.contains(id);
    let (stamp, mut kept) = read(engine)?;
    let known = kept.clone();
    for all in [&mut kept.granted, &mut kept.passed, &mut kept.refused] {
        all.retain(|id| !is_over(id));
    }
    match kept == known {
        true => Ok(()),
        false => write(engine, stamp, &kept),
    }
}

/// The machines that should have the key of this one, and wait for the Human.
pub(super) fn waiting(engine: &Engine, kept: &Kept, keepers: &[MachineId]) -> Vec<MachineId> {
    let all = keepers.iter().copied().filter(|id| {
        *id != engine.id()
            && kept.what.key().is_some()
            && !kept.may_have(*id)
            && !kept.refused.contains(id)
            && engine.is_member(*id)
            && engine.is_same_human(*id)
    });
    all.collect()
}

/// The machines that had the key and are not the Human's any more.
pub(super) fn lost(engine: &Engine, kept: &Kept) -> Vec<String> {
    let gone = kept.holders.iter();
    let gone = gone.filter(|(id, _)| !engine.is_member(*id));
    gone.map(|(_, name)| name.clone()).collect()
}

/// The machines that should have the key and do, this one among them.
pub(super) fn holders(engine: &Engine, kept: &Kept, keepers: &[MachineId]) -> Vec<String> {
    let has =
        |id: &MachineId| *id == engine.id() || kept.holders.iter().any(|(holder, _)| holder == id);
    let all = keepers.iter().filter(|id| has(id));
    all.filter_map(|id| name(engine, *id)).collect()
}
