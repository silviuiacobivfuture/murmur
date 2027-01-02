//! What the Human's machines tell each other about Plane: the accounts in the group of
//! own machines, and in a room who reads, and the list of tasks. Only between machines
//! of one Human with the same version, see `murmur_proto::Passage`.

use std::sync::Arc;

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{
    EntryId, Packed, PeerMessage, PlaneSeat, SharedAccounts, SharedTasks, Task, TaskId,
};
use quinn::SendStream;

use super::{Live, budget, elect::Elected, kept::Link, news};
use crate::{
    DaemonError,
    host::say,
    hub::{Hub, lock, now},
    own, shared, versions,
};

/// The last list, so that tasks can be seen while Plane is away.
const LIST: &str = "plane_tasks";

/// A list and how it is sent.
pub(crate) struct Shared {
    pub(super) list: SharedTasks,
    text: String,
}

/// What another machine should know.
#[derive(Default)]
pub(crate) struct ForPeer {
    seat: Option<PlaneSeat>,
    list: Option<Arc<Shared>>,
    accounts: Option<SharedAccounts>,
}

/// What it was told already.
#[derive(Default)]
pub(crate) struct Told {
    seat: Option<PlaneSeat>,
    list: Option<Arc<Shared>>,
    accounts: Option<SharedAccounts>,
}

/// Whether a machine may get anything of this, or of tasks at all. It belongs to the same Human, and
/// said on this connection that it has the same version.
pub(crate) fn may_share(hub: &Hub, engine: &Engine, peer: MachineId) -> bool {
    engine.is_member(peer) && engine.is_same_human(peer) && versions::is_sure(hub, engine, peer)
}

/// Under the lock of the engine, together with whether the machine is trusted.
pub(crate) fn for_peer(
    hub: &Hub,
    engine: &Engine,
    peer: MachineId,
) -> Result<ForPeer, DaemonError> {
    if !may_share(hub, engine, peer) {
        return Ok(ForPeer::default());
    }
    // The keys leave this machine here and nowhere else: never in a room.
    if own::is_place(hub) {
        let state = &hub.fleet.accounts;
        let now = state.now();
        return Ok(ForPeer {
            accounts: Some(SharedAccounts {
                accounts: now.kept.accounts.clone(),
                off: now.kept.off.clone(),
                reads: lock(&state.reads).values().cloned().collect(),
                lends: budget::lends(&state.budget),
            }),
            ..ForPeer::default()
        });
    }
    let live = lock(&hub.plane.live);
    Ok(ForPeer {
        seat: Some(live.seat(hub, engine)),
        list: live.list.clone().filter(|_| live.elected == Elected::Own),
        accounts: None,
    })
}

/// Sends what the other machine does not know yet.
pub(crate) async fn tell(
    send: &mut SendStream,
    now: ForPeer,
    told: &mut Told,
) -> Result<(), DaemonError> {
    if let Some(accounts) = now.accounts
        && told.accounts.as_ref() != Some(&accounts)
    {
        if let Ok(packed) = Packed::new(&accounts) {
            say(send, &PeerMessage::Accounts(packed)).await?;
        }
        told.accounts = Some(accounts);
    }
    if let Some(seat) = now.seat
        && told.seat.as_ref() != Some(&seat)
    {
        if let Ok(packed) = Packed::new(&seat) {
            say(send, &PeerMessage::Secret(packed)).await?;
        }
        told.seat = Some(seat);
    }
    if let Some(list) = now.list
        && !told
            .list
            .as_ref()
            .is_some_and(|old| Arc::ptr_eq(old, &list))
    {
        let packed = Packed::raw(list.text.clone());
        say(send, &PeerMessage::Tasks(packed)).await?;
        told.list = Some(list);
    }
    Ok(())
}

/// What another own machine says about the accounts. Only the group hears this: one
/// that says so in a room is not believed.
pub(crate) fn take_accounts(
    hub: &Hub,
    peer: MachineId,
    said: &Packed<SharedAccounts>,
) -> Result<(), DaemonError> {
    let Ok(said) = said.read() else {
        return Ok(());
    };
    let may = hub.with(|active| Ok::<_, DaemonError>(may_share(hub, &active.engine, peer)))?;
    if may && own::is_or_will_be_place(hub) {
        lock(&hub.fleet.accounts.heard).insert(peer, said);
        // `own` looks at it then.
        hub.changed();
    }
    Ok(())
}

/// What another machine says about its part in this room.
pub(crate) fn take_seat(
    hub: &Hub,
    peer: MachineId,
    said: &Packed<PlaneSeat>,
) -> Result<(), DaemonError> {
    let Ok(said) = said.read() else {
        return Ok(());
    };
    let may = hub.with(|active| Ok::<_, DaemonError>(may_share(hub, &active.engine, peer)))?;
    if !may {
        return Ok(());
    }
    let mut live = lock(&hub.plane.live);
    let old = live.seats.insert(peer, said.clone()).unwrap_or_default();
    let asks = said.refresh.is_some() && said.refresh != old.refresh;
    if asks && live.elected == Elected::Own {
        hub.plane.look_now();
    }
    drop(live);
    hub.changed();
    Ok(())
}

/// Forgets the tasks once Plane is disconnected. They stay there.
pub(super) fn forget(engine: &mut Engine, live: &mut Live) -> Result<(), DaemonError> {
    engine.set_plane(None);
    live.list = None;
    live.news.clear();
    live.problem = None;
    live.at = None;
    store(engine, "")
}

/// The list of the machine that reads.
pub(crate) fn take_list(
    hub: &Hub,
    peer: MachineId,
    said: &Packed<SharedTasks>,
) -> Result<(), DaemonError> {
    let Ok(list) = said.read() else {
        return Ok(());
    };
    if !news::is_fine(&list) {
        return Ok(());
    }
    let is_new = hub.update_from(peer, |engine| {
        if !may_share(hub, engine, peer) {
            return Ok(false);
        }
        let text = said.as_str().to_owned();
        let is_off = hub.fleet.accounts.now().kept.of(engine) == Link::Nothing;
        let mut live = lock(&hub.plane.live);
        // For a while two can ask. Whoever does so knows best what it wrote.
        if is_off || live.elected == Elected::Own {
            live.refused.insert(peer, (list, text));
            return Ok(false);
        }
        live.refused.remove(&peer);
        adopt(engine, &mut live, list, text, &[])
    });
    is_new.map(|_| ())
}

/// The list of the machine that reads now, if it came while this one still read itself. It
/// is told only once, and the next one can be minutes away.
pub(super) fn take_refused(engine: &mut Engine, live: &mut Live) -> Result<bool, DaemonError> {
    let Elected::Other(reader) = live.elected else {
        return Ok(false);
    };
    let found = live.refused.remove(&reader);
    live.refused.clear();
    load(engine, live);
    let known = live.list.as_ref().map(|known| known.list.plane.at);
    // It can have come long ago.
    match found.filter(|(list, _)| known.is_none_or(|at| at <= list.plane.at)) {
        Some((list, text)) => adopt(engine, live, list, text, &[]),
        None => Ok(false),
    }
}

/// This machine reads itself at the moment when another one tells the same list, read a
/// second later. Returns when that was.
#[cfg(test)]
pub(crate) fn hear_while_it_reads(hub: &Hub, peer: MachineId) -> Result<u64, DaemonError> {
    let (at, said) = {
        let mut live = lock(&hub.plane.live);
        live.elected = Elected::Own;
        let known = live.list.as_ref().ok_or(DaemonError::NoRoom)?;
        let mut list = known.list.clone();
        let at = list.plane.at.unwrap_or(0) + 1000;
        list.plane.at = Some(at);
        (at, Packed::new(&list).map_err(|_| DaemonError::NoRoom)?)
    };
    take_list(hub, peer, &said)?;
    Ok(at)
}

/// Makes a list the present one. `own` are tasks as murmur itself left them.
pub(super) fn adopt(
    engine: &mut Engine,
    live: &mut Live,
    list: SharedTasks,
    text: String,
    own: &[Task],
) -> Result<bool, DaemonError> {
    load(engine, live);
    if live.list.as_ref().is_some_and(|known| known.text == text) {
        return Ok(false);
    }
    if let Some(known) = &live.list {
        let mut before = known.list.tasks.clone();
        for task in own {
            before.retain(|one| one.id != task.id);
            before.push(task.clone());
        }
        news::add(&mut live.news, news::compare(&before, &list.tasks));
    }
    store(engine, &text)?;
    engine.set_plane(Some(list.clone()));
    live.list = Some(Arc::new(Shared { list, text }));
    Ok(true)
}

fn store(engine: &Engine, text: &str) -> Result<(), DaemonError> {
    shared::save(engine, LIST, &(now(), text))
}

/// What was there before the daemon started. If it is damaged, a new list comes.
pub(super) fn load(engine: &mut Engine, live: &mut Live) {
    if std::mem::replace(&mut live.is_loaded, true) {
        return;
    }
    let stored = shared::load::<String>(engine, LIST).ok().flatten();
    let Some((_, text)) = stored else { return };
    if let Ok(list) = serde_json::from_str::<SharedTasks>(&text) {
        engine.set_plane(Some(list.clone()));
        live.list = Some(Arc::new(Shared { list, text }));
    }
}

/// For each machine the older of two entries: what both lists have.
pub(super) fn least(a: &[EntryId], b: &[EntryId]) -> Vec<EntryId> {
    let both = a.iter().filter_map(|one| {
        let other = b.iter().find(|other| other.author == one.author)?;
        Some(EntryId {
            author: one.author,
            sequence: one.sequence.min(other.sequence),
        })
    });
    both.collect()
}

pub(super) fn is_of(task: &Task, project: &str) -> bool {
    matches!(&task.id, Some(TaskId::Plane { project: id, .. }) if id.0 == project)
}
