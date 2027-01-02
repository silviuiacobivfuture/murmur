//! Files that people send to each other, and who may fetch them.

use murmur_core::MachineId;
use murmur_proto::{Attachment, Event, PersonNote, decode};
use murmur_store::Hash;

use crate::{Engine, EngineError};

impl Engine {
    /// Whether a message of this Human to another person brings a file to this reader.
    pub(crate) fn person_may_have(&self, hash: &Hash, reader: MachineId) -> bool {
        let Some(reader) = self.members.human(reader) else {
            return false;
        };
        self.history.mentions(hash).any(|id| {
            let at = self.chats.at.get(&id);
            let to = at.and_then(|at| self.chats.said.get(&(*at, id)));
            self.is_same_human(id.author) && to == Some(&reader)
        })
    }

    /// Those of the newest messages, newest first.
    pub fn recent_person_files(&self, limit: usize) -> Result<Vec<Attachment>, EngineError> {
        let mut files = Vec::new();
        for (_, id) in self.chats.said.keys().rev().take(limit) {
            let Some(shown) = self.store.shown(id.author, id.sequence)? else {
                continue;
            };
            if let Ok(event) = decode(&shown.entry.body) {
                files.extend(self.person_files(id.author, &event));
            }
        }
        Ok(files)
    }

    /// Whether a file is known only from what people wrote to each other.
    pub fn is_between_people(&self, hash: &Hash) -> bool {
        let mut mentions = self.history.mentions(hash).peekable();
        mentions.peek().is_some() && mentions.all(|id| self.chats.at.contains_key(&id))
    }

    /// Files of a new entry that this Human should have here without asking: what somebody
    /// wrote to them, or what they wrote on another machine.
    pub fn person_files(&self, author: MachineId, event: &Event) -> Vec<Attachment> {
        let Event::Personal { to, note } = event else {
            return Vec::new();
        };
        let Some(from) = self.members.human(author) else {
            return Vec::new();
        };
        let own = self.own_human();
        let is_ours = from == own || (*to == own && !self.is_person_blocked(from));
        match note.read() {
            Ok(PersonNote::Said { attachments, .. }) if is_ours => attachments,
            _ => Vec::new(),
        }
    }
}
