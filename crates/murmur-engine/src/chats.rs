//! What people write to each other.
//!
//! Only the machines of both get it, see `privacy`. `Engine::item` never returns it, so
//! that no history, search or tool of an agent has it: `person_page` is the one way to it.
//!
//! Whose machine something is from is looked up when it is asked for. An entry can arrive
//! before this machine knows that.

mod files;

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{
    Attachment, EntryId, Event, HumanId, Packed, PersonBond, PersonChat, PersonLine, PersonNote,
    PersonState, decode,
};

use crate::{
    Engine, EngineError,
    engine::{MAX_FILES, MAX_TEXT},
    history::{Bucket, Weight},
    members::Moment,
};

/// `None` is the owner of the room.
type Human = Option<HumanId>;

/// Up to which entry of an author, and the entry that says so.
type Upto = (u64, EntryId);

#[derive(Debug, Default)]
pub(crate) struct Chats {
    /// To whom each message is, in their order.
    said: BTreeMap<(Timestamp, EntryId), Human>,
    at: BTreeMap<EntryId, Timestamp>,
    /// The newest message of each machine to each person.
    newest: BTreeMap<(MachineId, Human), u64>,
    /// By who says it, whether it is about reading, and whose messages it is about.
    marks: BTreeMap<(MachineId, bool, MachineId), Upto>,
    /// What each machine said last about somebody.
    blocked: BTreeMap<(MachineId, Human), (Moment, bool)>,
}

impl Chats {
    /// The latest marks stay, or old messages would seem to be new.
    pub(crate) fn is_needed(&self, id: EntryId) -> bool {
        self.marks.values().any(|(_, mark)| *mark == id)
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        if let Some(at) = self.at.remove(&id) {
            self.said.remove(&(at, id));
        }
    }

    fn mark(&mut self, id: EntryId, is_read: bool, upto: &[EntryId]) {
        for target in upto {
            let held = self
                .marks
                .entry((id.author, is_read, target.author))
                .or_insert((target.sequence, id));
            if held.0 < target.sequence {
                *held = (target.sequence, id);
            }
        }
    }
}

impl Engine {
    pub(crate) fn learn_note(
        &mut self,
        id: EntryId,
        at: Timestamp,
        to: Human,
        note: &Packed<PersonNote>,
    ) {
        match note.read() {
            Ok(PersonNote::Said { .. }) => {
                self.chats.said.insert((at, id), to);
                self.chats.at.insert(id, at);
                let newest = self.chats.newest.entry((id.author, to)).or_default();
                *newest = id.sequence.max(*newest);
            }
            Ok(PersonNote::Got { upto }) => self.chats.mark(id, false, &upto),
            Ok(PersonNote::Read { upto }) => self.chats.mark(id, true, &upto),
            // By a later version, for a later version.
            Err(_) => {}
        }
    }

    pub(crate) fn learn_bond(&mut self, at: Moment, to: Human, bond: &Packed<PersonBond>) {
        let (_, author, _) = at;
        if let Ok(PersonBond::Blocked { who, blocked }) = bond.read()
            && self.members.human(author) == Some(to)
        {
            let held = self
                .chats
                .blocked
                .entry((author, who))
                .or_insert((at, blocked));
            if held.0 < at {
                *held = (at, blocked);
            }
        }
    }

    pub(crate) fn keep_note(
        &mut self,
        id: EntryId,
        to: Human,
        note: &Packed<PersonNote>,
        weight: Weight,
    ) {
        match note.read() {
            Ok(PersonNote::Said {
                attachments,
                reply_to,
                ..
            }) => {
                let bucket = Bucket::Person(id.author, to);
                self.history.add(id, weight, bucket, reply_to, &attachments);
            }
            Ok(PersonNote::Got { .. } | PersonNote::Read { .. }) => {
                self.history.add_useless(id, weight);
            }
            Err(_) => self.history.add(id, weight, Bucket::Unknown, None, &[]),
        }
    }

    fn own_human(&self) -> Human {
        self.human_of(self.id())
    }

    /// Somebody else who is in the room, by their name.
    pub(crate) fn other_human(&self, name: &Label) -> Result<Human, EngineError> {
        let human = self.human_named(name)?;
        match human == self.own_human() {
            true => Err(EngineError::OwnHuman),
            false => Ok(human),
        }
    }

    /// Up to which message of `author` a person has them all, or has read them.
    fn marked(&self, by: Human, is_read: bool, author: MachineId) -> u64 {
        let marks = self.chats.marks.iter();
        let marks = marks.filter(|((machine, read, about), _)| {
            *read == is_read && *about == author && self.members.human(*machine) == Some(by)
        });
        marks.map(|(_, (upto, _))| *upto).max().unwrap_or(0)
    }

    /// Whether this Human takes nothing from a person. The newest word of any of their
    /// machines counts.
    pub fn is_person_blocked(&self, who: Option<HumanId>) -> bool {
        let words = self.chats.blocked.iter();
        let own = words.filter(|((by, about), _)| *about == who && self.is_same_human(*by));
        let latest = own.map(|(_, word)| *word).max();
        latest.is_some_and(|(_, blocked)| blocked)
    }

    pub fn block_person(
        &mut self,
        name: &Label,
        blocked: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let who = self.other_human(name)?;
        if self.is_person_blocked(who) == blocked {
            return Ok(());
        }
        let bond = PersonBond::Blocked { who, blocked };
        let bond = Packed::new(&bond).map_err(|_| EngineError::Internal)?;
        let to = self.own_human();
        self.transact(now, |engine| {
            engine.record(Event::Bond { to, bond }, now)?;
            // What they wrote in between arrives now.
            engine.confirm_notes(now)
        })
    }

    fn note(&mut self, to: Human, note: &PersonNote, now: u64) -> Result<EntryId, EngineError> {
        let note = Packed::new(note).map_err(|_| EngineError::Internal)?;
        self.record(Event::Personal { to, note }, now)
    }

    /// Writes to another person in the room.
    pub fn tell_person(
        &mut self,
        name: &Label,
        text: String,
        attachments: Vec<Attachment>,
        reply_to: Option<EntryId>,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let to = self.other_human(name)?;
        if self.is_person_blocked(to) {
            return Err(EngineError::PersonBlocked(name.clone()));
        }
        if text.len() > MAX_TEXT {
            return Err(EngineError::TextTooLong(text.len()));
        }
        if attachments.len() > MAX_FILES {
            return Err(EngineError::TooManyFiles(attachments.len()));
        }
        if !attachments.is_empty() {
            self.require_space()?;
        }
        // An answer names only what is part of the same chat.
        let reply_to = reply_to.filter(|id| self.is_between(*id, to));
        let said = PersonNote::Said {
            text,
            attachments,
            reply_to,
        };
        self.note(to, &said, now)
    }

    /// Whether this is a message between this Human and that one.
    fn is_between(&self, id: EntryId, other: Human) -> bool {
        let at = self.chats.at.get(&id);
        let to = at.and_then(|at| self.chats.said.get(&(*at, id)));
        to.is_some_and(|to| self.belongs(id, *to, other))
    }

    /// Whether a message with this author and receiver is part of the chat with `other`.
    fn belongs(&self, id: EntryId, to: Human, other: Human) -> bool {
        let own = self.own_human();
        let Some(from) = self.members.human(id.author) else {
            return false;
        };
        own != other && ((from == own && to == other) || (from == other && to == own))
    }

    /// What they wrote before this Human blocked them stays. The rest waits.
    fn is_shown(&self, id: EntryId, other: Human) -> bool {
        self.is_same_human(id.author)
            || !self.is_person_blocked(other)
            || id.sequence <= self.marked(self.own_human(), false, id.author)
    }

    /// The messages of both, newest first, and whether there are more.
    pub fn person_page(
        &self,
        name: &Label,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<(Vec<PersonLine>, bool), EngineError> {
        let other = self.other_human(name)?;
        let mut lines = Vec::new();
        for ((at, id), to) in self.chats.said.iter().rev() {
            if before.is_some_and(|before| *at >= before)
                || !self.belongs(*id, *to, other)
                || !self.is_shown(*id, other)
            {
                continue;
            }
            let Some((text, attachments, reply_to)) = self.person_said(*id)? else {
                continue;
            };
            if lines.len() >= limit {
                return Ok((lines, true));
            }
            lines.push(PersonLine {
                id: *id,
                at: *at,
                is_yours: self.is_same_human(id.author),
                machine: self.members.name(id.author).ok_or(EngineError::Internal)?,
                text,
                attachments,
                reply_to,
                state: self.person_state(*id, *to),
            });
        }
        Ok((lines, false))
    }

    #[allow(clippy::type_complexity)]
    fn person_said(
        &self,
        id: EntryId,
    ) -> Result<Option<(String, Vec<Attachment>, Option<EntryId>)>, EngineError> {
        let Some(shown) = self.store.shown(id.author, id.sequence)? else {
            return Ok(None);
        };
        let Ok(Event::Personal { note, .. }) = decode(&shown.entry.body) else {
            return Ok(None);
        };
        Ok(match note.read() {
            Ok(PersonNote::Said {
                text,
                attachments,
                reply_to,
            }) => Some((text, attachments, reply_to)),
            _ => None,
        })
    }

    fn person_state(&self, id: EntryId, to: Human) -> PersonState {
        if id.sequence <= self.marked(to, true, id.author) {
            PersonState::Read
        } else if id.sequence <= self.marked(to, false, id.author) {
            PersonState::Arrived
        } else {
            PersonState::Waits
        }
    }

    /// Each chat with somebody who is in the room, without a word of it.
    pub fn person_chats(&self) -> BTreeMap<Option<HumanId>, PersonChat> {
        let own = self.own_human();
        let humans = self.humans().into_iter().map(|(human, _)| human);
        let mut chats: BTreeMap<_, _> = humans
            .filter(|human| *human != own)
            .map(|human| {
                let chat = PersonChat {
                    is_blocked: self.is_person_blocked(human),
                    ..PersonChat::default()
                };
                (human, chat)
            })
            .collect();
        for ((at, id), to) in &self.chats.said {
            let Some(from) = self.members.human(id.author) else {
                continue;
            };
            let other = if from == own { *to } else { from };
            if !self.belongs(*id, *to, other) || !self.is_shown(*id, other) {
                continue;
            }
            let Some(chat) = chats.get_mut(&other) else {
                continue;
            };
            chat.last_at = Some(at.millis);
            if from != own && self.person_state(*id, own) != PersonState::Read {
                chat.unread += 1;
                chat.wrote_at = Some(at.millis);
            }
        }
        chats
    }

    /// The Human looked at all that a person wrote to them. Returns whether that is new.
    pub fn read_person(&mut self, name: &Label, now: u64) -> Result<bool, EngineError> {
        let other = self.other_human(name)?;
        if self.is_person_blocked(other) {
            return Ok(false);
        }
        let upto = self.unmarked(other, true);
        if upto.is_empty() {
            return Ok(false);
        }
        self.note(other, &PersonNote::Read { upto }, now)?;
        Ok(true)
    }

    /// The newest message of each machine of `from` to this Human, unless it is marked.
    fn unmarked(&self, from: Human, is_read: bool) -> Vec<EntryId> {
        let own = self.own_human();
        let newest = self.chats.newest.iter();
        let theirs = newest
            .filter(|((author, to), _)| *to == own && self.members.human(*author) == Some(from));
        theirs
            .filter(|((author, _), sequence)| **sequence > self.marked(own, is_read, *author))
            .map(|((author, _), sequence)| EntryId {
                author: *author,
                sequence: *sequence,
            })
            .collect()
    }

    /// Tells others that what they wrote to this Human is here.
    pub(crate) fn confirm_notes(&mut self, now: u64) -> Result<(), EngineError> {
        let own_id = self.id();
        // Before it has read whose it is, it would answer as somebody else.
        if !self.members.contains(own_id) || self.chats.newest.is_empty() {
            return Ok(());
        }
        let own = self.own_human();
        let authors = self.chats.newest.keys().filter(|(_, to)| *to == own);
        let from: BTreeSet<Human> = authors
            .filter_map(|(author, _)| self.members.human(*author))
            .filter(|from| *from != own && !self.is_person_blocked(*from))
            .collect();
        for from in from {
            let upto = self.unmarked(from, false);
            if !upto.is_empty() {
                self.note(from, &PersonNote::Got { upto }, now)?;
            }
        }
        Ok(())
    }
}
