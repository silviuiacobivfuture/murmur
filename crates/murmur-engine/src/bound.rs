//! Binds an answer to the exact entry that was answered, since a machine that follows no
//! rules can sign two entries with one number. See `Settled`.
//!
//! An answer for another entry than the one here does nothing. The machine says so in
//! the log, and the Human reads it on all of their machines.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Entry, MachineId, Timestamp};
use murmur_proto::{Altered, AlteredRequest, EntryId, Event, Settled, signing_bytes};

use crate::{Engine, EngineError};

/// So that a mark can never be taken for a hash of something else.
const MARK: &str = "murmur 2026-12 the entry that an answer is for";
/// Answers of other Humans that came before what they are for.
const MAX_WAITING: usize = 10_000;
/// How long the Human reads about an answer that did nothing.
const TOLD_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;
/// A stolen machine must not fill the log with what this one has to say about it.
const MAX_TOLD: usize = 20;

/// An answer whose request is not here yet.
#[derive(Debug)]
struct Waiting {
    id: EntryId,
    at: Timestamp,
    settled: Settled,
    received: u64,
}

/// Derived from the log. `Engine::scan` begins with an empty one.
#[derive(Debug, Default)]
pub(crate) struct Bound {
    /// Of each entry that can be answered.
    marks: BTreeMap<EntryId, [u8; 32]>,
    waiting: BTreeMap<EntryId, Vec<Waiting>>,
    /// By this Human, for another entry than the one here.
    altered: BTreeSet<(EntryId, EntryId)>,
    /// By request, answer and the machine that said it, with when it did.
    told: BTreeMap<(EntryId, EntryId, MachineId), u64>,
}

impl Bound {
    /// An answer to what is gone does nothing, as after a restart.
    pub(crate) fn forget(&mut self, id: EntryId) {
        self.marks.remove(&id);
    }
}

impl Engine {
    /// How many entries can still be answered. It must follow what is kept.
    pub fn answerable(&self) -> usize {
        self.bound.marks.len()
    }

    /// Of an entry that can be answered, to compare it with what an answer saw.
    pub fn mark(&self, id: EntryId) -> Option<[u8; 32]> {
        self.bound.marks.get(&id).copied()
    }

    /// Over all that the author signed: who, which number, when, and the hash of the
    /// body.
    fn mark_of(&self, entry: &Entry) -> [u8; 32] {
        blake3::derive_key(MARK, &signing_bytes(&self.room.id, entry))
    }

    /// The form in which an answer is written. All else stays as it is.
    pub(crate) fn bind(&self, event: Event) -> Result<Event, EngineError> {
        let Some((request, verdict)) = event.verdict() else {
            return Ok(event);
        };
        let seen = self.bound.marks.get(&request);
        Ok(Event::Settled(Settled {
            request,
            seen: *seen.ok_or(EngineError::RequestEnded)?,
            verdict,
        }))
    }

    /// Notes an entry that can be answered. Answers that came before it are looked at
    /// first, as if they had only the ID.
    pub(crate) fn note_answerable(&mut self, id: EntryId, entry: &Entry) {
        let mark = self.mark_of(entry);
        self.bound.marks.insert(id, mark);
        for waiting in self.bound.waiting.remove(&id).unwrap_or_default() {
            let Waiting {
                id,
                at,
                settled,
                received,
            } = waiting;
            self.settle_bound(id, at, &settled, received);
        }
    }

    /// Applies an answer if it is for the entry that is here.
    pub(crate) fn settle_bound(
        &mut self,
        id: EntryId,
        at: Timestamp,
        settled: &Settled,
        received: u64,
    ) {
        let request = settled.request;
        match self.bound.marks.get(&request) {
            Some(mark) if *mark == settled.seen => {
                self.apply(id, at, &settled.plain(), received);
            }
            Some(_) => {
                if self.is_own_word(id.author) {
                    self.bound.altered.insert((request, id));
                }
            }
            None => self.wait_for_request(id, at, settled, received),
        }
    }

    fn wait_for_request(&mut self, id: EntryId, at: Timestamp, settled: &Settled, received: u64) {
        let request = settled.request;
        let held = self.read.as_ref().unwrap_or(&self.versions);
        // It came and is gone, or is not for this machine.
        if held.seen(request.author) >= request.sequence {
            return;
        }
        let is_full = self.bound.waiting.len() >= MAX_WAITING;
        if is_full && !self.is_same_human(id.author) {
            return;
        }
        let waiting = Waiting {
            id,
            at,
            settled: settled.clone(),
            received,
        };
        self.bound.waiting.entry(request).or_default().push(waiting);
    }

    /// Another machine of this Human did nothing with an answer.
    pub(crate) fn note_altered(&mut self, author: MachineId, at: u64, altered: &Altered) {
        if self.is_own_word(author) {
            let key = (altered.request, altered.answer, author);
            self.bound.told.insert(key, at);
        }
    }

    /// Says in the log which answers did nothing here.
    pub(crate) fn tell_altered(&mut self, now: u64) -> Result<(), EngineError> {
        let own = self.id();
        let told = &self.bound.told;
        let is_recent = |at: u64| at.saturating_add(TOLD_MILLIS) > now;
        let recent = told
            .iter()
            .filter(|((.., by), at)| *by == own && is_recent(**at));
        let left = MAX_TOLD.saturating_sub(recent.count());
        let new = self.bound.altered.iter().copied();
        let new = new.filter(|(request, answer)| !told.contains_key(&(*request, *answer, own)));
        let new: Vec<_> = new.take(left).collect();
        for (request, answer) in new {
            self.record(Event::Altered(Altered { request, answer }), now)?;
        }
        Ok(())
    }

    /// Answers of the last days that did nothing on a machine of this Human, because it
    /// has another request.
    pub fn altered_requests(&self, now: u64) -> Vec<AlteredRequest> {
        let recent = self.bound.told.iter();
        let recent = recent.filter(|(_, at)| at.saturating_add(TOLD_MILLIS) > now);
        let named = recent.filter_map(|((request, answer, on), _)| {
            let name = |machine: MachineId| {
                let is_there = self.members.contains(machine);
                is_there.then(|| self.members.name(machine)).flatten()
            };
            Some(AlteredRequest {
                asked_by: name(request.author)?,
                answered_on: name(answer.author)?,
                on: name(*on)?,
            })
        });
        named.collect::<BTreeSet<_>>().into_iter().collect()
    }
}
