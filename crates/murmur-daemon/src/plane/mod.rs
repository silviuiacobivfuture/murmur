//! The connection to Plane, where tasks are kept. One machine asks it: the main
//! one, or whoever stands in for it. The Human's other machines get the list.
//!
//! - `keep`: the key, and which machines have it.
//! - `elect`: which machine asks.
//! - `asker`: when it does, and what it says if Plane is silent.
//! - `desk`, `read`, `write`, `change`: the work itself, on a thread of its own.
//! - `publish`: the list for all machines, from what the desk read.
//! - `grant`: asking the Human before another machine gets the key.
//! - `labels`: who a task belongs to, as Plane shows it.
//! - `shelf`: what is known of a project.
//! - `news`: how much fits into that list, and what somebody did in Plane.
//! - `share`: what machines tell each other about all that.
//! - `setup`: looking at a key, connecting and disconnecting.
//! - `port`: what comes from the engine.
//!
//! The key is never in the log, a status, an error or an event. Which Plane it is,
//! who the Human is there, and which projects agents have, is in the log, with the
//! Human's yes. A key that was typed for another Plane is not used.

mod asker;
mod change;
mod comment;
mod desk;
mod elect;
mod grant;
mod keep;
mod labels;
mod news;
mod port;
mod problem;
mod publish;
mod read;
mod repair;
mod setup;
mod share;
mod shelf;
mod write;

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use murmur_core::MachineId;
use murmur_engine::EngineError;
use murmur_proto::{Failure, PlaneInfo, PlanePerson, Refused, SharedSecret};
use tokio::sync::{Notify, oneshot};

pub(crate) use self::news::{Happened, News};
pub use self::problem::PlaneProblem;
use self::{elect::Elected, keep::What, share::Shared};
pub(crate) use self::{
    grant::{answer, is_grant, named, waiting},
    setup::{check, connect, disconnect, projects, typed},
    share::{ForPeer, Told, for_peer, may_share, take_list, take_secret, tell},
};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
};

/// Part of each room.
#[derive(Default)]
pub(crate) struct State {
    is_running: AtomicBool,
    live: Mutex<Live>,
    /// Somebody wants to see now what is new.
    at_once: AtomicBool,
    poke: Notify,
}

/// What the last look found.
#[derive(Default)]
struct Live {
    /// Who should have the key, in order. Empty until this machine knows.
    keepers: Vec<MachineId>,
    elected: Elected,
    /// The stamp of the key that a machine which should have it has.
    confirmed: u64,
    /// A key whose stamp is in the future.
    early: Option<(MachineId, SharedSecret)>,
    list: Option<Arc<Shared>>,
    is_loaded: bool,
    /// When Plane last answered here.
    at: Option<u64>,
    problem: Option<Failure>,
    news: Vec<News>,
    /// When somebody pressed "Refresh" here, for the machine that asks.
    refresh: Option<u64>,
    refreshed: BTreeMap<MachineId, u64>,
}

/// Sees to it that every room has its asker.
pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        for room in house.rooms() {
            if !room.hub.plane.is_running.swap(true, Ordering::Relaxed) {
                room.hub.spawn(asker::run(house.clone(), room.hub.clone()));
            }
        }
        if changes.changed().await.is_err() {
            return;
        }
    }
}

/// The connection of a room, for `Status::plane`. Never has the key.
pub(crate) fn info(hub: &Hub) -> Option<PlaneInfo> {
    let found = hub.with(|active| {
        let engine = &mut active.engine;
        let (_, kept) = keep::read(engine)?;
        let mut live = lock(&hub.plane.live);
        share::load(engine, &mut live);
        let list = live.list.as_ref().map(|list| list.list.plane.clone());
        let mut info = match (&kept.what, list) {
            (What::Off, _) | (What::Nothing | What::Elsewhere, None) => return Ok(None),
            (What::Here(key), list) => {
                let is_same = |info: &PlaneInfo| {
                    info.address == key.address && info.workspace == key.workspace
                };
                let list = list.filter(is_same);
                let mut info = publish::described(key, list.as_ref());
                info.keepers = keep::holders(engine, &kept, &live.keepers);
                info
            }
            (_, Some(info)) => info,
        };
        let name = |machine: MachineId| {
            let machines = engine.machines().into_iter();
            let mut found = machines.filter(|(id, _)| *id == machine);
            found.next().map(|(_, name)| name.to_string())
        };
        info.asker = None;
        match live.elected {
            Elected::Own => {
                info.asker = name(engine.id());
                info.problem = live.problem.clone();
            }
            Elected::Other(machine) => info.asker = name(machine),
            Elected::Waiting => {}
            Elected::Nobody => info.problem = Some(Failure::from(&Refused::PlaneNoKey)),
        }
        info.at = info.at.max(live.at);
        info.you = engine.you_in_plane().cloned();
        // Every machine sees it from the log, also one without the key.
        if !port::is_allowed(engine, &info.address, &info.workspace) {
            let other = PlaneProblem::Other(info.address.clone());
            info.problem = Some(Failure::from(&other));
        }
        info.unsent = port::unsent(engine).len();
        let lost = keep::lost(engine, &kept);
        if kept.what.key().is_some() && !lost.is_empty() {
            info.problem = Some(Failure::from(&PlaneProblem::Lost(lost)));
        }
        Ok::<_, DaemonError>(Some(info))
    });
    found.ok().flatten()
}

/// Looks at Plane at once, whichever machine asks it.
pub(crate) async fn refresh(hub: &Hub) -> Result<(), DaemonError> {
    let elected = lock(&hub.plane.live).elected;
    if info(hub).is_none() {
        return Err(Refused::PlaneNotConnected.into());
    }
    match elected {
        Elected::Own => hub.plane.look_now(),
        Elected::Other(_) => {
            lock(&hub.plane.live).refresh = Some(now());
            hub.changed();
        }
        Elected::Waiting | Elected::Nobody => return Err(Refused::PlaneNoKey.into()),
    }
    Ok(())
}

/// What somebody did in Plane since this was last asked, on every machine. Changes
/// of one task are told together.
pub(crate) fn take_news(hub: &Hub) -> Vec<News> {
    std::mem::take(&mut lock(&hub.plane.live).news)
}

/// Gives back what could not be kept.
pub(crate) fn return_news(hub: &Hub, mut news: Vec<News>) {
    let mut live = lock(&hub.plane.live);
    news.append(&mut live.news);
    live.news = news;
}

impl State {
    fn look_now(&self) {
        self.at_once.store(true, Ordering::Relaxed);
        self.poke.notify_one();
    }
}

/// Runs what blocks on a thread of its own. The runtime would wait for one of its
/// own before the daemon can end, and Plane may take a minute to answer.
async fn aside<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, DaemonError> {
    let (say, heard) = oneshot::channel();
    std::thread::Builder::new()
        .name("plane".into())
        .spawn(move || _ = say.send(work()))?;
    Ok(heard.await.map_err(|_| EngineError::Internal)?)
}

fn person(user: &murmur_plane::User) -> PlanePerson {
    PlanePerson {
        id: shelf::plane_id(user.id),
        name: user.name.clone(),
    }
}

#[cfg(test)]
pub(crate) mod tests;
