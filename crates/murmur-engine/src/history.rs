//! Which entries still have a body, and which of them may lose it.
//!
//! Every recipient keeps its newest messages, so a busy agent cannot push out
//! the history of a quiet one, and clips have a limit of their own. Everything
//! is kept in order here, so the oldest are found without reading the log.
//!
//! The answers and reports about a message go when it goes. A body stays, even
//! beyond the limits, while its message is open, for a week and a day after it
//! was written and received, and while a message within the limits replies to it.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId};
use murmur_proto::{Attachment, EntryId, HumanId};
use murmur_store::Hash;
use serde::{Deserialize, Serialize};

const DAY: u64 = 24 * 60 * 60 * 1000;
/// No younger entry is accepted from a peer without its body.
pub(crate) const MIN_SHORT_AGE: u64 = 7 * DAY;
/// No younger body is deleted. The extra day allows for clocks that differ.
const MIN_AGE: u64 = 8 * DAY;
/// Recipients without a message for this long share one limit, or agents that
/// are gone would keep their history for ever.
const IDLE: u64 = 30 * DAY;
/// Counted for each entry in addition to its body.
const OVERHEAD: u64 = 512;
/// At most this much is deleted in one transaction, so none takes long.
const STEP_ENTRIES: usize = 200;
const STEP_BYTES: u64 = 4 * 1024 * 1024;

/// How much history to keep. `None` means no limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retention {
    /// Newest messages to keep for each recipient.
    pub messages: Option<u32>,
    pub clips: Option<u32>,
    /// Bytes for all of them together.
    pub bytes: Option<u64>,
}

impl Default for Retention {
    fn default() -> Self {
        Self {
            messages: Some(1000),
            clips: Some(1000),
            bytes: Some(1024 * 1024 * 1024),
        }
    }
}

/// Entries that share a limit.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Bucket {
    /// An agent on this machine, by its Claude session, whatever its name.
    Session(String),
    Agent(MachineId, Label),
    Clips,
    /// What one machine wrote to one person, and not to an agent. So nobody can push out
    /// what others wrote.
    Person(MachineId, Option<HumanId>),
    /// Written by a newer version of murmur.
    Unknown,
}

/// The time an entry is sorted by, and which entry it is.
type Place = (u64, EntryId);

/// What an entry's age and size are.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Weight {
    pub(crate) signed: u64,
    pub(crate) received: u64,
    pub(crate) size: usize,
}

impl Weight {
    fn bytes(self) -> u64 {
        self.size as u64 + OVERHEAD
    }

    fn is_old(self, now: u64) -> bool {
        let latest = self.signed.max(self.received);
        latest.saturating_add(MIN_AGE) <= now
    }
}

#[derive(Debug)]
struct Kept {
    weight: Weight,
    bucket: Bucket,
    reply_to: Option<EntryId>,
    files: Vec<Hash>,
}

impl Kept {
    /// An entry cannot have been written after it arrived.
    fn time(&self) -> u64 {
        self.weight.signed.min(self.weight.received)
    }
}

#[derive(Debug, Default)]
pub(crate) struct History {
    entries: BTreeMap<EntryId, Kept>,
    buckets: BTreeMap<Bucket, BTreeSet<Place>>,
    order: BTreeSet<Place>,
    /// Messages by what they reply to.
    replies: BTreeMap<EntryId, BTreeSet<EntryId>>,
    /// Entries that go together with the message they are about.
    about: BTreeMap<EntryId, Vec<(EntryId, Weight)>>,
    /// Keys of `about` without such a message.
    loose: BTreeSet<EntryId>,
    /// With the entries that have each.
    files: BTreeMap<Hash, (Attachment, BTreeSet<EntryId>)>,
    bytes: u64,
}

impl History {
    pub(crate) fn add(
        &mut self,
        id: EntryId,
        weight: Weight,
        bucket: Bucket,
        reply_to: Option<EntryId>,
        files: &[Attachment],
    ) {
        for file in files {
            // The first to announce a file describes it.
            let held = self.files.entry(file.hash);
            let held = held.or_insert_with(|| (file.clone(), BTreeSet::new()));
            held.1.insert(id);
        }
        if let Some(target) = reply_to {
            self.replies.entry(target).or_default().insert(id);
        }
        let kept = Kept {
            weight,
            bucket: bucket.clone(),
            reply_to,
            files: files.iter().map(|file| file.hash).collect(),
        };
        let place = (kept.time(), id);
        self.buckets.entry(bucket).or_default().insert(place);
        self.order.insert(place);
        self.loose.remove(&id);
        self.bytes += weight.bytes();
        self.entries.insert(id, kept);
    }

    /// Adds an entry that is only of use together with `message`.
    pub(crate) fn add_about(&mut self, message: EntryId, id: EntryId, weight: Weight) {
        self.about.entry(message).or_default().push((id, weight));
        self.bytes += weight.bytes();
        if !self.entries.contains_key(&message) {
            self.loose.insert(message);
        }
    }

    /// Adds an entry that is of no use, such as one by a removed machine.
    pub(crate) fn add_useless(&mut self, id: EntryId, weight: Weight) {
        self.add_about(id, id, weight);
    }

    /// Forgets an entry and those about it, and returns them all.
    pub(crate) fn forget(&mut self, id: EntryId) -> Vec<EntryId> {
        let mut gone = Vec::new();
        if let Some(kept) = self.entries.remove(&id) {
            gone.push(id);
            self.bytes = self.bytes.saturating_sub(kept.weight.bytes());
            let place = (kept.time(), id);
            self.order.remove(&place);
            if let Some(bucket) = self.buckets.get_mut(&kept.bucket) {
                bucket.remove(&place);
                if bucket.is_empty() {
                    self.buckets.remove(&kept.bucket);
                }
            }
            if let Some(target) = kept.reply_to
                && let Some(replies) = self.replies.get_mut(&target)
            {
                replies.remove(&id);
                if replies.is_empty() {
                    self.replies.remove(&target);
                }
            }
            for hash in kept.files {
                if let Some((_, by)) = self.files.get_mut(&hash) {
                    by.remove(&id);
                    if by.is_empty() {
                        self.files.remove(&hash);
                    }
                }
            }
        }
        self.loose.remove(&id);
        for (about, weight) in self.about.remove(&id).unwrap_or_default() {
            self.bytes = self.bytes.saturating_sub(weight.bytes());
            gone.push(about);
        }
        gone
    }

    /// The next entries to delete, which is all there are if they are few.
    /// `short_of` is how many bytes the disk needs.
    pub(crate) fn excess(
        &self,
        limits: Retention,
        short_of: u64,
        now: u64,
        is_open: impl Fn(EntryId) -> bool,
    ) -> Vec<EntryId> {
        let mut step = Step::default();
        for id in &self.loose {
            if step.is_full() {
                return step.ids;
            }
            if self.is_removable(*id, now, &is_open) {
                step.take(*id, self.cost(*id));
            }
        }
        let cuts = self.cuts(limits, now);
        let within_limit = |id: EntryId| {
            self.entries.get(&id).is_some_and(|kept| {
                let cut = cuts.get(&kept.bucket);
                cut.is_none_or(|cut| (kept.time(), id) >= *cut)
            })
        };
        for (bucket, cut) in &cuts {
            let places = self.buckets.get(*bucket).into_iter().flatten();
            for (time, id) in places.take_while(|place| *place < cut) {
                if step.is_full() {
                    return step.ids;
                }
                // The rest of them are younger still.
                if time.saturating_add(MIN_AGE) > now {
                    break;
                }
                let is_needed =
                    self.is_replied_by(*id, |reply| within_limit(reply) || is_open(reply));
                if !is_needed && self.is_removable(*id, now, &is_open) {
                    step.take(*id, self.cost(*id));
                }
            }
        }
        let over = limits
            .bytes
            .map_or(0, |limit| self.bytes.saturating_sub(limit));
        self.oldest(over.max(short_of), now, &is_open, &mut step);
        step.ids
    }

    /// Adds the oldest entries of any kind until enough are to be deleted. Here
    /// only open messages protect what they reply to. In a long conversation
    /// every message is replied to, and nothing could ever be deleted.
    fn oldest(&self, excess: u64, now: u64, is_open: &impl Fn(EntryId) -> bool, step: &mut Step) {
        for (time, id) in &self.order {
            if step.bytes >= excess || step.is_full() || time.saturating_add(MIN_AGE) > now {
                return;
            }
            if !step.seen.contains(id)
                && !self.is_replied_by(*id, is_open)
                && self.is_removable(*id, now, is_open)
            {
                step.take(*id, self.cost(*id));
            }
        }
    }

    /// The oldest place within the limit, for each bucket that exceeds it.
    fn cuts(&self, limits: Retention, now: u64) -> BTreeMap<&Bucket, Place> {
        let mut cuts = BTreeMap::new();
        let mut idle: Vec<(&Bucket, &BTreeSet<Place>)> = Vec::new();
        for (bucket, places) in &self.buckets {
            let is_recipient = matches!(
                bucket,
                Bucket::Session(_) | Bucket::Agent(..) | Bucket::Person(..)
            );
            let limit = if is_recipient {
                limits.messages
            } else {
                limits.clips
            };
            let Some(limit) = limit.map(|limit| limit as usize) else {
                continue;
            };
            let newest = places.last().map_or(0, |(time, _)| *time);
            if is_recipient && newest.saturating_add(IDLE) <= now {
                idle.push((bucket, places));
            } else if places.len() > limit {
                let cut = limit
                    .checked_sub(1)
                    .and_then(|last| places.iter().nth_back(last));
                cuts.insert(bucket, cut.copied().unwrap_or(END));
            }
        }
        let limit = limits.messages.map_or(usize::MAX, |limit| limit as usize);
        let total: usize = idle.iter().map(|(_, places)| places.len()).sum();
        if total > limit {
            let mut all: Vec<_> = idle.iter().flat_map(|(_, places)| *places).collect();
            all.sort_unstable();
            let cut = all.get(total - limit).map_or(END, |place| **place);
            cuts.extend(idle.into_iter().map(|(bucket, _)| (bucket, cut)));
        }
        cuts
    }

    pub(crate) fn is_replied_by(&self, id: EntryId, accept: impl Fn(EntryId) -> bool) -> bool {
        let replies = self.replies.get(&id).into_iter().flatten();
        replies.copied().any(accept)
    }

    fn is_removable(&self, id: EntryId, now: u64, is_open: &impl Fn(EntryId) -> bool) -> bool {
        let about = self.about.get(&id).into_iter().flatten();
        !is_open(id)
            && self
                .entries
                .get(&id)
                .is_none_or(|kept| kept.weight.is_old(now))
            && about.into_iter().all(|(_, weight)| weight.is_old(now))
    }

    /// What an entry replies to.
    pub(crate) fn replied_to(&self, id: EntryId) -> Option<EntryId> {
        self.entries.get(&id)?.reply_to
    }

    pub(crate) fn replies(&self, to: EntryId) -> impl Iterator<Item = EntryId> + '_ {
        self.replies.get(&to).into_iter().flatten().copied()
    }

    /// Whether an entry that was added as useless may go by its age.
    pub(crate) fn is_old(&self, id: EntryId, now: u64) -> bool {
        let own = self.about.get(&id).into_iter().flatten();
        own.clone().count() > 0 && own.into_iter().all(|(_, weight)| weight.is_old(now))
    }

    fn cost(&self, id: EntryId) -> (usize, u64) {
        let own = self.entries.get(&id).map(|kept| kept.weight);
        let about = self.about.get(&id).into_iter().flatten();
        own.into_iter()
            .chain(about.map(|(_, weight)| *weight))
            .fold((0, 0), |(count, bytes), weight| {
                (count + 1, bytes + weight.bytes())
            })
    }

    pub(crate) fn file(&self, hash: &Hash) -> Option<&Attachment> {
        self.files.get(hash).map(|(file, _)| file)
    }

    /// Messages and clips that have a file.
    pub(crate) fn mentions(&self, hash: &Hash) -> impl Iterator<Item = EntryId> {
        let by = self.files.get(hash).into_iter();
        by.flat_map(|(_, by)| by.iter().copied())
    }

    pub(crate) fn files(&self) -> impl Iterator<Item = Hash> + '_ {
        self.files.keys().copied()
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

/// After every place there is.
const END: Place = (
    u64::MAX,
    EntryId {
        author: MachineId([u8::MAX; 32]),
        sequence: u64::MAX,
    },
);

#[derive(Default)]
struct Step {
    ids: Vec<EntryId>,
    seen: BTreeSet<EntryId>,
    entries: usize,
    bytes: u64,
}

impl Step {
    fn is_full(&self) -> bool {
        self.entries >= STEP_ENTRIES || self.bytes >= STEP_BYTES
    }

    fn take(&mut self, id: EntryId, (entries, bytes): (usize, u64)) {
        if self.seen.insert(id) {
            self.ids.push(id);
            self.entries += entries;
            self.bytes += bytes;
        }
    }
}
