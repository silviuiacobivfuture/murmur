//! The connection to Plane, where tasks are kept. Every machine of the Human has the
//! keys and writes to Plane itself. In each room one of them reads for all.
//!
//! - `accounts`, `kept`: the accounts with their keys, and which one a room has.
//! - `old`: what rooms had until 0.8.
//! - `budget`: how many requests each machine may send.
//! - `elect`, `turn`: which machine reads, and which one writes what.
//! - `asker`: when to do what, and what to say if Plane is silent.
//! - `desk`, `read`, `write`, `change`: the work itself, on a thread of its own.
//! - `alone`: the same for a machine that only writes.
//! - `publish`: the list for all machines, from what the desk read.
//! - `labels`: who a task belongs to, as Plane shows it.
//! - `fields`, `goals`, `order`: priority, dates and size, the module of a goal, and what
//!   comes before a task.
//! - `shelf`: what is known of a project.
//! - `news`: how much fits into that list, and what somebody did in Plane.
//! - `share`: what machines tell each other about all that.
//! - `setup`, `choose`: looking at a key, connecting, choosing and disconnecting.
//! - `port`: what comes from the engine.
//!
//! The key is never in the log, a status, an error or an event. Which Plane it is,
//! who the Human is there, and which projects a room has, is in the log, with the
//! Human's yes. A key that was typed for another Plane is not used.

mod accounts;
mod alone;
mod asker;
mod authors;
mod budget;
mod change;
mod choose;
mod comment;
mod desk;
mod elect;
mod fields;
mod goals;
mod kept;
mod labels;
mod news;
mod old;
mod order;
mod orders;
mod port;
mod problem;
mod publish;
mod read;
mod repair;
mod setup;
mod share;
mod shelf;
mod story;
mod turn;
mod write;

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use murmur_core::MachineId;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Failure, PlaneInfo, PlanePerson, PlaneSeat, Refused, SharedTasks};
use tokio::sync::{Notify, oneshot};

pub(crate) use self::news::{Happened, News};
pub use self::problem::PlaneProblem;
#[cfg(test)]
pub(crate) use self::share::hear_while_it_reads;
pub(crate) use self::{
    accounts::{
        State as Accounts, accounts_here, carry_late, carry_over, forget_holders, only_on, settle,
    },
    choose::{disconnect, list as list_accounts, rename, use_here},
    setup::{Wanted, check, connect, projects, typed},
    share::{ForPeer, Told, for_peer, may_share, take_accounts, take_list, take_seat, tell},
};
use self::{elect::Elected, kept::Link, share::Shared};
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
    elected: Elected,
    /// Since when this machine reads, as it tells the others.
    reads: Option<u64>,
    /// Plane does not answer here. Another machine may have more luck.
    fails: Option<Instant>,
    /// What the others said about their part.
    seats: BTreeMap<MachineId, PlaneSeat>,
    list: Option<Arc<Shared>>,
    /// Lists with their text that came while this machine read itself.
    refused: BTreeMap<MachineId, (SharedTasks, String)>,
    is_loaded: bool,
    /// When Plane last answered here.
    at: Option<u64>,
    problem: Option<Failure>,
    news: Vec<News>,
    /// When somebody pressed "Refresh" here, for the machine that reads.
    refresh: Option<u64>,
}

impl Live {
    fn seat(&self, hub: &Hub, engine: &Engine) -> PlaneSeat {
        let link = hub.fleet.accounts.now().kept.of(engine);
        PlaneSeat {
            has_key: matches!(link, Link::Here(..)),
            reads: self.reads,
            fails: self.fails.is_some(),
            refresh: self.refresh,
        }
    }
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
    let now = hub.fleet.accounts.now();
    let found = hub.with(|active| {
        let engine = &mut active.engine;
        // Tasks of a room are its owner's.
        if !engine.is_owners() {
            return Ok(None);
        }
        let link = now.kept.of(engine);
        let mut live = lock(&hub.plane.live);
        share::load(engine, &mut live);
        let list = live.list.as_ref().map(|list| list.list.plane.clone());
        let mut info = match &link {
            Link::Nothing => return Ok(None),
            Link::Here(one, key) => {
                let list = list
                    .filter(|info| info.address == key.address && info.workspace == key.workspace);
                let mut info = publish::described(key, list.as_ref());
                info.keepers = now.holders.get(&one.id).cloned().unwrap_or_default();
                let name = now.names.get(&one.id).unwrap_or(&one.name);
                info.connection = Some((one.id.clone(), name.clone()));
                info
            }
            Link::Away => away(engine, list)?,
        };
        let name = |machine: MachineId| {
            let machines = engine.machines().into_iter();
            let mut found = machines.filter(|(id, _)| *id == machine);
            found.next().map(|(_, name)| name.to_string())
        };
        info.asker = match live.elected {
            Elected::Own => name(engine.id()),
            Elected::Other(machine) => name(machine),
            Elected::Waiting | Elected::Nobody => None,
        };
        // Whoever reads knows best. Another one says what is wrong with its writing.
        if live.elected == Elected::Own || live.problem.is_some() {
            info.problem.clone_from(&live.problem);
        }
        info.at = info.at.max(live.at);
        info.you = engine.you_in_plane().cloned();
        info.unsent = port::unsent(engine).len();
        if let Link::Here(one, _) = &link
            && let Some(lost) = now.lost.get(&one.id)
        {
            info.problem = Some(Failure::from(&PlaneProblem::Lost(lost.clone())));
        }
        if link == Link::Away {
            let last = std::mem::take(&mut info.keepers);
            info.problem = Some(Failure::from(&PlaneProblem::Away(last)));
        }
        Ok::<_, DaemonError>(Some(info))
    });
    found.ok().flatten()
}

/// The room is connected, and the key is on a machine that was not on since.
fn away(engine: &Engine, list: Option<PlaneInfo>) -> Result<PlaneInfo, DaemonError> {
    let plane = engine.allowed_plane().ok_or(Refused::PlaneNotConnected)?;
    let nobody = PlanePerson {
        id: murmur_proto::PlaneId(String::new()),
        name: String::new(),
    };
    let fits = |info: &PlaneInfo| (info.address.as_str(), info.workspace.as_str()) == plane;
    let known = list.filter(fits);
    Ok(PlaneInfo {
        address: plane.0.into(),
        workspace: plane.1.into(),
        account: known.as_ref().map_or(nobody, |info| info.account.clone()),
        you: None,
        asker: None,
        keepers: known
            .as_ref()
            .map_or_else(Vec::new, |info| info.keepers.clone()),
        at: known.and_then(|info| info.at),
        unsent: 0,
        problem: None,
        connection: None,
    })
}

/// Looks at Plane at once, whichever machine reads.
pub(crate) async fn refresh(hub: &Hub) -> Result<(), DaemonError> {
    let elected = lock(&hub.plane.live).elected;
    if info(hub).is_none() {
        return Err(Refused::PlaneNotConnected.into());
    }
    match elected {
        // The one that is about to begin looks at once anyway.
        Elected::Own | Elected::Waiting => hub.plane.look_now(),
        Elected::Other(_) => {
            lock(&hub.plane.live).refresh = Some(now());
            hub.changed();
        }
        Elected::Nobody => return Err(Refused::PlaneNoKey.into()),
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
