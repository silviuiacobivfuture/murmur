//! Starts agents on this machine, and notices that the lead is gone.
//!
//! `asks` takes what screens and other machines want, `places` says in which folders
//! agents may start, and `begin` starts one: with a window, which `desk` opens, or in
//! the background. `claude` runs Claude Code. `joined` makes the new one an agent, or
//! the lead. `known` remembers which ones murmur started, `asleep` wakes them, and
//! `watch` tells how the present lead is doing. `gone` says whether it can still lead,
//! `rule` who follows, and `follow` makes that so.

mod allowing;
mod asks;
mod asleep;
mod begin;
mod claude;
mod desk;
mod dismiss;
mod follow;
mod gone;
mod joined;
mod known;
mod open;
mod options;
mod places;
mod rule;
mod run;
mod state;
pub(crate) mod summary;
mod told;
mod watch;
mod wishes;

use std::{path::Path, sync::Arc};

use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{AgentStatus, Area, Knows, PeerAsked, Start, Tune};
use tokio::time::{Instant, sleep_until};

pub use self::claude::{FindClaude, NOT_INHERITED, Starter};
pub(crate) use self::{
    allowing::{allow, forbid},
    asks::{answer, handle, may_ask, ordered, stop},
    asleep::hook_ended,
    begin::{check_open, require_pin},
    claude::{is_id, letters},
    dismiss::dismiss,
    follow::wants_first,
    joined::handover,
    known::carry,
    open::{Open, claude_with, open_ones},
    options::check_model,
    places::forget as forget_folders,
    run::{run_with, run_within},
    state::State,
    watch::{can_start, leading},
};
use self::{
    begin::{begin_wanted, check},
    known::Place,
    state::{Wanted, What},
};
use crate::{
    DaemonError, RoleError, StartError,
    clients::By,
    house::House,
    hub::{Hub, lock, now},
    human, router, versions,
};

/// Does what was asked for, notices when the lead goes or comes back,
/// and wakes the Claudes that murmur started.
pub(crate) async fn run(house: Arc<House>) {
    let fleet = house.first().hub.fleet.clone();
    let mut changes = fleet.changes.subscribe();
    let mut next_folders = Instant::now();
    *lock(&fleet.starts.able) = house.starter.is_some();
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
        router::note_start(&house);
        for room in house.rooms_and_group() {
            if !room.hub.is_in_room() || room.hub.is_removed() {
                continue;
            }
            if folders_due {
                note_folders(&house, &room.hub);
            }
            due = due.min(watch::look(&house, &room.hub));
            due = due.min(follow::look(&house, &room.hub));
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
    There(MachineId, PeerAsked),
}

/// Whether `machine`, which can be this one, could start a Claude that leads now.
/// Returns what to do here if it is this one.
pub(crate) fn check_start(
    house: &House,
    hub: &Hub,
    machine: &Label,
    folder: Option<String>,
) -> Result<Found, DaemonError> {
    let (id, replaces) = hub.with(|active| {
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
        if id != engine.id() {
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
        Ok::<_, DaemonError>((id, engine.last_lead().map(|lead| lead.chosen)))
    })?;
    if id != hub.key.id() {
        return Ok(Found::There(id, PeerAsked::Lead { folder, replaces }));
    }
    let wanted = Wanted {
        machine: hub.key.id(),
        folder,
        what: What::Lead {
            replaces,
            tune: Tune::default(),
            why: None,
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

/// Asks `machine` to start it. The Human said yes to that, and `may_ask` looked if they
/// can prove it there.
pub(crate) async fn start(
    house: &House,
    hub: &Hub,
    (machine, folder): (&Label, Option<String>),
    by: &By,
) -> Result<(), DaemonError> {
    match check_start(house, hub, machine, folder)? {
        Found::Here(wanted) => want(hub, wanted),
        Found::There(id, asked) => {
            let pin = human::carried(hub, Area::Starts, by)?;
            let asked = human::ask(hub, id, &asked, Some((Knows::Pin, pin))).await;
            asked.map_err(|error| error.or_away(StartError::Away(machine.clone())))?;
        }
    }
    Ok(())
}

fn want(hub: &Hub, wanted: Wanted) {
    lock(&hub.fleet.starts.wanted).push(wanted);
    hub.fleet.starts.look.notify_one();
}

pub(crate) fn wait(hub: &Hub) -> Result<(), DaemonError> {
    hub.update(|engine| engine.wait_for_lead(now()))
}

/// Finds out where a lead of this room can start.
fn note_folders(house: &House, hub: &Hub) {
    let starts = &hub.fleet.starts;
    let mut found = Vec::new();
    if let Some(starter) = &house.starter
        && hub
            .with(|active| router::may_start(&hub.fleet.starts, &active.engine))
            .unwrap_or(false)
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
