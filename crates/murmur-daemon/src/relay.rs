//! Decides which machine passes an entry on. Every machine has all entries, so
//! without this each of them would send everything new to each other one.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use murmur_core::{Entry, MachineId, VersionVector};
use murmur_engine::read_event;
use murmur_net::Peer;
use murmur_proto::{Direction, Event, Moving, PeerMessage, Transfer, WireEntry, decode};
use quinn::SendStream;
use tokio::sync::Notify;

use crate::{
    DaemonError,
    host::say,
    hub::{Hub, lock, trusted},
    versions,
};

const BATCH_ENTRIES: usize = 256;
/// Leaves room within a frame for one text of the maximum length.
const BATCH_BYTES: usize = 384 * 1024;
/// How long another machine may take to pass entries on before this one does.
const PATIENCE: Duration = Duration::from_secs(3);
/// News of what is stored here waits this long, so that one message covers a
/// burst. Must be well below `PATIENCE`, which it ends.
const REPORT_AFTER: Duration = Duration::from_secs(1);

/// What this link knows about the other machine.
pub(crate) struct Known {
    state: Mutex<State>,
    /// The members it is connected to. Apart from `state`, which is held while
    /// the room is read, since whoever reads the room asks for this.
    reaches: Mutex<BTreeSet<MachineId>>,
    pub(crate) greeted: Notify,
    /// Something arrived that may change what to send.
    pub(crate) news: Notify,
}

struct State {
    /// What the other machine has, or is being sent.
    versions: VersionVector,
    /// What it knows, or is being told, to be stored here.
    told: VersionVector,
    unreported: Option<Instant>,
    since: Instant,
    waits: BTreeMap<MachineId, Wait>,
}

/// Leaves an author's entries to a machine that is in a better place.
struct Wait {
    seen: u64,
    since: Instant,
    /// Nothing came, so this machine sends them after all.
    over: bool,
}

impl Known {
    /// `told` is what the greeting said.
    pub(crate) fn new(told: VersionVector) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                versions: VersionVector::default(),
                told,
                unreported: None,
                since: Instant::now(),
                waits: BTreeMap::new(),
            }),
            reaches: Mutex::default(),
            greeted: Notify::new(),
            news: Notify::new(),
        })
    }

    pub(crate) fn greeted(&self, versions: VersionVector) {
        let mut state = lock(&self.state);
        state.versions = versions;
        state.since = Instant::now();
        self.greeted.notify_one();
    }

    /// The other machine has stored more.
    pub(crate) fn stored(&self, versions: &VersionVector) {
        lock(&self.state).versions.merge(versions);
        self.news.notify_one();
    }

    pub(crate) fn reaches(&self, machines: BTreeSet<MachineId>) {
        *lock(&self.reaches) = machines;
        self.news.notify_one();
    }

    /// Whether the other machine says that it is connected to this one.
    pub(crate) fn reaches_machine(&self, machine: MachineId) -> bool {
        lock(&self.reaches).contains(&machine)
    }

    /// The other machine sent these, so both know that both have them.
    pub(crate) fn received(&self, entries: &[WireEntry]) {
        let mut state = lock(&self.state);
        for entry in entries {
            state.versions.advance(entry.author, entry.sequence);
            state.told.advance(entry.author, entry.sequence);
        }
    }

    /// What the other machine has, or is being sent.
    pub(crate) fn versions(&self) -> VersionVector {
        lock(&self.state).versions.clone()
    }

    /// What the other machine should be told about what is stored here, if it
    /// is time for that.
    pub(crate) fn report(&self, stored: &VersionVector) -> Option<VersionVector> {
        let mut state = lock(&self.state);
        let news: VersionVector = stored
            .missing_from(&state.told)
            .map(|range| (range.author, range.last))
            .collect();
        if news == VersionVector::default() {
            state.unreported = None;
            return None;
        }
        if state.unreported.get_or_insert_with(Instant::now).elapsed() < REPORT_AFTER {
            return None;
        }
        state.unreported = None;
        state.told.merge(&news);
        Some(news)
    }

    /// When to look again although nothing has changed.
    pub(crate) fn due(&self) -> Option<Instant> {
        let state = lock(&self.state);
        let waits = state.waits.values().filter(|wait| !wait.over);
        let waits = waits.map(|wait| wait.since + PATIENCE);
        let report = state.unreported.map(|since| since + REPORT_AFTER);
        waits.chain(report).min()
    }
}

impl State {
    /// Authors whose entries another machine should send.
    fn left_to_others(
        &mut self,
        own: MachineId,
        stored: &VersionVector,
        reaches: &BTreeSet<MachineId>,
        others: &[(MachineId, VersionVector)],
        now: Instant,
    ) -> BTreeSet<MachineId> {
        // A new connection is usually one of several, but the other machine
        // has not said so yet. It cannot have any to machines it never heard of.
        let is_new = now.duration_since(self.since) < PATIENCE;
        let is_near = |id: MachineId| {
            reaches.contains(&id)
                || (is_new && self.versions.seen(id) > 0 && others.iter().any(|o| o.0 == id))
        };
        let mut left = BTreeSet::new();
        let mut waits = BTreeMap::new();
        for range in stored.missing_from(&self.versions) {
            let author = range.author;
            let seen = self.versions.seen(author);
            // Best is the author itself, then the first that has more.
            let is_first = || {
                let mut before = others.iter().filter(|(id, _)| *id < own && is_near(*id));
                !before.any(|(_, has)| has.seen(author) > seen)
            };
            if author == own || (!is_near(author) && is_first()) {
                continue;
            }
            let wait = self.waits.remove(&author);
            let mut wait = wait
                .filter(|wait| wait.over || wait.seen == seen)
                .unwrap_or(Wait {
                    seen,
                    since: now,
                    over: false,
                });
            wait.over |= now.duration_since(wait.since) >= PATIENCE;
            if !wait.over {
                left.insert(author);
            }
            waits.insert(author, wait);
        }
        self.waits = waits;
        left
    }
}

/// Sends all that a machine lacks and may know.
pub(crate) async fn send_entries(
    hub: &Hub,
    peer: &Peer,
    known: &Known,
    send: &mut SendStream,
) -> Result<(), DaemonError> {
    while let Some(entries) = next_batch(hub, peer.id, known)? {
        announce(hub, peer.id, &entries, Direction::Sending);
        say(send, &PeerMessage::Entries(entries)).await?;
    }
    Ok(())
}

/// The next entries for a machine, or `None` if it has or gets everything.
fn next_batch(
    hub: &Hub,
    peer: MachineId,
    known: &Known,
) -> Result<Option<Vec<WireEntry>>, DaemonError> {
    let others: Vec<_> = {
        let links = lock(&hub.links);
        let others = links.iter().filter(|(id, l)| l.greeted && **id != peer);
        let known = others.filter_map(|(id, link)| Some((*id, link.known.clone()?)));
        known.collect()
    };
    let others: Vec<_> = others
        .into_iter()
        .map(|(id, known)| (id, known.versions()))
        .collect();
    let reaches = lock(&known.reaches).clone();
    let mut state = lock(&known.state);
    let mut entries = hub.with(|active| {
        let engine = &active.engine;
        if trusted(active, peer) {
            let own = hub.key.id();
            let left =
                state.left_to_others(own, engine.versions(), &reaches, &others, Instant::now());
            return engine.missing_for(Some(peer), &state.versions, &left, BATCH_ENTRIES);
        }
        // It may still learn of its removal and what came before.
        let mut entries =
            engine.missing_for(Some(peer), &state.versions, &BTreeSet::new(), BATCH_ENTRIES)?;
        let removal = entries.iter().position(|entry| removes(entry, peer));
        entries.truncate(removal.map_or(0, |last| last + 1));
        Ok(entries)
    })?;
    let mut size = 0;
    let mut batch = Vec::new();
    for entry in entries.drain(..) {
        size += entry.body.len();
        if size > BATCH_BYTES && !batch.is_empty() {
            break;
        }
        // The other machine would not accept an entry out of order either.
        if state.versions.advance(entry.author, entry.sequence) {
            state.told.advance(entry.author, entry.sequence);
            batch.push(WireEntry::from(entry));
        }
    }
    Ok((!batch.is_empty()).then_some(batch))
}

/// Shows messages and clips that move between this machine and a peer. Entries
/// only relayed on behalf of others are left out.
pub(crate) fn announce(hub: &Hub, peer: MachineId, entries: &[WireEntry], direction: Direction) {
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
            set: None,
            cancelled: false,
            why: None,
        });
    }
}

fn removes(entry: &Entry, peer: MachineId) -> bool {
    matches!(decode(&entry.body), Ok(Event::MachineRemoved { machine, .. }) if machine == peer)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: MachineId = MachineId([5; 32]);
    const LOWER: MachineId = MachineId([1; 32]);
    const HIGHER: MachineId = MachineId([9; 32]);
    const AWAY: MachineId = MachineId([7; 32]);

    fn versions(seen: &[(MachineId, u64)]) -> VersionVector {
        seen.iter().copied().collect()
    }

    /// Who is left to others, a while after a connection was made to a machine
    /// that has one entry from each and reaches these.
    fn left(reaches: &[MachineId], others: &[(MachineId, VersionVector)]) -> Vec<MachineId> {
        let known = Known::new(VersionVector::default());
        known.greeted(versions(&[(OWN, 1), (LOWER, 1), (HIGHER, 1), (AWAY, 1)]));
        known.reaches(reaches.iter().copied().collect());
        let stored = versions(&[(OWN, 2), (HIGHER, 2), (AWAY, 2)]);
        let later = Instant::now() + PATIENCE;
        let left =
            lock(&known.state).left_to_others(OWN, &stored, &lock(&known.reaches), others, later);
        left.into_iter().collect()
    }

    #[test]
    fn the_author_comes_first_and_then_one_of_those_that_have_it() {
        let has = |id| (id, versions(&[(AWAY, 2)]));
        let lacks = |id| (id, versions(&[(AWAY, 1)]));
        assert_eq!(left(&[], &[has(LOWER)]), []);
        assert_eq!(left(&[HIGHER], &[has(HIGHER)]), [HIGHER]);
        assert_eq!(left(&[LOWER], &[has(LOWER)]), [AWAY]);
        assert_eq!(left(&[LOWER], &[lacks(LOWER)]), []);
        assert_eq!(left(&[AWAY], &[]), [AWAY]);
    }

    #[test]
    fn waiting_ends_unless_something_arrives() {
        let known = Known::new(VersionVector::default());
        known.reaches([AWAY].into());
        let stored = versions(&[(AWAY, 3)]);
        let start = Instant::now();
        let is_left = |after: Duration| {
            let reaches = lock(&known.reaches).clone();
            let mut state = lock(&known.state);
            let left = state.left_to_others(OWN, &stored, &reaches, &[], start + after);
            left.contains(&AWAY)
        };
        assert!(is_left(Duration::ZERO));
        assert!(is_left(PATIENCE / 2));
        known.stored(&versions(&[(AWAY, 1)]));
        assert!(is_left(PATIENCE), "it is on its way");
        assert!(!is_left(PATIENCE * 2));
        // From then on without a pause between two batches.
        known.stored(&versions(&[(AWAY, 2)]));
        assert!(!is_left(PATIENCE * 2));
        assert!(known.due().is_none());
    }

    #[test]
    fn only_news_is_reported_and_in_one_go() {
        let known = Known::new(versions(&[(OWN, 4), (AWAY, 1)]));
        let stored = versions(&[(OWN, 4), (AWAY, 2)]);
        assert_eq!(known.report(&stored), None);
        assert!(known.due().is_some());
        lock(&known.state).unreported = Instant::now().checked_sub(REPORT_AFTER);
        assert_eq!(known.report(&stored), Some(versions(&[(AWAY, 2)])));
        assert_eq!(known.report(&stored), None);
        assert!(known.due().is_none());
    }
}
