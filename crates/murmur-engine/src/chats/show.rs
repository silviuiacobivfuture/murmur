//! What is shown of the chats with people.

use std::collections::BTreeMap;

use murmur_core::{Label, Timestamp};
use murmur_proto::{
    Attachment, EntryId, Event, HumanId, PersonChat, PersonLine, PersonNote, PersonState, decode,
};

use super::Human;
use crate::{Engine, EngineError};

impl Engine {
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
    pub fn person_chats(&self, now: u64) -> BTreeMap<Option<HumanId>, PersonChat> {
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
        for wish in self.wishes_to_answer(now) {
            if let Some(chat) = chats.get_mut(&wish.from) {
                chat.asked_at = chat.asked_at.max(Some(wish.id_millis()));
            }
        }
        for (human, at) in self.wishes_answered(now) {
            if let Some(chat) = chats.get_mut(&human).filter(|chat| !chat.is_blocked) {
                chat.answered_at = Some(at);
            }
        }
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
}
