//! What two connected machines tell each other to stay in step.

use std::{
    collections::BTreeMap,
    net::SocketAddr,
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

use murmur_core::{Entry, MachineId, VersionVector};
use murmur_engine::read_event;
use murmur_net::{NetError, Peer};
use murmur_pair::Verifier;
use murmur_proto::{
    Activity, AgentInfo, Codes, Direction, Event, FACTS_PROTOCOL, Facts, Moving, PeerMessage,
    TASKS_PROTOCOL, Transfer, WireEntry, decode,
};
use quinn::{RecvStream, SendStream};
use tokio::time::{sleep_until, timeout};

use crate::{
    DaemonError, changes, dial, files,
    guard::{StoredPin, stored_pin},
    host::{hear, say},
    hub::{Hub, lock, now, trusted},
    inbox,
    link::GOODBYE,
    machine, plane,
    relay::{Known, next_batch},
    shared::{self, MAX_AHEAD, PASSWORD, PIN, Stamped, Verdict},
    sounds, tasks, versions,
};

const MAX_HINTS: usize = 256;

/// What a machine tells others besides the log.
struct Shown {
    versions: VersionVector,
    agents: Vec<AgentInfo>,
    password: Option<Stamped<Vec<u8>>>,
    pin: StoredPin,
    facts: Facts,
    plane: plane::ForPeer,
}

/// Follows the greeting at once, which saves a round trip. Protocols that
/// change it need a higher `OLDEST_PROTOCOL`.
pub(crate) fn hello(hub: &Hub) -> Result<(PeerMessage, VersionVector), DaemonError> {
    let versions = hub.with(|active| Ok::<_, DaemonError>(active.engine.versions().clone()))?;
    let name = match hub.machine_name(hub.key.id()) {
        Some(name) => name,
        None => "new"
            .parse()
            .map_err(|_| murmur_engine::EngineError::Internal)?,
    };
    let hello = PeerMessage::Hello {
        name,
        versions: versions.clone(),
        clock: now(),
    };
    Ok((hello, versions))
}

pub(crate) async fn send_changes(
    hub: &Hub,
    peer: &Peer,
    known: &Known,
    mut send: SendStream,
    protocol: u16,
) -> Result<(), DaemonError> {
    let mut changes = hub.changes.subscribe();
    known.greeted.notified().await;

    let mut agents = None;
    let mut facts = None;
    let mut password = None;
    let mut pin = StoredPin::default();
    let mut addresses = Vec::new();
    let mut told = plane::Told::default();
    loop {
        changes.borrow_and_update();
        // First, because it tells the other machine what it need not send.
        let reachable = reachable(hub, peer.id);
        if reachable != addresses && hub.trusts(peer.id) {
            say(&mut send, &PeerMessage::Addresses(reachable.clone())).await?;
            addresses = reachable;
        }
        while let Some(entries) = next_batch(hub, peer.id, known)? {
            announce(hub, peer.id, &entries, Direction::Sending);
            say(&mut send, &PeerMessage::Entries(entries)).await?;
        }
        // A removed machine was told so by the last batch, and learns nothing
        // more. Above all it must not get a new password's verifier.
        let Some(now) = shown(hub, peer.id)? else {
            let _ = send.finish();
            // It ends the connection once it has read that. If this machine did,
            // 0.3.1 and older could miss it.
            let _ = timeout(GOODBYE, peer.connection.closed()).await;
            return Ok(());
        };
        if let Some(versions) = known.report(&now.versions) {
            say(&mut send, &PeerMessage::Stored(versions)).await?;
        }
        if agents.as_ref() != Some(&now.agents) {
            say(&mut send, &PeerMessage::Agents(now.agents.clone())).await?;
            agents = Some(now.agents);
        }
        if protocol >= FACTS_PROTOCOL && facts.as_ref() != Some(&now.facts) {
            // Machines of any version read these.
            let mut told = now.facts.clone();
            told.use_codes(Codes::Old);
            let text = serde_json::to_string(&told).map_err(|_| NetError::Incompatible)?;
            say(&mut send, &PeerMessage::Facts(text)).await?;
            facts = Some(now.facts);
        }
        if now.password != password {
            if let Some((changed, bytes)) = now.password.clone() {
                say(&mut send, &PeerMessage::Verifier { changed, bytes }).await?;
            }
            password = now.password;
        }
        if now.pin != pin {
            let (changed, hash) = now.pin.clone();
            say(&mut send, &PeerMessage::Pin { changed, hash }).await?;
            pin = now.pin;
        }
        if protocol >= TASKS_PROTOCOL {
            plane::tell(hub, peer.id, &mut send, now.plane, &mut told).await?;
        }
        let due = async {
            match known.due() {
                Some(due) => sleep_until(due.into()).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            changed = changes.changed() => if changed.is_err() {
                return Ok(());
            },
            () = known.news.notified() => {}
            () = due => {}
        }
    }
}

/// `None` if the machine may not know, because it is not trusted any more.
fn shown(hub: &Hub, peer: MachineId) -> Result<Option<Shown>, DaemonError> {
    hub.with(|active| {
        if !trusted(active, peer) {
            return Ok(None);
        }
        let engine = &active.engine;
        // Another Human has their own PIN, and must not be able to try passwords.
        let is_own = engine.is_same_human(peer);
        let secrets = match is_own {
            true => (shared::load(engine, PASSWORD)?, stored_pin(engine)?),
            false => (None, StoredPin::default()),
        };
        Ok::<_, DaemonError>(Some(Shown {
            versions: engine.versions().clone(),
            agents: engine.agents_for(peer),
            password: secrets.0,
            pin: secrets.1,
            plane: plane::for_peer(hub, engine, peer)?,
            facts: match (is_own, hub.fleet.own(engine)) {
                (true, facts) if plane::may_share(hub, engine, peer) => facts,
                (true, facts) => tasks::left_out(facts),
                // What runs here in detail is this Human's business. The other one only
                // learns what became of what they asked for.
                (false, facts) => Facts {
                    version: facts.version,
                    starts: hub.fleet.starts.asked_by(engine, peer),
                    ..Facts::default()
                },
            },
        }))
    })
}

/// Other members this machine is connected to, and where.
fn reachable(hub: &Hub, except: MachineId) -> Vec<(MachineId, SocketAddr)> {
    let links = lock(&hub.links);
    let others = links
        .iter()
        .filter(|(id, link)| link.greeted && **id != except);
    others
        .map(|(id, link)| (*id, link.peer.connection.remote_address()))
        .take(MAX_HINTS)
        .collect()
}

/// Values stamped too far in the future. Tried again later, because it may be
/// this machine's clock that is wrong and about to be set.
#[derive(Default)]
struct Early {
    password: Option<Stamped<Vec<u8>>>,
    pin: Option<StoredPin>,
}

pub(crate) async fn receive_changes(
    hub: &Arc<Hub>,
    peer: &Peer,
    known: &Known,
    mut receive: RecvStream,
) -> Result<(), DaemonError> {
    let PeerMessage::Hello {
        versions, clock, ..
    } = hear(&mut receive).await?
    else {
        return Err(NetError::Incompatible.into());
    };
    welcome(hub, peer, clock)?;
    versions::greeted(hub, peer)?;
    known.greeted(versions);
    files::fetch_missing(hub);
    let mut early = Early::default();
    loop {
        let message = hear(&mut receive).await?;
        // Trust is checked together with each change, under one lock. What a
        // removed machine still says is ignored until its connection closes.
        match message {
            PeerMessage::Entries(entries) => take_entries(hub, peer, known, &entries)?,
            PeerMessage::Stored(versions) => known.stored(&versions),
            PeerMessage::Agents(agents) => {
                hub.update_from(peer.id, |engine| {
                    engine.set_remote_agents(peer.id, agents);
                    Ok::<_, DaemonError>(())
                })?;
            }
            PeerMessage::Verifier { changed, bytes } => {
                // One that cannot be used would keep every machine from joining.
                if Verifier::from_bytes(&bytes).is_ok() {
                    early.password = Some((changed, bytes));
                }
            }
            PeerMessage::Pin { changed, hash } => early.pin = Some((changed, hash)),
            PeerMessage::Addresses(addresses) => {
                known.reaches(addresses.iter().take(MAX_HINTS).map(|a| a.0).collect());
                take_hints(hub, peer, addresses);
            }
            PeerMessage::Facts(facts) => {
                let since = lock(&hub.links).get(&peer.id).map(|link| link.since);
                let since = since.unwrap_or_else(Instant::now);
                hub.fleet.heard(peer.id, &facts, since);
                versions::heard(hub, peer, &facts)?;
                inbox::heard(hub, peer.id);
                changes::heard(hub, peer.id);
                machine::heard(hub, peer.id);
                sounds::heard(hub, peer.id)?;
                hub.changed();
            }
            PeerMessage::Secret(secret) => plane::take_secret(hub, peer.id, &secret)?,
            PeerMessage::Tasks(tasks) => plane::take_list(hub, peer.id, &tasks)?,
            PeerMessage::Hello { .. } => return Err(NetError::Incompatible.into()),
        }
        if hub.with(|active| Ok::<_, DaemonError>(active.engine.is_foreign(peer.id)))? {
            early = Early::default();
        }
        settle(hub, peer, PASSWORD, &mut early.password)?;
        settle(hub, peer, PIN, &mut early.pin)?;
    }
}

/// Notes that the other machine accepts this one.
fn welcome(hub: &Hub, peer: &Peer, clock: u64) -> Result<(), DaemonError> {
    if let Some(link) = lock(&hub.links).get_mut(&peer.id) {
        link.greeted = true;
        link.clock = Some((Instant::now(), clock));
    }
    if let Some(hold) = lock(&hub.holds).get_mut(&peer.id) {
        hold.accepted();
    }
    hub.remember_addresses()?;
    hub.changed();
    if clock.abs_diff(now()) > MAX_AHEAD {
        hub.problem(&DaemonError::Clock(hub.machine_name(peer.id)));
    }
    Ok(())
}

/// Adopts a value from another machine, and forgets it unless it is early.
fn settle<T>(
    hub: &Hub,
    peer: &Peer,
    name: &str,
    value: &mut Option<Stamped<T>>,
) -> Result<(), DaemonError>
where
    T: serde::Serialize + serde::de::DeserializeOwned + Ord,
{
    let Some(new) = &*value else { return Ok(()) };
    // Asked first, because `update_from` wakes every task.
    let is_early = new.0 > now().saturating_add(MAX_AHEAD);
    if !is_early {
        let adopt = |engine: &mut _| shared::adopt(engine, name, new, now());
        if hub.update_from(peer.id, adopt)? != Some(Verdict::Ahead) {
            *value = None;
        }
    }
    Ok(())
}

fn take_entries(
    hub: &Arc<Hub>,
    peer: &Peer,
    known: &Known,
    entries: &[WireEntry],
) -> Result<(), DaemonError> {
    known.received(entries);
    let received: Vec<Entry> = entries.iter().cloned().map(Entry::from).collect();
    if hub.receive(peer.id, received)? == 0 {
        return Ok(());
    }
    versions::confirm(hub, peer)?;
    announce(hub, peer.id, entries, Direction::Receiving);
    hub.tell(Activity::HistoryChanged);
    files::fetch_new(hub, entries);
    let changes_members = |entry: &WireEntry| {
        matches!(
            decode(&entry.body),
            Ok(Event::MachineJoined { .. } | Event::MachineRemoved { .. })
        )
    };
    if entries.iter().any(changes_members) {
        if hub.is_removed() {
            return Err(DaemonError::Removed);
        }
        hub.told_removed.store(false, Ordering::Relaxed);
        // As early as possible, so that nobody else can claim this machine.
        hub.update(|engine| engine.declare_human(now()))?;
        // The greeting came before this machine knew who is a member.
        hub.remember_addresses()?;
        // There may be a new machine to connect to.
        hub.look.notify_one();
    }
    Ok(())
}

fn take_hints(hub: &Hub, peer: &Peer, addresses: Vec<(MachineId, SocketAddr)>) {
    if !hub.trusts(peer.id) {
        return;
    }
    let absent = dial::absent(hub);
    let hints: BTreeMap<_, _> = addresses
        .into_iter()
        .take(MAX_HINTS)
        .filter(|(id, _)| absent.contains(id))
        .collect();
    if !hints.is_empty() {
        lock(&hub.hints).extend(hints);
        hub.look.notify_one();
    }
}

/// Shows messages and clips that move between this machine and a peer. Entries
/// only relayed on behalf of others are left out.
fn announce(hub: &Hub, peer: MachineId, entries: &[WireEntry], direction: Direction) {
    let own = hub.key.id();
    let author = match direction {
        Direction::Sending => own,
        Direction::Receiving => peer,
    };
    let Some(name) = hub.machine_name(peer) else {
        return;
    };
    let receiver = match direction {
        Direction::Sending => peer,
        Direction::Receiving => own,
    };
    let limit = 8; // A long catch-up should not flood the screen.
    let moving = entries.iter().rev().filter(|entry| entry.author == author);
    // What waits for a version is not there yet for anybody.
    if !versions::may_work(hub, peer) {
        return;
    }
    let kinds = moving.filter_map(|entry| match read_event(&entry.body)? {
        Event::Message(message) if message.machine == receiver => Some(Moving::Message),
        Event::ClipText(_) | Event::ClipFiles(_) => Some(Moving::Clip),
        _ => None,
    });
    for what in kinds.take(limit) {
        hub.moved(Transfer {
            id: hub.next_id(),
            direction,
            what,
            machine: name.clone(),
            name: String::new(),
            done: 1,
            total: 1,
            failed: false,
            picture: None,
            cancelled: false,
        });
    }
}
