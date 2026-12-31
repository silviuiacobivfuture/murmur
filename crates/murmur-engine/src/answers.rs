//! Which answers of agents the Human has read, on any of their machines.
//!
//! Whoever reads an answer has seen what the same agent said before. So one mark
//! for each agent is enough, and only its newest answer can be unread. An agent
//! that answers hundreds of times is still one thing to look at.

use std::collections::BTreeMap;

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{Answer, EntryId, Item, MAX_READ};

use crate::{Engine, EngineError, engine::MARKS};

/// Older ones are history and wait for nobody.
const UNREAD_MILLIS: u64 = 30 * 24 * 60 * 60 * 1000;

#[derive(Debug)]
struct Said {
    at: Timestamp,
    /// The message it answers.
    to: EntryId,
}

/// Every answer that still has a body, by its agent and its place in the log of
/// that machine. Derived from the log.
#[derive(Debug, Default)]
pub(crate) struct Answers(BTreeMap<MachineId, BTreeMap<Label, BTreeMap<u64, Said>>>);

impl Answers {
    pub(crate) fn learn(&mut self, id: EntryId, at: Timestamp, answer: &Answer) {
        let agents = self.0.entry(id.author).or_default();
        let said = agents.entry(answer.from.clone()).or_default();
        said.insert(id.sequence, Said { at, to: answer.to });
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        if let Some(agents) = self.0.get_mut(&id.author) {
            agents.retain(|_, said| {
                said.remove(&id.sequence);
                !said.is_empty()
            });
        }
    }

    fn find(&self, id: EntryId) -> Option<(&Label, &Said)> {
        let mut agents = self.0.get(&id.author)?.iter();
        agents.find_map(|(name, said)| Some((name, said.get(&id.sequence)?)))
    }

    /// The newest mark of each agent, latest answers first and at most
    /// `MAX_READ`. The same on every machine that has the same marks.
    fn newest(&self, marks: &[EntryId]) -> Vec<(Timestamp, EntryId)> {
        let mut newest: BTreeMap<(MachineId, &Label), (u64, Timestamp)> = BTreeMap::new();
        for id in marks {
            if let Some((name, said)) = self.find(*id) {
                let mark = newest.entry((id.author, name)).or_default();
                *mark = (*mark).max((id.sequence, said.at));
            }
        }
        let marks = newest.into_iter().map(|((author, _), (sequence, at))| {
            let id = EntryId { author, sequence };
            (at, id)
        });
        let mut marks: Vec<_> = marks.collect();
        marks.sort_unstable_by(|one, other| other.cmp(one));
        marks.truncate(MAX_READ);
        marks
    }
}

impl Engine {
    /// Whether any agent answered, or wrote to another one.
    pub fn has_talked(&self) -> bool {
        !self.answers.0.is_empty() || self.messages.has_one_of_an_agent()
    }

    /// The newest answer of each agent to the Human of this machine, unless it
    /// was read. Oldest first.
    pub fn unread(&self, now: u64) -> Vec<EntryId> {
        let marks = self.answers.newest(&self.marks);
        // Then older marks were given up. What they covered stays read.
        let all_before = (marks.len() == MAX_READ).then(|| marks.last()).flatten();
        let mut read = BTreeMap::new();
        for (_, id) in &marks {
            if let Some((name, _)) = self.answers.find(*id) {
                read.insert((id.author, name), id.sequence);
            }
        }
        let mut unread = Vec::new();
        for (author, agents) in &self.answers.0 {
            for (name, said) in agents {
                let id = |sequence| EntryId {
                    author: *author,
                    sequence,
                };
                let mut said = said.iter().rev();
                let newest = said.find(|(sequence, said)| self.is_for_us(id(**sequence), said.to));
                let Some((sequence, said)) = newest else {
                    continue;
                };
                let key = (said.at, id(*sequence));
                let is_read = read
                    .get(&(*author, name))
                    .is_some_and(|upto| upto >= sequence)
                    || all_before.is_some_and(|oldest| key <= *oldest);
                let is_old = said.at.millis.saturating_add(UNREAD_MILLIS) <= now;
                if !is_read && !is_old {
                    unread.push(key);
                }
            }
        }
        unread.sort_unstable();
        unread.into_iter().map(|(_, id)| id).collect()
    }

    /// As `unread`, to show them.
    pub fn unread_answers(&self, now: u64) -> Vec<Item> {
        // One that cannot be read now is shown again later.
        self.items(self.unread(now)).unwrap_or_default()
    }

    /// Whether the Human of this machine wrote the message that is answered, to
    /// a machine that may answer it. An agent here also answers other Humans.
    fn is_for_us(&self, answer: EntryId, to: EntryId) -> bool {
        self.members.counts(answer)
            && self.is_same_human(to.author)
            && self.messages.is_from_user(to)
            && self.messages.receiver(to) == Some(answer.author)
    }

    /// What the Human's other machines have to know: the marks for answers that
    /// are here, at most `MAX_READ`.
    pub fn read_answers(&self) -> Vec<EntryId> {
        let marks = self.answers.newest(&self.marks).into_iter();
        marks.map(|(_, id)| id).collect()
    }

    /// The Human read these here. Returns whether that is new. Anything that is
    /// not an answer is ignored.
    pub fn mark_read(&mut self, answers: &[EntryId], now: u64) -> Result<bool, EngineError> {
        let known = answers.iter().copied();
        let known: Vec<_> = known
            .filter(|id| self.answers.find(*id).is_some())
            .collect();
        self.add_marks(&known, now)
    }

    /// The Human read these on another machine of theirs. An answer can arrive
    /// after its mark.
    pub fn learn_read(&mut self, answers: &[EntryId], now: u64) -> Result<bool, EngineError> {
        self.add_marks(&answers[..answers.len().min(MAX_READ)], now)
    }

    fn add_marks(&mut self, new: &[EntryId], now: u64) -> Result<bool, EngineError> {
        let mut marks = self.marks.clone();
        marks.extend(new);
        let known = self.answers.newest(&marks).into_iter().map(|(_, id)| id);
        let known: Vec<_> = known.collect();
        // The rest was deleted, or never was an answer.
        marks.retain(|id| self.versions.seen(id.author) < id.sequence);
        marks.sort_unstable();
        marks.dedup();
        marks.truncate(MAX_READ);
        marks.splice(..0, known);
        if marks == self.marks {
            return Ok(false);
        }
        let json = serde_json::to_vec(&marks).map_err(|_| EngineError::Internal)?;
        self.transact(now, |engine| {
            engine.pending.settings.push((MARKS, json));
            Ok(())
        })?;
        self.marks = marks;
        Ok(true)
    }
}
