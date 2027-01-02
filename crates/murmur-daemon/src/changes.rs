//! What only the Human can allow. `ask` leaves a request that waits for their yes,
//! `answer` takes it, `make` does both for a Human who showed that it is them, and
//! `run` does here what they allowed on another machine.
//!
//! Everything here looks for itself whether the Human is behind it, under the same
//! lock as what follows. `guard` alone could not know what a change would loosen.

mod carry;
mod typed;

use std::sync::Arc;

use murmur_core::{Label, MachineId, Policy};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    ApprovalOf, Author, Change, ChangeInfo, EntryId, Failure, NamedChange, Outcome, ProjectInfo,
    ProjectRef, Refused, Reply, Request, Sender,
};

pub(crate) use self::carry::{leave, move_away, run};
use crate::{
    DaemonError, agents, asks,
    clients::By,
    guard,
    house::{House, Room, hex},
    hub::{Hub, now},
    login::LoginError,
    own, plane, start,
};

/// The first version that knows settings of rooms.
const KNOWS_ROOMS: (u64, u64) = (0, 5);

pub(crate) fn author(by: &By) -> Author {
    match by.is_proven {
        true => Author::Human,
        false => Author::Somebody,
    }
}

fn has_pin(engine: &Engine) -> Result<bool, DaemonError> {
    Ok(guard::stored_pin(engine)?.1.is_some())
}

/// What is set on a machine for agents without a policy of their own is in what it
/// tells about itself. The engine needs it to say what a change would do there.
pub(crate) fn heard(hub: &Hub, machine: MachineId) {
    let policy = hub.fleet.of(machine).and_then(|facts| facts.policy);
    // Fails only outside of a room.
    let _ = hub.with(|active| {
        active.engine.set_remote_policy(machine, policy);
        Ok::<_, DaemonError>(())
    });
}

/// Whether a yes over this connection is the Human's. In a room without a PIN the login
/// shows it.
pub(crate) fn check_yes(engine: &Engine, by: &By, outcome: &Outcome) -> Result<(), DaemonError> {
    match has_pin(engine)? {
        true if by.gave_pin || (by.is_proven && !outcome.loosens) => Ok(()),
        true => Err(DaemonError::Locked),
        false if outcome.loosens && !by.is_in => Err(no_yes(engine, by)?),
        false => Ok(()),
    }
}

/// Why the Human does not show in a room without a PIN, and so what to do.
fn no_yes(engine: &Engine, by: &By) -> Result<DaemonError, DaemonError> {
    let has_password = own::password::shared(engine)?.is_some();
    Ok(match by {
        By { is_agent: true, .. } => LoginError::Agent.into(),
        // The page alone is open to whoever holds the phone.
        By { is_page: false, .. } if has_password => LoginError::Needed.into(),
        _ => Refused::ChangeNeedsPin.into(),
    })
}

/// For what the Human typed together with a key that only they have, so it does
/// without a PIN in a room that has none. It leaves the same trace as a yes.
pub(crate) fn make_typed(engine: &mut Engine, by: &By, change: Change) -> Result<(), DaemonError> {
    check_typed(engine, by)?;
    match engine.preview(&change) {
        Err(EngineError::Refused(Refused::ChangeNothing)) => Ok(()),
        _ => Ok(engine.make_change(author(by), change, now())?),
    }
}

pub(crate) fn check_typed(engine: &Engine, by: &By) -> Result<(), DaemonError> {
    match !by.is_proven && has_pin(engine)? {
        true => Err(DaemonError::Locked),
        false => Ok(()),
    }
}

/// What has to be right on this machine before anybody is asked.
fn check_here(house: &House, hub: &Hub, change: &NamedChange) -> Result<(), DaemonError> {
    match change {
        Change::RenameRoom { name } => _ = asks::check_room_name(house, hub, name)?,
        Change::StartLead { machine, folder } => {
            start::check_start(house, hub, machine, folder.clone())?;
        }
        Change::Work {
            project: Some(project),
            ..
        } => check_project(house, hub, project)?,
        Change::Projects { projects } => {
            let mut all = projects.iter();
            all.try_for_each(|project| check_project(house, hub, project))?;
        }
        _ => {}
    }
    Ok(())
}

/// Two leads must not hand out the same tasks, as far as this machine can tell.
fn check_project(house: &House, hub: &Hub, project: &ProjectRef) -> Result<(), DaemonError> {
    let mut held = projects_elsewhere(house, hub).into_iter();
    match held.find(|(held, _)| held.id == project.id) {
        Some((_, room)) => Err(Refused::ProjectElsewhere {
            project: project.key.clone(),
            room: room.to_string(),
        }
        .into()),
        None => Ok(()),
    }
}

/// Those that agents have in the other rooms of this machine, with the room.
pub(crate) fn projects_elsewhere(house: &House, hub: &Hub) -> Vec<(ProjectInfo, Label)> {
    let rooms = house.rooms().into_iter();
    let others = rooms.filter(|room| !std::ptr::eq(Arc::as_ptr(&room.hub), hub));
    let held = others.filter_map(|room| {
        let held = room.hub.with(|active| {
            let projects = active.engine.room_settings().projects.into_iter();
            let name = active.room_name();
            Ok::<_, DaemonError>(projects.map(|one| (one, name.clone())).collect::<Vec<_>>())
        });
        held.ok()
    });
    held.flatten().collect()
}

/// Leaves a request that waits for the Human, unless the lead may do it alone.
pub(crate) fn ask(
    house: &House,
    hub: &Hub,
    by: Author,
    change: NamedChange,
    why: &str,
) -> Result<Reply, DaemonError> {
    // Only `human::guests` asks this, for somebody that it looked at.
    if matches!(change, Change::ForGuest { .. }) {
        return Err(EngineError::from(Refused::ChangeByHand).into());
    }
    check_here(house, hub, &change)?;
    typed::check(hub, &change)?;
    hub.update(|engine| {
        let meant = engine.meant(change)?;
        if engine.move_as_lead(&by, &meant, now())? {
            return Ok::<_, DaemonError>(Reply::Done);
        }
        let id = engine.ask_change(by, meant, why, now())?;
        let change = info(hub, engine, id)?;
        Ok(Reply::ChangeWaits { change })
    })
}

/// For the requests of 0.3, by which the Human simply makes a change. `guard` asked
/// for the PIN, if there is one. Whoever cannot show it uses `ChangeAsk::Ask`.
pub(crate) async fn make(
    house: &House,
    hub: &Hub,
    by: &By,
    request: &Request,
) -> Result<Reply, DaemonError> {
    let change = request.change().ok_or(EngineError::Internal)?;
    check_here(house, hub, &change)?;
    start::may_ask(hub, &change, by)?;
    let is_made = hub.update(|engine| {
        let meant = engine.meant(change.clone())?;
        let outcome = match engine.preview(&meant) {
            Err(EngineError::Refused(Refused::ChangeNothing)) => return Ok(false),
            outcome => outcome?,
        };
        check_yes(engine, by, &outcome)?;
        engine.make_change(author(by), meant, now())?;
        Ok::<_, DaemonError>(true)
    })?;
    if let Change::StartLead { machine, folder } = change
        && is_made
    {
        start::start(house, hub, (&machine, folder), by).await?;
    }
    Ok(Reply::Done)
}

pub(crate) fn preview(hub: &Hub, change: NamedChange) -> Result<Reply, DaemonError> {
    let outcome = hub.with(|active| {
        let engine = &active.engine;
        let change = engine.meant(change)?;
        engine.preview(&change)
    })?;
    Ok(Reply::Outcome(outcome))
}

pub(crate) async fn answer(
    house: &House,
    hub: &Hub,
    by: &By,
    (id, allow): (EntryId, bool),
    seen: &str,
) -> Result<Reply, DaemonError> {
    if !allow {
        hub.update(|engine| engine.answer_change(id, false, "", now()))?;
        return Ok(Reply::Done);
    }
    let named = |engine: &Engine| {
        let change = engine.change_asked(id)?;
        engine
            .named(&change)
            .ok_or(EngineError::from(Refused::ChangeUnknown))
    };
    let change = hub.with(|active| named(&active.engine))?;
    check_here(house, hub, &change)?;
    start::may_ask(hub, &change, by)?;
    hub.update(|engine| {
        let outcome = engine.outcome(&engine.change_asked(id)?)?;
        check_yes(engine, by, &outcome)?;
        Ok::<_, DaemonError>(engine.answer_change(id, true, seen, now())?)
    })?;
    if let Change::StartLead { machine, folder } = change {
        start::start(house, hub, (&machine, folder), by).await?;
    }
    Ok(Reply::Done)
}

pub(crate) fn info(hub: &Hub, engine: &Engine, id: EntryId) -> Result<ChangeInfo, DaemonError> {
    let mut all = list(hub, engine)?.into_iter();
    let found = all.find(|change| change.id == id);
    found.ok_or_else(|| Refused::ChangeUnknown.into())
}

/// Everything that waits for a yes, and why one is not possible now.
pub(crate) fn list(hub: &Hub, engine: &Engine) -> Result<Vec<ChangeInfo>, DaemonError> {
    let mut changes = engine.changes();
    changes.retain(|change| !change.is_over(now()));
    if changes.is_empty() {
        return Ok(changes);
    }
    // Without a PIN, the login shows that it is the Human.
    let can_allow = has_pin(engine)? || own::password::shared(engine)?.is_some();
    for info in &mut changes {
        let loosens = info.outcome.as_ref().is_some_and(|outcome| outcome.loosens);
        let blocked = match &info.change {
            None => Some(Refused::ChangeUnreadable),
            Some(_) if loosens && !can_allow => Some(Refused::ChangeNeedsPin),
            Some(_) => None,
        };
        info.blocked = blocked.as_ref().map(Failure::from);
        if let (Some(change), Some(outcome)) = (&info.change, &mut info.outcome) {
            outcome.notes.extend(outdated(hub, engine, change));
        }
    }
    Ok(changes)
}

/// Machines that go on as before, since their murmur knows no settings of rooms.
fn outdated(hub: &Hub, engine: &Engine, change: &NamedChange) -> Vec<String> {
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

/// Moves a Claude to `room`, or asks for it in the room that it leaves: its
/// settings end there, so the PIN of the new one is not enough.
pub(crate) fn move_here(
    house: &House,
    (from, room): (&Room, &Arc<Room>),
    by: &By,
    joining: agents::Joining<'_>,
) -> Result<Reply, DaemonError> {
    let there = room
        .hub
        .with(|active| Ok::<_, DaemonError>(active.engine.machine_policy()))?;
    let session = joining.claude_session;
    let to = room.hub.room_id().ok_or(DaemonError::NoRoom)?;
    let mut before = None;
    let waits = from.hub.update(|engine| {
        let agent = engine.address(session)?;
        before = Some(agent.agent.clone());
        let known = engine.agents().into_iter();
        let mut present = known.filter(|info| info.name == agent.agent);
        let present = present
            .next()
            .map_or(Policy::Ask, |info| info.policy.policy);
        let loosens =
            there.policy.is_looser_than(Policy::Ask) && there.policy.is_looser_than(present);
        let has_pin = has_pin(engine)?;
        if !has_pin && !loosens {
            return Ok(None);
        }
        if by.reads < 2 {
            return Err(match has_pin {
                true => DaemonError::Locked,
                false => Refused::ChangeNeedsPin.into(),
            });
        }
        let author = Author::Agent(agent.agent.clone());
        let change = engine.meant(Change::MoveAgent {
            agent,
            room: hex(&to),
        })?;
        let why = "Somebody typed `/murmur move` in its Claude.";
        let id = engine.ask_change(author, change, why, now())?;
        info(&from.hub, engine, id).map(Some)
    })?;
    match waits {
        Some(change) => Ok(Reply::ChangeWaits { change }),
        None => match before.filter(|_| joining.name.is_none()) {
            Some(name) => agents::enable_as(house, room, name, joining),
            None => agents::enable(house, room, joining),
        },
    }
}

/// What somebody typed, in its one form: a room by its ID, and a Plane as
/// `plane::connect` writes it. An agent elsewhere can move to a room that is not here.
pub(crate) fn typed(house: &House, change: NamedChange) -> Result<NamedChange, DaemonError> {
    let (agent, room) = match change {
        Change::MoveAgent { agent, room } => (agent, room),
        Change::Plane {
            address,
            workspace,
            account,
        } => {
            let (address, workspace) = plane::typed(&address, &workspace)?;
            return Ok(Change::Plane {
                address,
                workspace,
                account,
            });
        }
        change => return Ok(change),
    };
    let is_id = room.len() == 32 && room.bytes().all(|byte| byte.is_ascii_hexdigit());
    let room = match house.find(&room) {
        Ok(found) => hex(&found.hub.room_id().ok_or(DaemonError::NoRoom)?),
        Err(_) if is_id => room,
        Err(error) => return Err(error),
    };
    Ok(Change::MoveAgent { agent, room })
}

/// Who asks for something in the name of an agent. A Human has to show it.
pub(crate) fn sender(from: Sender, by: &By) -> Author {
    match from {
        Sender::Agent(name) => Author::Agent(name),
        Sender::User => author(by),
    }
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
