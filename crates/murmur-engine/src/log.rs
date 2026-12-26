//! Reads and writes the log.
//!
//! Every operation is one transaction: its entries, and everything this
//! machine does because of them, are stored together or not at all.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use murmur_core::{Entry, MachineId, Range, Timestamp, VersionVector};
use murmur_net::{MAX_FRAME, verify_signature};
use murmur_proto::{EntryId, Event, decode, encode, signing_bytes};
use murmur_store::Batch;

use crate::{
    Engine, EngineError,
    agents::Agents,
    engine::{AGENTS, RETENTION},
    history::MIN_SHORT_AGE,
    privacy::is_withheld,
    time::after,
};

/// Up to which entries this machine has carried out what others asked of it.
const OBEYED: &str = "obeyed";
const READ_ENTRIES: usize = 256;
/// Read at once for each author when sending, since most of a large batch would
/// be read in vain.
const SEND_CHUNK: usize = 16;
/// A batch for a peer ends once it has this many bytes.
const SEND_BYTES: usize = 512 * 1024;
/// Leaves room in a frame for the rest of an entry.
const MAX_BODY: usize = MAX_FRAME - 1024;

/// What the current operation will store.
#[derive(Debug, Default)]
pub(crate) struct Pending {
    entries: Vec<Entry>,
    pub(crate) settings: Vec<(&'static str, Vec<u8>)>,
    pub(crate) shorten: Vec<(MachineId, u64)>,
    pull_back: bool,
}

impl Pending {
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
            && self.settings.is_empty()
            && self.shorten.is_empty()
            && !self.pull_back
    }
}

impl Engine {
    /// Runs an operation and stores its changes. If either fails, everything is
    /// as it was before.
    pub(crate) fn transact<T>(
        &mut self,
        now: u64,
        action: impl FnOnce(&mut Self) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        if self.writing {
            return action(self);
        }
        if self.broken {
            self.reload()?;
        }
        if self.unrecovered {
            self.unrecovered = false;
            self.unrecovered = self.recover().is_err();
        }
        let agents = self.agents.clone();
        let versions = self.versions.clone();
        self.writing = true;
        self.pending.pull_back = self.time.check(now);
        let result = action(self).and_then(|value| {
            if self.outdated {
                self.route_arrivals(now)?;
            }
            self.flush(now)?;
            Ok(value)
        });
        self.writing = false;
        if result.is_err() {
            self.agents = agents;
            if !self.pending.is_empty() || self.versions != versions || self.outdated {
                self.pending = Pending::default();
                // Peers must not hear of entries that were not stored.
                self.versions = versions;
                self.broken = true;
                // If this fails too, the next operation tries again.
                let _ = self.reload();
            }
        }
        result
    }

    /// Reads everything again. A transaction whose failure was reported may
    /// turn out to be stored after all, so nothing in memory can be trusted.
    fn reload(&mut self) -> Result<(), EngineError> {
        self.versions = self.store.versions()?;
        let mut agents: Agents = self.load(AGENTS)?;
        agents.resume(&self.agents);
        self.agents = agents;
        self.retention = self.load(RETENTION)?;
        self.rebuild()?;
        self.broken = false;
        Ok(())
    }

    pub(crate) fn flush(&mut self, now: u64) -> Result<(), EngineError> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let present = self.time.present(now);
        let added = self.store.commit(&Batch {
            entries: &self.pending.entries,
            settings: &self.pending.settings,
            shorten: &self.pending.shorten,
            received: present,
            present: Some(present),
            pull_back: self.pending.pull_back,
        })?;
        if added != self.pending.entries.len() {
            return Err(EngineError::Internal);
        }
        self.pending = Pending::default();
        Ok(())
    }

    pub(crate) fn record(&mut self, event: Event, now: u64) -> Result<EntryId, EngineError> {
        self.record_over(None, event, now)
    }

    /// Records a change that must count as later than the one it replaces.
    pub(crate) fn record_over(
        &mut self,
        replaced: Option<Timestamp>,
        event: Event,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        self.transact(now, |engine| {
            let body = encode(&event).map_err(|_| EngineError::Internal)?;
            // An entry that cannot be sent would hold up all later ones.
            if body.len() > MAX_BODY {
                return Err(EngineError::EventTooLarge(body.len()));
            }
            let mut timestamp = engine.time.stamp(now);
            if let Some(replaced) = replaced.filter(|replaced| *replaced >= timestamp) {
                timestamp = after(replaced).ok_or(EngineError::Overruled)?;
            }
            let author = engine.id();
            let sequence = engine.versions.seen(author) + 1;
            let mut entry = Entry {
                author,
                sequence,
                timestamp,
                lasting: is_lasting(&event),
                hash: *blake3::hash(&body).as_bytes(),
                signature: [0; 64],
                body,
            };
            let signed = signing_bytes(&engine.session.id, &entry);
            entry.signature = engine.key.sign(&signed)?;
            engine.versions.advance(author, sequence);
            engine.take(&entry, Some(&event), engine.time.present(now));
            engine.pending.entries.push(entry);
            Ok(EntryId { author, sequence })
        })
    }

    /// Takes entries from a peer. Skips any that are forged, repeated, out of
    /// order or by a stranger, and returns how many were new. An entry without
    /// a body is skipped if it should still have one. A peer that has the body
    /// can deliver it later.
    pub fn receive(&mut self, entries: Vec<Entry>, now: u64) -> Result<usize, EngineError> {
        self.receive_from(None, entries, now)
    }

    /// As `receive`. Only the machine they come from can say that it withheld
    /// some of them.
    pub fn receive_from(
        &mut self,
        sender: Option<MachineId>,
        entries: Vec<Entry>,
        now: u64,
    ) -> Result<usize, EngineError> {
        self.transact(now, |engine| {
            let mut requests = Vec::new();
            let mut added = 0;
            for entry in entries {
                let is_next = engine.versions.seen(entry.author) + 1 == entry.sequence;
                if !is_next || !engine.members.is_vouched(entry.author) {
                    continue;
                }
                let event = decode(&entry.body).ok();
                let own = engine.id();
                let is_withheld = is_withheld(&entry)
                    && sender.is_some_and(|sender| {
                        engine.members.may_withhold(sender, entry.author, own)
                    });
                if !is_withheld && !engine.is_acceptable(&entry, event.as_ref(), now) {
                    continue;
                }
                engine.versions.advance(entry.author, entry.sequence);
                engine.time.observe(entry.timestamp, now);
                engine.take(&entry, event.as_ref(), engine.time.present(now));
                requests.extend(event.filter(is_request).map(|event| (id_of(&entry), event)));
                engine.pending.entries.push(entry);
                added += 1;
            }
            if added > 0 {
                engine.carry_out(requests, now)?;
            }
            engine.route_arrivals(now)?;
            Ok(added)
        })
    }

    fn is_acceptable(&self, entry: &Entry, event: Option<&Event>, now: u64) -> bool {
        let is_complete = if entry.is_short() {
            let present = self.time.present(now);
            !entry.lasting && entry.timestamp.millis.saturating_add(MIN_SHORT_AGE) <= present
        } else {
            *blake3::hash(&entry.body).as_bytes() == entry.hash
                && event.is_none_or(|event| is_lasting(event) == entry.lasting)
        };
        is_complete
            && verify_signature(
                entry.author,
                &signing_bytes(&self.session.id, entry),
                &entry.signature,
            )
    }

    /// Does what other machines asked of this one, and remembers that it did.
    fn carry_out(&mut self, requests: Vec<(EntryId, Event)>, now: u64) -> Result<(), EngineError> {
        self.refresh(now)?;
        for (id, event) in requests {
            let is_own = self.is_same_human(id.author);
            if id.author != self.id() && is_own && self.members.counts(id) {
                self.obey(id, &event, now)?;
            }
        }
        let obeyed = encode(&self.versions).map_err(|_| EngineError::Internal)?;
        self.pending.settings.push((OBEYED, obeyed));
        Ok(())
    }

    /// Finishes what a crash may have left undone. It only follows from what is
    /// stored, so it counts as done at the time of the last entry.
    pub(crate) fn recover(&mut self) -> Result<(), EngineError> {
        let now = self.time.present(0);
        let obeyed: VersionVector = match self.store.setting(OBEYED)? {
            Some(bytes) => decode(&bytes).map_err(|_| EngineError::Internal)?,
            None => VersionVector::default(),
        };
        let own = self.id();
        let mut requests = Vec::new();
        for mut range in self.versions.missing_from(&obeyed) {
            while range.author != own && range.first <= range.last {
                let entries = self.store.entries(range, READ_ENTRIES)?;
                if entries.is_empty() {
                    break;
                }
                range.first += entries.len() as u64;
                for entry in &entries {
                    let event = decode(&entry.body).ok().filter(is_request);
                    requests.extend(event.map(|event| (id_of(entry), event)));
                }
            }
        }
        self.transact(now, |engine| {
            if !requests.is_empty() {
                engine.carry_out(requests, now)?;
            }
            engine.route_arrivals(now)
        })
    }

    /// Entries a peer lacks. Each author's are in sequence, and whoever vouches
    /// for an author precedes it, whatever their times claim. Apart from that
    /// the oldest come first.
    pub fn missing_from(
        &self,
        peer: &VersionVector,
        limit: usize,
    ) -> Result<Vec<Entry>, EngineError> {
        self.missing_for(None, peer, &BTreeSet::new(), limit)
    }

    /// As `missing_from`, without entries by the authors in `except`. An author
    /// for whom one of these vouches has to wait as well. `reader` gets only what
    /// its Human may see.
    pub fn missing_for(
        &self,
        reader: Option<MachineId>,
        peer: &VersionVector,
        except: &BTreeSet<MachineId>,
        limit: usize,
    ) -> Result<Vec<Entry>, EngineError> {
        let mut queues: BTreeMap<MachineId, Queue> = BTreeMap::new();
        let missing = self.versions.missing_from(peer);
        for left in missing.filter(|left| !except.contains(&left.author)) {
            let queue = Queue {
                left,
                next: VecDeque::new(),
                allowed: self.members.known_after(left.author, |id| peer.seen(id)),
            };
            queues.insert(left.author, queue);
        }
        let (mut entries, mut bytes) = (Vec::new(), 0);
        while entries.len() < limit && bytes < SEND_BYTES {
            for queue in queues.values_mut().filter(|queue| queue.allowed) {
                if queue.next.is_empty() && queue.left.first <= queue.left.last {
                    queue.next = self.store.entries(queue.left, SEND_CHUNK)?.into();
                    queue.left.first += queue.next.len() as u64;
                }
            }
            let oldest = queues
                .values_mut()
                .filter(|queue| !queue.next.is_empty())
                .min_by_key(|queue| queue.next.front().map(|e| (e.timestamp, e.author)));
            let Some(entry) = oldest.and_then(|queue| queue.next.pop_front()) else {
                break;
            };
            let author = entry.author;
            let entry = match reader {
                Some(reader) => self.for_reader(entry, reader),
                None => Some(entry),
            };
            let Some(entry) = entry else {
                // Nothing that follows may arrive before it.
                queues.remove(&author);
                continue;
            };
            let vouched = self.members.vouches_for(id_of(&entry));
            if let Some(queue) = vouched.and_then(|machine| queues.get_mut(&machine)) {
                queue.allowed = true;
            }
            bytes += entry.body.len();
            entries.push(entry);
        }
        Ok(entries)
    }
}

/// One author's entries on their way to a peer.
struct Queue {
    left: Range,
    next: VecDeque<Entry>,
    /// Whether the peer already knows who vouched for the author.
    allowed: bool,
}

pub(crate) fn id_of(entry: &Entry) -> EntryId {
    EntryId {
        author: entry.author,
        sequence: entry.sequence,
    }
}

/// Whether an event shapes the session for good. The body of any other is
/// deleted when it is old.
fn is_lasting(event: &Event) -> bool {
    match event {
        Event::MachineJoined { .. }
        | Event::MachineRemoved { .. }
        | Event::MachineRenamed { .. }
        | Event::TeamChanged { .. }
        | Event::PolicySet { .. }
        | Event::AgentDismissed { .. }
        | Event::NetNamed { .. }
        | Event::NetAllowed { .. }
        | Event::SessionMoved { .. }
        | Event::MachineOf { .. }
        | Event::HumanNamed { .. }
        | Event::Orchestrator { .. } => true,
        Event::Message(_)
        | Event::Progress { .. }
        | Event::Decision { .. }
        | Event::ClipText(_)
        | Event::ClipFiles(_)
        | Event::Answer(_)
        | Event::Reason { .. }
        | Event::Question(_)
        | Event::Order { .. } => false,
    }
}

/// Whether an event asks one machine to do something.
fn is_request(event: &Event) -> bool {
    matches!(
        event,
        Event::PolicySet { .. } | Event::AgentDismissed { .. } | Event::Order { .. }
    )
}
