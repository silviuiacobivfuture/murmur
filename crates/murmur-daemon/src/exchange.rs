//! What two connected machines tell each other to stay in step.

use std::{
    collections::BTreeMap,
    net::SocketAddr,
    sync::{Arc, Mutex, atomic::Ordering},
    time::Instant,
};

use murmur_core::{Entry, MachineId, VersionVector};
use murmur_net::{NetError, Peer};
use murmur_pair::Verifier;
use murmur_proto::{
    Activity, AgentInfo, Direction, Event, FACTS_PROTOCOL, Facts, Moving, PeerMessage, Transfer,
    WireEntry, decode,
};
use quinn::{RecvStream, SendStream};
use tokio::{sync::Notify, time::timeout};

use crate::{
    DaemonError, dial, files,
    guard::{StoredPin, stored_pin},
    host::{hear, say},
    hub::{Hub, lock, now, trusted},
    link::GOODBYE,
    shared::{self, MAX_AHEAD, PASSWORD, PIN, Stamped, Verdict},
};

const BATCH_ENTRIES: usize = 256;
/// Leaves room within a frame for one text of the maximum length.
const BATCH_BYTES: usize = 384 * 1024;
const MAX_HINTS: usize = 256;

/// What this link knows about the other machine.
#[derive(Default)]
pub(crate) struct Known {
    versions: Mutex<VersionVector>,
    greeted: Notify,
}

/// What a machine tells others besides the log.
struct Shown {
    versions: VersionVector,
    agents: Vec<AgentInfo>,
    password: Option<Stamped<Vec<u8>>>,
    pin: StoredPin,
    facts: Facts,
}

pub(crate) async fn send_changes(
    hub: &Hub,
    peer: &Peer,
    known: &Known,
    mut send: SendStream,
    protocol: u16,
) -> Result<(), DaemonError> {
    let mut changes = hub.changes.subscribe();
    let name = hub.machine_name(hub.key.id());
    let versions = hub.with(|active| Ok::<_, DaemonError>(active.engine.versions().clone()))?;
    let hello = PeerMessage::Hello {
        name: match name {
            Some(name) => name,
            None => "new"
                .parse()
                .map_err(|_| murmur_engine::EngineError::Internal)?,
        },
        versions: versions.clone(),
        clock: now(),
    };
    say(&mut send, &hello).await?;
    known.greeted.notified().await;

    let mut told = versions;
    let mut agents = None;
    let mut facts = None;
    let mut password = None;
    let mut pin = StoredPin::default();
    let mut addresses = Vec::new();
    loop {
        changes.borrow_and_update();
        while let Some(entries) = next_batch(hub, peer.id, known)? {
            announce(hub, peer.id, &entries, Direction::Sending);
            say(&mut send, &PeerMessage::Entries(entries)).await?;
        }
        // A removed machine was told so by the last batch, and learns nothing
        // more. Above all it must not get a new password's verifier.
        let Some(now) = shown(hub, peer.id)? else {
            let _ = send.finish();
            let _ = timeout(GOODBYE, send.stopped()).await;
            return Ok(());
        };
        if now.versions != told {
            say(&mut send, &PeerMessage::Stored(now.versions.clone())).await?;
            told = now.versions;
        }
        if agents.as_ref() != Some(&now.agents) {
            say(&mut send, &PeerMessage::Agents(now.agents.clone())).await?;
            agents = Some(now.agents);
        }
        if protocol >= FACTS_PROTOCOL && facts.as_ref() != Some(&now.facts) {
            let text = serde_json::to_string(&now.facts).map_err(|_| NetError::Incompatible)?;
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
        let reachable = reachable(hub, peer.id);
        if reachable != addresses {
            say(&mut send, &PeerMessage::Addresses(reachable.clone())).await?;
            addresses = reachable;
        }
        if changes.changed().await.is_err() {
            return Ok(());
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
        Ok::<_, DaemonError>(Some(Shown {
            versions: engine.versions().clone(),
            agents: engine.agents(),
            password: shared::load(engine, PASSWORD)?,
            pin: stored_pin(engine)?,
            facts: hub.fleet.own(engine),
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

fn next_batch(
    hub: &Hub,
    peer: MachineId,
    known: &Known,
) -> Result<Option<Vec<WireEntry>>, DaemonError> {
    let mut versions = lock(&known.versions);
    let mut entries = hub.with(|active| {
        let mut entries = active.engine.missing_from(&versions, BATCH_ENTRIES)?;
        if !trusted(active, peer) {
            // It may still learn of its removal and what came before.
            let removal = entries.iter().position(|entry| removes(entry, peer));
            entries.truncate(removal.map_or(0, |last| last + 1));
        }
        Ok::<_, DaemonError>(entries)
    })?;
    let mut size = 0;
    let mut batch = Vec::new();
    for entry in entries.drain(..) {
        size += entry.body.len();
        if size > BATCH_BYTES && !batch.is_empty() {
            break;
        }
        // The other machine would not accept an entry out of order either.
        if versions.advance(entry.author, entry.sequence) {
            batch.push(WireEntry::from(entry));
        }
    }
    Ok((!batch.is_empty()).then_some(batch))
}

fn removes(entry: &Entry, peer: MachineId) -> bool {
    matches!(decode(&entry.body), Ok(Event::MachineRemoved { machine, .. }) if machine == peer)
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
    *lock(&known.versions) = versions;
    welcome(hub, peer, clock)?;
    known.greeted.notify_one();
    files::fetch_missing(hub);
    let mut early = Early::default();
    loop {
        let message = hear(&mut receive).await?;
        // Trust is checked together with each change, under one lock. What a
        // removed machine still says is ignored until its connection closes.
        match message {
            PeerMessage::Entries(entries) => take_entries(hub, peer, known, &entries)?,
            PeerMessage::Stored(versions) => lock(&known.versions).merge(&versions),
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
            PeerMessage::Addresses(addresses) => take_hints(hub, peer, addresses),
            PeerMessage::Facts(facts) => {
                hub.fleet.heard(peer.id, &facts);
                hub.changed();
            }
            PeerMessage::Hello { .. } => return Err(NetError::Incompatible.into()),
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
    {
        let mut versions = lock(&known.versions);
        for entry in entries {
            versions.advance(entry.author, entry.sequence);
        }
    }
    let received: Vec<Entry> = entries.iter().cloned().map(Entry::from).collect();
    if hub.receive(peer.id, received)? == 0 {
        return Ok(());
    }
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
    let kinds = moving.filter_map(|entry| match decode(&entry.body).ok()? {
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
        });
    }
}
