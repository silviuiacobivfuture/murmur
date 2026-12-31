//! The Human's yes for this machine, one for each area and each room. It is a setting of
//! this machine, so no other one can write it.
//!
//! With it stays the PIN that they had then. If the room has another one later, that
//! somebody did not set on this machine, the yes does not count until they say it again.

use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_pair::Verifier;
use murmur_proto::{Area, Knows, PinMark, ProofProblem, Secret, SshProblem};
use serde::{Deserialize, Serialize};

use super::{Proven, Shown, decides, mark, needs_pin, own_name, password};
use crate::{
    ControlError, DaemonError, RoleError,
    guard::{self, StoredPin},
    house::{House, Room},
    hub::{Hub, lock},
    shared, web,
};

/// How long one room waits for the next one to agree.
const AGREED_FOR: Duration = Duration::from_secs(10 * 60);

#[derive(Default, Serialize, Deserialize)]
struct Yes {
    is_allowed: bool,
    /// Stays when the yes ends, since the Human proved this PIN here.
    mark: Option<PinMark>,
    /// How often this machine had been removed. One that was, and came back, starts
    /// without any yes.
    removals: u64,
}

/// Rooms that agreed while others are missing.
pub(super) type Agreed = BTreeMap<(Area, MachineId), (Instant, PinMark)>;

fn setting(area: Area) -> &'static str {
    match area {
        Area::Ssh => "ssh_yes",
        Area::Starts => "start_yes",
        Area::Control => "control_yes",
    }
}

fn load(engine: &Engine, area: Area) -> Result<Yes, DaemonError> {
    let kept = shared::load::<Yes>(engine, setting(area))?;
    let kept = kept.map(|(_, yes)| yes).unwrap_or_default();
    Ok(match kept.removals == engine.own_removals() {
        true => kept,
        false => Yes::default(),
    })
}

fn is_of(mark: &PinMark, pin: &StoredPin) -> bool {
    mark.changed == pin.0 && Some(&mark.hash) == pin.1.as_ref()
}

fn is_current(engine: &Engine, yes: &Yes) -> Result<bool, DaemonError> {
    let pin = guard::stored_pin(engine)?;
    Ok(yes.mark.as_ref().is_some_and(|mark| is_of(mark, &pin)))
}

/// Whether the Human's yes counts now in this room.
pub(crate) fn is_open(engine: &Engine, area: Area) -> Result<bool, DaemonError> {
    let yes = load(engine, area)?;
    Ok(yes.is_allowed && is_current(engine, &yes)?)
}

/// There is a yes, but the PIN is another one by now.
pub(crate) fn is_paused(engine: &Engine, area: Area) -> Result<bool, DaemonError> {
    let yes = load(engine, area)?;
    Ok(yes.is_allowed && !is_current(engine, &yes)?)
}

pub(crate) fn require(hub: &Hub, area: Area) -> Result<(), DaemonError> {
    let (is_open, is_paused) = hub.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>((is_open(engine, area)?, is_paused(engine, area)?))
    })?;
    match area {
        _ if is_open => Ok(()),
        _ if is_paused => Err(ProofProblem::Paused(own_name(hub)).into()),
        Area::Ssh => Err(SshProblem::NotAllowed(own_name(hub)).into()),
        Area::Control => Err(ControlError::NotAllowed(own_name(hub)).into()),
        Area::Starts => {
            let name = hub.machine_name(hub.key.id()).ok_or(DaemonError::NoRoom)?;
            Err(RoleError::StartNotAllowed(name).into())
        }
    }
}

/// What another machine has to know to prove `knows`. `None` if there is nothing here
/// that it could be checked with.
pub(super) fn verifier(
    engine: &Engine,
    area: Area,
    knows: Knows,
) -> Result<Option<Vec<u8>>, DaemonError> {
    let yes = match knows {
        // Not of one room, see `proven_for`.
        Knows::Password => return Ok(None),
        Knows::Pin | Knows::PinBefore => load(engine, area)?,
    };
    // Wrong by itself, so it does not count as a guess.
    let is_asked = matches!(knows, Knows::PinBefore) || is_current(engine, &yes)?;
    Ok(yes.mark.filter(|_| is_asked).map(|mark| mark.verifier))
}

/// The Human's yes for this machine. `given` is the PIN of the room, by a machine that
/// proved something else.
///
/// Any program can make a room with a PIN of its own, so the yes of one is not enough:
/// each room here that has a PIN has to agree. It counts only in those.
pub(crate) async fn allow(
    house: &House,
    hub: &Hub,
    area: Area,
    shown: Shown<'_>,
    given: Option<PinMark>,
) -> Result<(), DaemonError> {
    let mark = match shown {
        Shown::Far(proven) => from_afar(hub, area, proven, given)?,
        shown => {
            decides(hub, area, &shown).await?;
            let pin = match shown {
                Shown::Typed(pin) => Some(pin),
                Shown::Here(by) => by.pin.clone(),
                Shown::Far(_) => None,
            };
            mark(hub, pin.ok_or(DaemonError::Locked)?).await?
        }
    };
    let is_open = hub.with(|active| is_open(&active.engine, area))?;
    let agreed = {
        let mut agreed = lock(&hub.fleet.human.agreed);
        agreed.retain(|_, (at, _)| at.elapsed() < AGREED_FOR);
        agreed.insert((area, hub.key.id()), (Instant::now(), mark.clone()));
        agreed.clone()
    };
    // A yes that counts already is only said again. Rooms that came later may agree now.
    if is_open {
        save(hub, area, mark)?;
    }
    let mut all = Vec::new();
    for room in with_pin(house)? {
        let pin = room.hub.with(|active| guard::stored_pin(&active.engine))?;
        let agreed = agreed.get(&(area, room.hub.key.id()));
        match agreed.filter(|(_, mark)| is_of(mark, &pin)) {
            Some((_, mark)) => all.push((room, mark.clone())),
            None if is_open => return Ok(()),
            None => return Err(other_room(&room, area)?),
        }
    }
    for (room, mark) in all {
        save(&room.hub, area, mark)?;
    }
    lock(&hub.fleet.human.agreed).retain(|(other, _), _| *other != area);
    Ok(())
}

/// What another machine proved has to fit to what this one knows.
fn from_afar(
    hub: &Hub,
    area: Area,
    Proven(proven): Proven,
    given: Option<PinMark>,
) -> Result<PinMark, DaemonError> {
    let given = given.ok_or(ProofProblem::Missing)?;
    Verifier::from_bytes(&given.verifier)?;
    let (yes, is_current, pin) = hub.with(|active| {
        let engine = &active.engine;
        needs_pin(engine, area)?;
        let yes = load(engine, area)?;
        let is_current = is_current(engine, &yes)?;
        Ok::<_, DaemonError>((yes, is_current, guard::stored_pin(engine)?))
    })?;
    match (proven, yes.mark.is_some()) {
        (Some(Knows::Password), _) | (Some(Knows::PinBefore), true) => {}
        (Some(Knows::Pin), true) if is_current => {}
        (_, true) if is_current => return Err(ProofProblem::Missing.into()),
        (_, true) => return Err(ProofProblem::Paused(own_name(hub)).into()),
        (_, false) => return Err(password::missing(hub, area)?.into()),
    }
    match is_of(&given, &pin) {
        true => Ok(given),
        false => Err(ProofProblem::Behind(own_name(hub)).into()),
    }
}

fn save(hub: &Hub, area: Area, mark: PinMark) -> Result<(), DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        let yes = Yes {
            is_allowed: true,
            mark: Some(mark),
            removals: engine.own_removals(),
        };
        shared::save_here(engine, setting(area), &yes)
    })?;
    hub.changed();
    Ok(())
}

/// Nothing is open any more, in any room of this machine. This needs nothing.
pub(crate) fn forbid(house: &House, area: Area) -> Result<(), DaemonError> {
    lock(&house.first().hub.fleet.human.agreed).retain(|(other, _), _| *other != area);
    for room in house.rooms() {
        if !room.hub.is_in_room() {
            continue;
        }
        room.hub.with(|active| {
            let engine = &active.engine;
            let yes = Yes {
                is_allowed: false,
                ..load(engine, area)?
            };
            shared::save_here(engine, setting(area), &yes)
        })?;
        room.hub.changed();
    }
    Ok(())
}

/// The PIN was changed on this machine, by somebody who showed the one of `before` or
/// the password. So a yes that counted until then goes on.
pub(crate) async fn pin_changed(
    hub: &Hub,
    before: &StoredPin,
    new: Secret,
) -> Result<(), DaemonError> {
    let mut held = Vec::new();
    for area in [Area::Ssh, Area::Starts, Area::Control] {
        let yes = hub.with(|active| load(&active.engine, area))?;
        if yes.mark.as_ref().is_some_and(|mark| is_of(mark, before)) {
            held.push((area, yes));
        }
    }
    if held.is_empty() {
        return Ok(());
    }
    let mark = mark(hub, new).await?;
    for (area, yes) in held {
        let yes = Yes {
            mark: Some(mark.clone()),
            ..yes
        };
        hub.with(|active| shared::save_here(&active.engine, setting(area), &yes))?;
    }
    hub.changed();
    Ok(())
}

fn with_pin(house: &House) -> Result<Vec<Arc<Room>>, DaemonError> {
    let mut found = Vec::new();
    for room in house.rooms() {
        if room.hub.is_in_room() && !room.hub.is_removed() && web::has_pin(&room.hub)? {
            found.push(room);
        }
    }
    Ok(found)
}

fn other_room(room: &Room, area: Area) -> Result<DaemonError, DaemonError> {
    let (_, name) = room.hub.room().ok_or(DaemonError::NoRoom)?;
    Ok(match area {
        Area::Ssh => SshProblem::OtherRoom(name.to_string()).into(),
        Area::Starts => RoleError::StartOtherPin(name).into(),
        Area::Control => ControlError::OtherRoom(name.to_string()).into(),
    })
}
