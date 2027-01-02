//! What this machine knows about the versions of the others, and the one entry
//! about them for the Human. What waits because of them is the engine's part, see
//! `murmur_engine`. Here is what cannot wait, and who is asked to update.
//!
//! Nobody gets stuck: messages wait for as long as it takes, a machine that is
//! away does its update when it is back, one that cannot be updated can be
//! removed, or the others go back to its version.

use std::{cmp::Ordering, collections::BTreeSet, sync::Arc, time::Duration};

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_net::Peer;
use murmur_proto::{
    FACTS_PROTOCOL, Failure, MachineVersion, Refused, Update, UpdateAnswer, Versions,
};
use semver::Version;
use serde::Deserialize;

use crate::{
    DaemonError, files,
    fleet::Fleet,
    hub::{Active, Hub, lock, now},
};

/// For a machine that was away since this one runs with its version.
const NOT_HEARD: &str = "?";
/// The version of this program.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Longer than any version of murmur.
const MAX_VERSION: usize = 64;
/// Once two machines have the same version, a message that is still unanswered
/// after this long never arrived. The receiver needs a moment to say so.
const LOST_AFTER: Duration = Duration::from_secs(60);

/// What a machine says about its version arrives right after it connects.
const HEARD_WITHIN: Duration = Duration::from_secs(5);

/// All that has to be readable in `Facts` of a murmur that is much newer.
#[derive(Deserialize)]
struct Said {
    version: String,
}

/// What a machine says about its version, made safe to show and to keep. Empty if
/// it cannot be read.
fn said(facts: &str) -> String {
    let said = serde_json::from_str::<Said>(facts);
    let is_plain = |c: char| c.is_ascii_alphanumeric() || ".-+".contains(c);
    said.map_or_else(|_| String::new(), |said| said.version)
        .chars()
        .take_while(|c| is_plain(*c))
        .take(MAX_VERSION)
        .collect()
}

/// Compares two versions. One that is none is older than all others.
pub(crate) fn compare(one: &str, other: &str) -> Ordering {
    let read = |version: &str| Version::parse(version).ok();
    match (read(one), read(other)) {
        // What follows a plus says nothing about which is newer.
        (Some(one), Some(other)) => one.cmp_precedence(&other),
        (one, other) => one.is_some().cmp(&other.is_some()),
    }
}

/// Notes that a machine is too old to say its version.
pub(crate) fn greeted(hub: &Arc<Hub>, peer: &Peer) -> Result<(), DaemonError> {
    let protocol = lock(&hub.links).get(&peer.id).and_then(|l| l.protocol);
    match protocol.is_some_and(|protocol| protocol < FACTS_PROTOCOL) {
        true => note(hub, peer, String::new()),
        false => Ok(()),
    }
}

/// Takes the version from what a machine says about itself. It cannot change
/// during a connection, so only the first one counts.
pub(crate) fn heard(hub: &Arc<Hub>, peer: &Peer, facts: &str) -> Result<(), DaemonError> {
    note(hub, peer, said(facts))
}

fn note(hub: &Arc<Hub>, peer: &Peer, version: String) -> Result<(), DaemonError> {
    {
        let mut links = lock(&hub.links);
        let link = links.get_mut(&peer.id);
        let Some(link) = link.filter(|link| link.version.is_none()) else {
            return Ok(());
        };
        link.version = Some(version);
    }
    confirm(hub, peer)?;
    look_for_lost(hub, peer);
    Ok(())
}

/// Tells the engine. Also after entries arrived: they can be older than what the
/// machine said about itself.
pub(crate) fn confirm(hub: &Arc<Hub>, peer: &Peer) -> Result<(), DaemonError> {
    let link = lock(&hub.links).get(&peer.id).map(|l| l.version.clone());
    let Some(version) = link.flatten() else {
        return Ok(());
    };
    let is_known = |active: &mut Active| {
        let known = active.engine.version_of(peer.id) == Some(&version);
        Ok::<_, DaemonError>(known)
    };
    if hub.with(is_known)? {
        return Ok(());
    }
    let is_new = hub.update_from(peer.id, |engine| {
        engine.heard_version(peer.id, Some(&version), now())
    })?;
    if is_new == Some(true) {
        hub.tell(murmur_proto::Activity::HistoryChanged);
        // Nobody could fetch the files of messages that waited.
        files::fetch_missing(hub);
    }
    Ok(())
}

/// Sends again what the other machine lost while it was older.
fn look_for_lost(hub: &Arc<Hub>, peer: &Peer) {
    let (task_hub, peer) = (hub.clone(), peer.clone());
    hub.spawn(async move {
        tokio::select! {
            () = tokio::time::sleep(LOST_AFTER) => {}
            _ = peer.connection.closed() => return,
        }
        let known = lock(&task_hub.links).get(&peer.id).and_then(|link| {
            let is_same = link.peer.connection.stable_id() == peer.connection.stable_id();
            link.known.clone().filter(|_| is_same)
        });
        let Some(known) = known.map(|known| known.versions()) else {
            return;
        };
        let sent = task_hub.with(|active| active.engine.send_lost_again(peer.id, &known, now()));
        if sent.is_ok_and(|count| count > 0) {
            task_hub.changed();
        }
    });
}

/// Refuses what needs the same version on another machine and cannot wait.
pub(crate) fn require_same(hub: &Hub, machine: MachineId) -> Result<(), DaemonError> {
    hub.with(|active| require_same_in(&active.engine, machine))
}

pub(crate) fn require_same_in(engine: &Engine, machine: MachineId) -> Result<(), DaemonError> {
    if !engine.has_other_version(machine) {
        return Ok(());
    }
    let name = name_of(engine, machine).map_or_else(|| "it".into(), |name| name.to_string());
    let theirs = engine.version_of(machine).unwrap_or_default();
    Err(Refused::Versions {
        machine: name,
        theirs: match theirs {
            "" => "0.1.1 or older".into(),
            theirs => theirs.into(),
        },
        ours: engine.own_version().into(),
    }
    .into())
}

/// Whether work may pass between this and another machine now.
pub(crate) fn may_work(hub: &Hub, machine: MachineId) -> bool {
    let is_other =
        hub.with(|active| Ok::<_, DaemonError>(active.engine.has_other_version(machine)));
    is_other.is_ok_and(|is_other| !is_other)
}

/// As `may_work`, for one that asks. After its update it can know that both have
/// the same version a moment before this machine does, and it asks only once.
pub(crate) async fn may_work_soon(hub: &Hub, machine: MachineId) -> bool {
    let mut changes = hub.changes.subscribe();
    let same = async { while !may_work(hub, machine) && changes.changed().await.is_ok() {} };
    let _ = tokio::time::timeout(HEARD_WITHIN, same).await;
    may_work(hub, machine)
}

/// As `may_work`, for what must not reach another version even once. What a machine
/// had before it was away does not count.
pub(crate) fn is_sure(hub: &Hub, engine: &Engine, machine: MachineId) -> bool {
    let links = lock(&hub.links);
    let said = links.get(&machine).and_then(|link| link.version.as_deref());
    said == Some(engine.own_version()) && !engine.has_other_version(machine)
}

fn name_of(engine: &Engine, machine: MachineId) -> Option<Label> {
    let mut machines = engine.machines().into_iter();
    machines.find_map(|(id, name)| (id == machine).then_some(name))
}

/// The newest version that is known in the room.
pub(crate) fn target(engine: &Engine) -> String {
    let machines = engine.machines();
    let others = machines.iter().filter_map(|(id, _)| engine.version_of(*id));
    let all = others.chain([engine.own_version()]);
    let newest = all.max_by(|one, other| compare(one, other));
    newest.unwrap_or_default().to_owned()
}

/// Machines that do not have the newest version, as far as that is known.
pub(crate) fn behind(engine: &Engine) -> Result<BTreeSet<MachineId>, DaemonError> {
    let target = target(engine);
    let machines = engine.machines().into_iter().map(|(id, _)| id);
    let is_behind = |id: &MachineId| match *id == engine.id() {
        true => engine.own_version() != target,
        false => engine
            .version_of(*id)
            .is_some_and(|version| version != target),
    };
    Ok(machines.filter(is_behind).collect())
}

/// The entry about versions, while some machine is known to have another one.
pub(crate) fn table(hub: &Hub, engine: &Engine) -> Option<Versions> {
    let own = engine.id();
    let machines = engine.machines();
    if !machines.iter().any(|(id, _)| engine.has_other_version(*id)) {
        return None;
    }
    let target = target(engine);
    let released = hub.fleet.released();
    let row = |(id, name): (MachineId, Label)| {
        let is_this = id == own;
        let online = is_this || lock(&hub.links).contains_key(&id);
        let version = match is_this {
            true => Some(engine.own_version()),
            false => Some(engine.version_of(id).unwrap_or(NOT_HEARD)),
        };
        let version = version.filter(|version| !version.is_empty());
        let facts = match is_this {
            true => Some(hub.fleet.own(engine)),
            false => hub.fleet.of(id),
        };
        let is_newest = version == Some(&*target);
        let update = facts.and_then(|facts| facts.update);
        MachineVersion {
            is_newest,
            online,
            since: if online { 0 } else { hub.fleet.left_at(id) },
            waiting: engine.waiting_for_version(id),
            human: guest(engine, id),
            update: explain(update, is_newest, released.as_deref(), &target),
            went_back: went_back(engine, id),
            version: version.map(Into::into),
            machine: name,
        }
    };
    let machines: Vec<_> = machines.into_iter().map(row).collect();
    let is_running = |machine: &MachineVersion| machine.update == Some(Update::Running);
    let answer = engine.update_answer_to(&target).map(|(answer, _)| answer);
    Some(Versions {
        running: machines.iter().any(is_running),
        later: matches!(answer, Some(UpdateAnswer::Later | UpdateAnswer::Skip)),
        machines,
        target,
    })
}

/// To whom a machine belongs, if not to this Human.
fn guest(engine: &Engine, machine: MachineId) -> Option<Label> {
    if engine.is_same_human(machine) {
        return None;
    }
    let name = engine.human_name(engine.human_of(machine));
    // Nobody is without a name for long.
    name.or_else(|| "guest".parse().ok())
}

fn went_back(engine: &Engine, machine: MachineId) -> bool {
    let (now, before) = match machine == engine.id() {
        true => (Some(engine.own_version()), engine.own_version_before()),
        false => (engine.version_of(machine), engine.version_before(machine)),
    };
    let both = now.zip(before.filter(|before| !before.is_empty()));
    both.is_some_and(|(now, before)| compare(now, before).is_lt())
}

/// A machine that has the newest release and is still behind cannot follow: the
/// version of the others was never released. It would look as if all was well.
fn explain(
    update: Option<Update>,
    is_newest: bool,
    released: Option<&str>,
    target: &str,
) -> Option<Update> {
    let is_ahead = released.is_some_and(|released| compare(released, target).is_lt());
    match update {
        Some(Update::Current) if !is_newest && is_ahead => {
            let refused = Refused::NotReleased(target.into());
            Some(Update::Failed(Failure::from(&refused)))
        }
        update => update,
    }
}

impl Fleet {
    /// The newest version that can be installed, as far as any machine knows.
    pub(crate) fn released(&self) -> Option<String> {
        let facts = lock(&self.facts);
        let told = facts.values().filter_map(|facts| facts.release.clone());
        let all = told.chain(self.news.found()).map(|release| release.version);
        all.max_by(|one, other| compare(one, other))
    }
}
