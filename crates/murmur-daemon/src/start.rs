//! Starts agents on this machine, and notices that the lead is gone.
//!
//! `asks` takes what screens and other machines want, `places` says in which folders
//! agents may start, and `begin` starts one: with a window, which `desk` opens, or in
//! the background. `claude` runs Claude Code. `joined` makes the new one an agent, or
//! the lead. `known` remembers which ones murmur started, `asleep` wakes them, and
//! `watch` tells how the present lead is doing.

mod asks;
mod asleep;
mod begin;
mod claude;
mod consent;
mod desk;
mod joined;
mod known;
mod open;
mod options;
mod places;
mod run;
mod state;
pub(crate) mod summary;
mod watch;
mod wishes;

use std::{path::Path, sync::Arc, time::Duration};

use murmur_core::Label;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{AgentStatus, EntryId, Order, Start};
use tokio::time::{Instant, sleep_until};

pub use self::claude::{FindClaude, NOT_INHERITED, Starter};
pub(crate) use self::{
    asks::{answer, handle},
    asleep::hook_ended,
    begin::require_pin,
    joined::handover,
    open::{Open, claude_with, open_ones},
    run::{run_with, run_within},
    state::State,
    watch::leading,
};
use self::{
    begin::{begin_wanted, check},
    known::Place,
    state::{Wanted, What},
};
use crate::{
    DaemonError, RoleError,
    house::House,
    hub::{Active, Hub, lock, now},
    shared, versions, web,
};

/// Whether this machine may start a Claude because another one asks. Not shared.
const ALLOWED: &str = "start_allowed";
/// Nobody wants a lead any more that they asked for this long ago.
const ORDER_MILLIS: u64 = 10 * 60 * 1000;

/// Does what was asked for, notices when the lead goes or comes back,
/// and wakes the Claudes that murmur started.
pub(crate) async fn run(house: Arc<House>) {
    let fleet = house.first().hub.fleet.clone();
    let mut changes = fleet.changes.subscribe();
    let mut next_folders = Instant::now();
    *lock(&fleet.starts.allowed) = is_allowed(&house);
    loop {
        changes.borrow_and_update();
        let wanted = std::mem::take(&mut *lock(&fleet.starts.wanted));
        for wanted in wanted {
            begin_wanted(&house, wanted);
        }
        let folders_due = Instant::now() >= next_folders;
        if folders_due {
            next_folders = Instant::now() + house.timing.look;
        }
        let mut due = Instant::now() + house.timing.look;
        for room in house.rooms() {
            if !room.hub.is_in_room() || room.hub.is_removed() {
                continue;
            }
            if folders_due {
                note_folders(&house, &room.hub);
            }
            due = due.min(watch::look(&house, &room.hub));
            due = due.min(asleep::look(&house, &room.hub));
        }
        tokio::select! {
            _ = changes.changed() => {}
            () = fleet.starts.look.notified() => {}
            () = sleep_until(due) => {}
        }
    }
}

/// Where a Claude is to start, and what to do for it.
pub(crate) enum Found {
    Here(Wanted),
    There(Order),
}

/// How long the first room waits for the next one to agree.
const AGREED_FOR: Duration = Duration::from_secs(10 * 60);

/// Whether `machine`, which can be this one, could start a Claude that leads now.
/// Returns what to do here if it is this one.
pub(crate) fn check_start(
    house: &House,
    hub: &Hub,
    machine: &Label,
    folder: Option<String>,
) -> Result<Found, DaemonError> {
    let (is_here, replaces) = hub.with(|active| {
        let engine = &active.engine;
        if !engine.is_owners() {
            return Err(EngineError::OwnerOnly.into());
        }
        require_pin(engine)?;
        let mut all = engine.machines().into_iter();
        let found = all.find(|(_, name)| name == machine);
        let (id, _) = found.ok_or_else(|| EngineError::UnknownMachine(machine.clone()))?;
        if !engine.is_same_human(id) {
            return Err(EngineError::NotYours(machine.clone()).into());
        }
        let is_here = id == engine.id();
        if !is_here {
            versions::require_same_in(engine, id)?;
            if !lock(&hub.links).contains_key(&id) {
                return Err(RoleError::ReceiverAway(machine.clone()).into());
            }
            let facts = hub.fleet.of(id).and_then(|facts| facts.roles);
            let facts = facts.ok_or_else(|| RoleError::Outdated(machine.clone()))?;
            if !facts.start_allowed {
                return Err(RoleError::StartNotAllowed(machine.clone()).into());
            }
            if matches!(facts.start, Some(Start::Running(_))) {
                return Err(RoleError::Running.into());
            }
        }
        Ok::<_, DaemonError>((is_here, engine.last_lead().map(|lead| lead.chosen)))
    })?;
    if !is_here {
        return Ok(Found::There(Order::Start { folder, replaces }));
    }
    let wanted = Wanted {
        machine: hub.key.id(),
        folder,
        what: What::Lead {
            replaces,
            model: None,
        },
        window: false,
    };
    // The Human is here to hear of it.
    check(house, hub, &wanted)?;
    places::usable(house, hub, wanted.folder.as_deref(), false)?;
    if hub.fleet.starts.is_lead_starting() {
        return Err(RoleError::Running.into());
    }
    Ok(Found::Here(wanted))
}

/// Asks `machine` to start it. The Human said yes to that.
pub(crate) fn start(
    house: &House,
    hub: &Hub,
    machine: &Label,
    folder: Option<String>,
) -> Result<(), DaemonError> {
    match check_start(house, hub, machine, folder)? {
        Found::Here(wanted) => want(hub, wanted),
        Found::There(order) => {
            hub.update(|engine| engine.order(std::slice::from_ref(machine), &order, now()))?;
        }
    }
    Ok(())
}

fn want(hub: &Hub, wanted: Wanted) {
    lock(&hub.fleet.starts.wanted).push(wanted);
    hub.fleet.starts.look.notify_one();
}

/// Another machine of this Human asks for it. Nothing happens unless that was
/// allowed here, `replaces` is still the newest choice, and the order is young.
pub(crate) fn ordered(
    hub: &Hub,
    folder: Option<String>,
    replaces: Option<EntryId>,
    age_millis: u64,
) {
    if age_millis < ORDER_MILLIS {
        let machine = hub.key.id();
        want(
            hub,
            Wanted {
                machine,
                folder,
                what: What::Lead {
                    replaces,
                    model: None,
                },
                window: false,
            },
        );
    }
}

pub(crate) fn wait(hub: &Hub) -> Result<(), DaemonError> {
    hub.update(|engine| engine.wait_for_lead(now()))
}

fn is_allowed(house: &House) -> bool {
    let is_allowed = |active: &mut Active| {
        let stored = shared::load::<bool>(&active.engine, ALLOWED).ok().flatten();
        Ok::<_, DaemonError>(stored.is_some_and(|(_, allowed)| allowed))
    };
    let mut rooms = house.rooms().into_iter();
    house.starter.is_some() && rooms.any(|room| room.hub.with(is_allowed).unwrap_or(false))
}

/// Whether other machines may start a Claude here. Applies to this machine, so
/// all its rooms remember the same. The PIN of `hub` was given.
///
/// A program can make a room of its own, so the PIN of one is not enough: each
/// room that has one has to agree. Taking it back needs only one of them.
pub(crate) fn allow(house: &House, hub: &Hub, allowed: bool) -> Result<(), DaemonError> {
    if allowed && house.starter.is_none() {
        return Err(RoleError::StartUnsupported.into());
    }
    let mut rooms = house.rooms();
    rooms.retain(|room| room.hub.is_in_room());
    let first = rooms.first().ok_or(DaemonError::NoRoom)?;
    let mut with_pin = Vec::new();
    for room in &rooms {
        if web::has_pin(&room.hub)? {
            with_pin.push(&room.hub);
        }
    }
    let is_one = with_pin.iter().any(|other| other.key.id() == hub.key.id());
    let missing = {
        let mut agreed = lock(&first.hub.fleet.starts.agreed);
        agreed.retain(|_, at| at.elapsed() < AGREED_FOR);
        if allowed && is_one {
            agreed.insert(hub.key.id(), Instant::now());
        }
        let is_missing = |other: &&&Arc<Hub>| !agreed.contains_key(&other.key.id());
        match allowed {
            true => with_pin.iter().find(is_missing),
            false => with_pin.first().filter(|_| !is_one),
        }
    };
    if let Some(missing) = missing {
        let (_, name) = missing.room().ok_or(DaemonError::NoRoom)?;
        return Err(RoleError::StartOtherPin(name).into());
    }
    lock(&first.hub.fleet.starts.agreed).clear();
    for room in &rooms {
        let save = |active: &mut Active| shared::save_here(&active.engine, ALLOWED, &allowed);
        room.hub.with(save)?;
    }
    *lock(&first.hub.fleet.starts.allowed) = allowed;
    for room in rooms {
        note_folders(house, &room.hub);
        room.hub.changed();
    }
    Ok(())
}

/// Finds out where a lead of this room can start.
fn note_folders(house: &House, hub: &Hub) {
    let starts = &hub.fleet.starts;
    let mut found = Vec::new();
    if let Some(starter) = &house.starter
        && *lock(&starts.allowed)
        && let Ok(own) = claude::own_folder(&house.folder)
    {
        let trusted = tokio::task::block_in_place(|| (starter.trusted)());
        let agents = hub.with(|active| Ok::<_, DaemonError>(active.engine.agents()));
        let agents = agents.unwrap_or_default().into_iter();
        found.push(own.to_string_lossy().into_owned());
        found.extend(agents.map(|agent| agent.folder));
        found.sort();
        found.dedup();
        // Claude Code decides in the end. This only avoids offering in vain.
        found.retain(|folder| {
            let folder = Path::new(folder);
            folder.is_absolute() && folder.is_dir() && trusted.iter().any(|t| folder.starts_with(t))
        });
    }
    let before = lock(&starts.folders).insert(hub.key.id(), found.clone());
    if before.unwrap_or_default() != found {
        hub.changed();
    }
}

/// Whether murmur started this Claude without a terminal, so that nobody can allow a
/// tool there, and Claude Code may put it to sleep.
pub(crate) fn is_in_background(hub: &Hub, claude_session: &str) -> bool {
    place_of(hub, claude_session) == Some(Place::Background)
}

/// Whether murmur started this Claude. The Human may be anywhere, so what it asks
/// shows in murmur as well.
pub(crate) fn is_started(hub: &Hub, claude_session: &str) -> bool {
    place_of(hub, claude_session).is_some()
}

fn place_of(hub: &Hub, session: &str) -> Option<Place> {
    let place = hub.with(|active| Ok::<_, DaemonError>(known::place_of(&active.engine, session)));
    place.ok().flatten()
}

/// Those that ended and that murmur can start again, by their Claude session.
pub(crate) fn ended_here(engine: &Engine) -> Vec<String> {
    let ended = known::all(engine, Place::Background).into_iter();
    // A window can go without a word.
    let known = ended
        .filter(|one| one.ended)
        .chain(known::all(engine, Place::Window));
    let agents = engine.agents();
    let is_off = |session: &str| {
        let name = engine.agents_where(|id| id == session);
        let agent = agents.iter().find(|agent| name.contains(&agent.name));
        agent.is_some_and(|agent| agent.status == AgentStatus::Offline)
    };
    known
        .map(|one| one.claude_session)
        .filter(|session| is_off(session))
        .collect()
}

/// The Human wants one back that ended, where it was.
pub(crate) fn wake(hub: &Hub, claude_session: String) {
    if place_of(hub, &claude_session) != Some(Place::Window) {
        return asleep::wake(hub, claude_session);
    }
    let found = hub.with(|active| {
        let mut names = active.engine.agents_where(|id| id == claude_session);
        let mut known = known::all(&active.engine, Place::Window).into_iter();
        let one = known.find(|one| one.claude_session == claude_session);
        Ok::<_, DaemonError>(names.pop().zip(one))
    });
    if let Ok(Some((name, one))) = found {
        let wanted = Wanted {
            machine: hub.key.id(),
            folder: Some(one.folder),
            what: What::Again {
                claude_session,
                name,
            },
            window: true,
        };
        want(hub, wanted);
    }
}

/// A Claude said that it ends.
pub(crate) fn ended(hub: &Hub, claude_session: &str) {
    if !is_started(hub, claude_session) {
        return;
    }
    match hub.with(|active| known::set_ended(&active.engine, claude_session, true)) {
        Ok(()) => hub.changed(),
        Err(error) => hub.problem(&error),
    }
}
