//! What the Human's machines tell each other about Plane: the key to those that
//! keep it, and the list of tasks to all. Only between machines of one Human with
//! the same version, see `murmur_proto::Passage`.

use std::sync::Arc;

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{
    EntryId, Packed, PeerMessage, SharedSecret, SharedTasks, Task, TaskId, is_same_version,
};
use quinn::SendStream;

use super::{
    Live,
    elect::Elected,
    keep::{self, Taken, What},
    news,
};
use crate::{
    DaemonError,
    host::say,
    hub::{Hub, lock, now},
    shared,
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
    secret: Option<SharedSecret>,
    list: Option<Arc<Shared>>,
}

/// What it was told already.
#[derive(Default)]
pub(crate) struct Told {
    secret: Option<SharedSecret>,
    list: Option<Arc<Shared>>,
}

/// Whether a machine may get anything of this. It belongs to the same Human, and
/// said that it has the same version.
fn may_share(hub: &Hub, engine: &Engine, peer: MachineId) -> bool {
    let facts = hub.fleet.of(peer);
    let is_same = |version: &str| is_same_version(version, env!("CARGO_PKG_VERSION"));
    engine.is_member(peer)
        && engine.is_same_human(peer)
        && facts.is_some_and(|facts| is_same(&facts.version))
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
    let live = lock(&hub.plane.live);
    let mut secret = keep::share(engine, &live.keepers, peer)?;
    if live.elected == Elected::Other(peer) && live.refresh.is_some() {
        let said = secret.get_or_insert(SharedSecret {
            changed: 0,
            plane: None,
            off: false,
            refresh: None,
        });
        said.refresh = live.refresh;
    }
    let is_asker = live.elected == Elected::Own;
    Ok(ForPeer {
        secret,
        list: live.list.clone().filter(|_| is_asker),
    })
}

/// Sends what the other machine does not know yet.
pub(crate) async fn tell(
    hub: &Hub,
    peer: MachineId,
    send: &mut SendStream,
    now: ForPeer,
    told: &mut Told,
) -> Result<(), DaemonError> {
    // First the key: whoever learns that Plane was disconnected drops the list.
    if let Some(secret) = now.secret
        && told.secret.as_ref() != Some(&secret)
    {
        if let Ok(packed) = Packed::new(&secret) {
            say(send, &PeerMessage::Secret(packed)).await?;
        }
        if secret.plane.is_some() {
            hub.with(|active| keep::gave(&active.engine, secret.changed, peer))?;
        }
        told.secret = Some(secret);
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

/// What another machine says about the key.
pub(crate) fn take_secret(
    hub: &Hub,
    peer: MachineId,
    said: &Packed<SharedSecret>,
) -> Result<(), DaemonError> {
    let Ok(mut said) = said.read() else {
        return Ok(());
    };
    let refresh = said.refresh.take();
    let is_new = hub.with(|active| {
        let engine = &mut active.engine;
        if !may_share(hub, engine, peer) {
            return Ok(false);
        }
        let mut live = lock(&hub.plane.live);
        if let Some(at) = refresh
            && live.refreshed.insert(peer, at) != Some(at)
            && live.elected == Elected::Own
        {
            hub.plane.look_now();
        }
        match said.changed {
            // It only asks to look at Plane.
            0 => Ok(false),
            _ => settle(engine, &mut live, peer, said),
        }
    })?;
    if is_new {
        hub.changed();
    }
    Ok(())
}

/// Whether anything is different now.
pub(super) fn settle(
    engine: &mut Engine,
    live: &mut Live,
    peer: MachineId,
    said: SharedSecret,
) -> Result<bool, DaemonError> {
    match keep::take(engine, peer, &said)? {
        Taken::New => {
            if said.off {
                forget(engine, live)?;
            }
            Ok(true)
        }
        Taken::Confirmed(stamp) => {
            live.confirmed = live.confirmed.max(stamp);
            keep::release(engine, &live.keepers, live.confirmed)
        }
        Taken::Known => Ok(false),
        Taken::Ahead => {
            live.early = Some((peer, said));
            Ok(false)
        }
    }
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

/// The list of the machine that asks Plane.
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
        if !may_share(hub, engine, peer) || keep::read(engine)?.1.what == What::Off {
            return Ok(false);
        }
        let mut live = lock(&hub.plane.live);
        // For a while two can ask. Whoever does so knows best what it wrote.
        if live.elected == Elected::Own {
            return Ok(false);
        }
        adopt(engine, &mut live, list, said.as_str().to_owned(), &[])
    });
    is_new.map(|_| ())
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
