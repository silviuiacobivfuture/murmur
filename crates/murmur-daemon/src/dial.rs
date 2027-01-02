//! Finds the room's other machines and connects to them.

use std::{
    collections::BTreeSet,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};

use murmur_core::MachineId;
use murmur_net::NetError;
use murmur_pair::PairError;
use murmur_proto::{LogLevel, LogPart, encode};

use crate::{
    DaemonError,
    find::identify,
    hub::{ADDRESSES, Hub, Net, Places, lock, now},
    link::start,
    log, nets,
};

const DIAL_TIMEOUT: Duration = Duration::from_secs(4);
const RETRY_FIRST: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(60);
/// After this many rounds, addresses are looked up only once in as many. It
/// starts a program and contacts every machine that is not known.
const SEARCHES: u32 = 5;

/// Dials every member that is not connected, for as long as the daemon runs.
/// Each attempt has its own task, so an offline machine delays no other. Does
/// nothing while all members are connected.
pub(crate) async fn connector(hub: Arc<Hub>, net: Net) {
    let mut delay = RETRY_FIRST;
    let mut round = 0_u32;
    loop {
        let absent = absent(&hub);
        let mut waiting = false;
        if !absent.is_empty() {
            nets::refresh(&hub).await;
            // It goes on looking, since the net may change at any time.
            waiting = !nets::may_dial(&hub);
        }
        let (held, due) = held(&hub, &absent);
        let free: BTreeSet<_> = absent.difference(&held).copied().collect();
        if !free.is_empty() && !waiting {
            dial(&hub, &net, &free);
            if round < SEARCHES || round.is_multiple_of(SEARCHES) {
                locate(&hub, &net).await;
            }
        }
        let next = match due {
            Some(due) if free.is_empty() => Some(due),
            Some(due) => Some(due.min(delay)),
            None => (!free.is_empty()).then_some(delay),
        };
        let pause = async {
            match next {
                Some(next) => tokio::time::sleep(next).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = hub.look.notified() => (delay, round) = (RETRY_FIRST, 0),
            () = pause => {
                delay = (delay * 2).min(RETRY_MAX);
                round = round.wrapping_add(1);
            }
        }
    }
}

/// Machines to leave alone for now, and how long until the first may be tried.
fn held(hub: &Hub, absent: &BTreeSet<MachineId>) -> (BTreeSet<MachineId>, Option<Duration>) {
    let now = Instant::now();
    let holds = lock(&hub.holds);
    let waits: Vec<_> = holds
        .iter()
        .filter(|(id, _)| absent.contains(id))
        .filter_map(|(id, hold)| Some((*id, hold.left(now)?)))
        .collect();
    let due = waits.iter().map(|(_, left)| *left).min();
    (waits.into_iter().map(|(id, _)| id).collect(), due)
}

/// Reserves an address while it is being tried.
struct Attempt(Arc<Hub>, SocketAddr);

impl Attempt {
    fn begin(hub: &Arc<Hub>, address: SocketAddr) -> Option<Self> {
        let is_free = lock(&hub.trying).insert(address);
        is_free.then(|| Self(hub.clone(), address))
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        lock(&self.0.trying).remove(&self.1);
    }
}

pub(crate) fn absent(hub: &Hub) -> BTreeSet<MachineId> {
    let own = hub.key.id();
    let wanted = hub.with(|active| {
        let mut wanted: BTreeSet<_> = active.engine.machines().into_iter().map(|m| m.0).collect();
        if wanted.is_empty() {
            wanted.extend(active.enrolment.introducer);
        } else if !wanted.contains(&own) {
            wanted.clear();
        }
        Ok::<_, DaemonError>(wanted)
    });
    let links = lock(&hub.links);
    let wanted = wanted.unwrap_or_default().into_iter();
    wanted
        .filter(|id| *id != own && !links.contains_key(id))
        .collect()
}

/// Tries the last known address of each absent machine, and the one another
/// member reported.
fn dial(hub: &Arc<Hub>, net: &Net, absent: &BTreeSet<MachineId>) {
    let known: BTreeSet<_> = {
        let (addresses, hints) = (lock(&hub.addresses), lock(&hub.hints));
        let known = absent.iter().flat_map(|id| {
            let both = [addresses.get(id), hints.get(id)];
            both.into_iter().flatten().map(|address| (*id, *address))
        });
        known.collect()
    };
    for (id, address) in known {
        try_at(hub, net, id, address);
    }
}

fn try_at(hub: &Arc<Hub>, net: &Net, id: MachineId, address: SocketAddr) {
    let Some(attempt) = Attempt::begin(hub, address) else {
        return;
    };
    let Some(room) = hub.room_id() else {
        return;
    };
    let (hub, net) = (hub.clone(), net.clone());
    hub.clone().spawn(async move {
        let connect = net.connect(address, &room, id);
        let result = tokio::time::timeout(DIAL_TIMEOUT, connect).await;
        drop(attempt);
        match result {
            Ok(Ok(peer)) => start(&hub, peer, true),
            // The address now belongs to another machine.
            Ok(Err(NetError::WrongMachine)) => {
                for known in [&hub.addresses, &hub.hints] {
                    let mut known = lock(known);
                    if known.get(&id) == Some(&address) {
                        known.remove(&id);
                    }
                }
                hub.look.notify_one();
            }
            _ => {}
        }
    });
}

/// Finds out which machine is at each address that is not known yet.
async fn locate(hub: &Arc<Hub>, net: &Net) {
    let Ok(candidates) = hub.network.candidates().await else {
        return;
    };
    let own = net.port().local_address().ok();
    let known: Vec<_> = lock(&hub.addresses).values().copied().collect();
    for address in candidates {
        if Some(address) == own || known.contains(&address) {
            continue;
        }
        let Some(attempt) = Attempt::begin(hub, address) else {
            continue;
        };
        let (hub, net) = (hub.clone(), net.clone());
        hub.clone().spawn(async move {
            let room = hub.room_id();
            let found = identify(&net, address, room.as_ref()).await;
            drop(attempt);
            let Some(id) = found else { return };
            hub.found(id, address);
            // Dials here instead of asking for another search. A machine with
            // two addresses would otherwise cause one search after the other.
            let is_absent = BTreeSet::from([id]);
            if absent(&hub).contains(&id) && held(&hub, &is_absent).0.is_empty() {
                try_at(&hub, &net, id, address);
            }
        });
    }
}

impl Hub {
    /// Stores where members were last reached, for the next start. Some cannot
    /// be found in any other way.
    pub(crate) fn remember_addresses(&self) -> Result<(), DaemonError> {
        let known = lock(&self.addresses).clone();
        self.with(|active| {
            let engine = &active.engine;
            let known: Places = known
                .into_iter()
                .filter(|(id, _)| engine.is_member(*id))
                .collect();
            let bytes = encode(&known).map_err(|_| PairError::Internal)?;
            if engine.setting(ADDRESSES)?.as_ref() != Some(&bytes) {
                engine.set_setting(ADDRESSES, &bytes)?;
            }
            Ok::<_, DaemonError>(())
        })
    }
}

/// Notices when this machine was asleep, since old connections are then dead.
pub(crate) async fn watch_sleep(hub: Arc<Hub>, is_first: bool) {
    const STEP: Duration = Duration::from_secs(10);
    loop {
        // The monotonic clock may stop during sleep; the wall clock does not.
        let (wall, steady) = (now(), tokio::time::Instant::now());
        tokio::time::sleep(STEP).await;
        let drift = now().saturating_sub(wall);
        if drift > (steady.elapsed() + STEP * 2).as_millis() as u64 {
            // Every room has its own watch; one of them writes it down.
            if is_first {
                let text = format!(
                    "This computer slept for {}",
                    log::span(Duration::from_millis(drift))
                );
                hub.log(log::record(LogLevel::Info, LogPart::Machine, text));
            }
            for link in lock(&hub.links).values() {
                link.peer.connection.close(0_u32.into(), b"asleep");
            }
            for hold in lock(&hub.holds).values_mut() {
                hold.hurry();
            }
            hub.look.notify_one();
        }
    }
}
