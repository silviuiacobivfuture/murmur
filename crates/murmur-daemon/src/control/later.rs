//! Changes for machines that are away. They wait here, and the Human sees them, until
//! the machine is back or they take them back. Only what is safe to do later waits, see
//! `ControlKind::CanWait`.
//!
//! The PIN that shows the Human there is kept in memory only. After a restart the change
//! still waits, and goes on when the Human asks for the same again.
//!
//! Another network that a machine tries is confirmed from here too, since that also
//! means to wait for its connection.

use std::{
    mem::discriminant,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use murmur_core::{Label, MachineId};
use murmur_proto::{
    ArrangeAsk, ControlReply, Errand, Failure, Knows, LocalAsk, MAX_WAITING, PeerControl, Request,
    ScreenChange, Secret, WAITS_MILLIS, WaitingChange,
};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::Notify,
    time::{Instant, sleep, timeout},
};

use super::Target;
use crate::{
    ControlError, DaemonError,
    house::{House, hex},
    hub::{Hub, lock, now},
    human::Unheard,
    profile::{LATER, Profile, random},
};

/// How often to look for machines that are back, while something waits.
const LOOK: Duration = Duration::from_secs(1);
/// How long the PIN stays in memory.
const PIN_FOR: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Serialize, Deserialize)]
struct Waits {
    id: String,
    /// The room that both machines are in.
    via: [u8; 16],
    machine: MachineId,
    name: Label,
    errand: Errand,
    since: u64,
    problem: Option<Failure>,
    #[serde(skip)]
    pin: Option<(Secret, Pinned)>,
}

/// When the Human typed it.
#[derive(Clone, Copy)]
struct Pinned(Instant);

/// A network that another machine tries because this one asked.
#[derive(Clone, Serialize, Deserialize)]
struct Tries {
    id: String,
    via: [u8; 16],
    machine: MachineId,
    name: Label,
    until: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    waits: Vec<Waits>,
    tries: Vec<Tries>,
}

/// In `Fleet`.
#[derive(Default)]
pub(crate) struct State {
    kept: Mutex<Kept>,
    wake: Notify,
    /// The Human was asked once what other machines may do here.
    pub(super) offered: AtomicBool,
}

impl State {
    pub(crate) fn load(&self, profile: &Profile) {
        // Without the file nothing waits, and the Human asks again.
        *lock(&self.kept) = profile.load(LATER).ok().flatten().unwrap_or_default();
        let was = super::permit::was_answered(profile);
        self.offered.store(was, Ordering::Relaxed);
    }

    fn change<T>(
        &self,
        house: &House,
        change: impl FnOnce(&mut Kept) -> Result<T, DaemonError>,
    ) -> Result<T, DaemonError> {
        let mut kept = lock(&self.kept);
        let mut new = kept.clone();
        let done = change(&mut new)?;
        house.profile()?.save(LATER, &new)?;
        *kept = new;
        drop(kept);
        self.wake.notify_one();
        for room in house.rooms() {
            room.hub.changed();
        }
        Ok(done)
    }
}

impl Waits {
    fn pin(&self) -> Option<&Secret> {
        let (pin, at) = self.pin.as_ref()?;
        (at.0.elapsed() < PIN_FOR).then_some(pin)
    }

    /// Whether it is about the same setting of the same machine.
    fn is_same(&self, via: [u8; 16], machine: MachineId, errand: &Errand) -> bool {
        (self.via, self.machine) == (via, machine)
            && self.errand.room == errand.room
            && match (&self.errand.change, &errand.change) {
                // Each agent moves for itself.
                (
                    Request::Arrange(ArrangeAsk::MoveAgent { agent, .. }),
                    Request::Arrange(other),
                ) => {
                    matches!(other, ArrangeAsk::MoveAgent { agent: one, .. } if one == agent)
                }
                (Request::Local(one), Request::Local(other)) => is_same_local(one, other),
                (one, other) => discriminant(one) == discriminant(other),
            }
    }
}

/// The settings of the program are several in one request.
fn is_same_local(one: &LocalAsk, other: &LocalAsk) -> bool {
    match (one, other) {
        (LocalAsk::Screen { change: one }, LocalAsk::Screen { change: other }) => {
            match (one, other) {
                (
                    ScreenChange::Place { part, .. },
                    ScreenChange::Place {
                        part: other_part, ..
                    },
                ) => part == other_part,
                (one, other) => discriminant(one) == discriminant(other),
            }
        }
        (one, other) => discriminant(one) == discriminant(other),
    }
}

/// The machine carried `errand` out, so what waits for the same setting is over.
pub(super) fn replace(
    house: &House,
    hub: &Hub,
    target: &Target,
    errand: &Errand,
) -> Result<(), DaemonError> {
    let via = hub.room_id().ok_or(DaemonError::NoRoom)?;
    let is_same = |one: &Waits| one.is_same(via, target.id, errand);
    if !lock(&hub.fleet.control.kept).waits.iter().any(is_same) {
        return Ok(());
    }
    hub.fleet.control.change(house, |kept| {
        kept.waits.retain(|one| !is_same(one));
        Ok(())
    })
}

/// What waits for machines of the room.
pub(crate) fn waiting(hub: &Hub) -> Vec<WaitingChange> {
    let via = hub.room_id();
    let kept = lock(&hub.fleet.control.kept);
    let of_room = kept.waits.iter().filter(|one| Some(one.via) == via);
    of_room
        .map(|one| WaitingChange {
            id: one.id.clone(),
            machine: hub.machine_name(one.machine).unwrap_or(one.name.clone()),
            room: one.errand.room.clone(),
            change: one.errand.change.clone(),
            since: one.since,
            needs_pin: one.problem.is_none() && one.pin().is_none(),
            problem: one.problem.clone(),
        })
        .collect()
}

/// Has a change wait. It takes the place of an older one of the same setting.
pub(super) fn keep(
    house: &House,
    hub: &Hub,
    target: Target,
    errand: Errand,
    pin: Secret,
) -> Result<ControlReply, DaemonError> {
    let new = Waits {
        id: hex(&random::<16>()?),
        via: hub.room_id().ok_or(DaemonError::NoRoom)?,
        machine: target.id,
        name: target.name,
        errand,
        since: now(),
        problem: None,
        pin: Some((pin, Pinned(Instant::now()))),
    };
    let id = new.id.clone();
    hub.fleet.control.change(house, |kept| {
        kept.waits
            .retain(|old| !old.is_same(new.via, new.machine, &new.errand));
        if kept.waits.len() >= MAX_WAITING {
            return Err(ControlError::Full.into());
        }
        kept.waits.push(new);
        Ok(())
    })?;
    Ok(ControlReply::Waits { id })
}

pub(super) fn take_back(house: &House, hub: &Hub, id: &str) -> Result<(), DaemonError> {
    hub.fleet.control.change(house, |kept| {
        let before = kept.waits.len();
        kept.waits.retain(|one| one.id != id);
        match kept.waits.len() < before {
            true => Ok(()),
            false => Err(ControlError::Unknown.into()),
        }
    })
}

/// Tells the machine that it can be reached, as soon as that is so.
pub(super) fn confirm(
    house: &House,
    hub: &Hub,
    target: &Target,
    id: String,
    seconds: u64,
) -> Result<(), DaemonError> {
    let via = hub.room_id().ok_or(DaemonError::NoRoom)?;
    hub.fleet.control.change(house, |kept| {
        kept.tries.push(Tries {
            id,
            via,
            machine: target.id,
            name: target.name.clone(),
            until: now().saturating_add(seconds.min(3600) * 1000),
        });
        Ok(())
    })
}

pub(crate) async fn run(house: Arc<House>) {
    let fleet = house.first().hub.fleet.clone();
    let state = &fleet.control;
    loop {
        let kept = lock(&state.kept).clone();
        if kept.waits.is_empty() && kept.tries.is_empty() {
            state.wake.notified().await;
            continue;
        }
        for one in kept.tries {
            reach(&house, state, one).await;
        }
        for one in kept.waits {
            deliver(&house, state, one).await;
        }
        let _ = timeout(LOOK, state.wake.notified()).await;
        // Not at once again, or a change here would run in circles.
        sleep(Duration::from_millis(50)).await;
    }
}

fn hub_of(house: &House, via: [u8; 16]) -> Option<Arc<Hub>> {
    let mut rooms = house.rooms().into_iter();
    let room = rooms.find(|room| room.hub.room_id() == Some(via))?;
    Some(room.hub.clone())
}

async fn reach(house: &House, state: &State, one: Tries) {
    let target = Target {
        id: one.machine,
        name: one.name,
    };
    let hub = hub_of(house, one.via);
    let is_over = match &hub {
        None => true,
        Some(hub) if target.is_online(hub) => {
            let id = one.id.clone();
            match target.ask(hub, PeerControl::Keep { id }, None).await {
                Ok(_) => true,
                // It still has to change, or this is the connection from before.
                Err(Unheard::Away) => false,
                Err(Unheard::Other(error)) => {
                    let is_gone = error.failure().code == "control.no_trial";
                    if is_gone {
                        hub.problem(&error);
                    }
                    is_gone
                }
            }
        }
        Some(_) => false,
    };
    if is_over || one.until < now() {
        let _ = state.change(house, |kept| {
            kept.tries.retain(|other| other.id != one.id);
            Ok(())
        });
    }
}

async fn deliver(house: &House, state: &State, one: Waits) {
    let hub = hub_of(house, one.via);
    let is_old = one.since.saturating_add(WAITS_MILLIS) < now();
    let is_member = |hub: &Arc<Hub>| {
        hub.with(|active| Ok::<_, DaemonError>(active.engine.is_same_human(one.machine)))
            .unwrap_or(false)
    };
    let Some(hub) = hub.filter(|hub| !is_old && is_member(hub)) else {
        let _ = state.change(house, |kept| {
            kept.waits.retain(|other| other.id != one.id);
            Ok(())
        });
        return;
    };
    let target = Target {
        id: one.machine,
        name: one.name.clone(),
    };
    let (Some(pin), None, true) = (one.pin(), &one.problem, target.is_online(&hub)) else {
        return;
    };
    let ask = PeerControl::Do(Box::new(one.errand.clone()));
    let typed = Some((Knows::Pin, pin.clone()));
    let problem = match target.ask(&hub, ask, typed).await {
        Ok(_) => None,
        Err(Unheard::Away) => return,
        Err(Unheard::Other(error)) => Some(error.failure()),
    };
    let _ = state.change(house, |kept| {
        match problem {
            None => kept.waits.retain(|other| other.id != one.id),
            Some(_) => {
                let mut waits = kept.waits.iter_mut();
                if let Some(waits) = waits.find(|other| other.id == one.id) {
                    waits.problem = problem;
                    waits.pin = None;
                }
            }
        }
        Ok(())
    });
}
