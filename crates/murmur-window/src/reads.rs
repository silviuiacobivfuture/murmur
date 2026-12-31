//! Up to when the Human has read each conversation, for the counts of what is new
//! and for the line before it. The file is beside the settings of the window.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use murmur_core::Recipient;
use murmur_proto::{EndedRequest, EntryId, RoleEnd, Sender};
use serde::{Deserialize, Serialize};

use crate::{app::App, names::Renames, text, threads::Entry};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Room {
    /// The first visit. What was there before counts as read.
    since: u64,
    /// In Unix milliseconds.
    read: BTreeMap<String, u64>,
    /// Requests that ended, and that the Human has seen.
    #[serde(default)]
    seen: Vec<EntryId>,
}

/// By the ID of the room.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reads(BTreeMap<String, Room>);

fn beside(preferences: &Path) -> PathBuf {
    preferences.with_file_name("read.json")
}

impl Reads {
    /// A missing or damaged file means that nothing is new.
    pub fn load(preferences: Option<&Path>) -> Self {
        preferences
            .and_then(|path| std::fs::read(beside(path)).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn save(&self, preferences: &Path) -> std::io::Result<()> {
        let path = beside(preferences);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = path.with_extension("new");
        std::fs::write(&new, serde_json::to_vec(self)?)?;
        std::fs::rename(new, path)
    }

    fn until(&self, room: &str, with: &Recipient) -> u64 {
        let Some(room) = self.0.get(room) else {
            return u64::MAX;
        };
        let read = room.read.get(&with.to_string()).copied();
        read.unwrap_or(room.since)
    }

    /// A conversation stays read under its new name.
    pub fn renamed(&mut self, room: &str, renames: &Renames) {
        let Some(room) = self.0.get_mut(room) else {
            return;
        };
        for (with, at) in std::mem::take(&mut room.read) {
            let now = with
                .parse()
                .map(|with| renames.recipient(&with).to_string());
            let read = room.read.entry(now.unwrap_or(with)).or_default();
            *read = at.max(*read);
        }
    }

    /// Whether this is new for the file.
    fn note(&mut self, room: &str, with: &Recipient, at: u64) -> bool {
        if at <= self.until(room, with) {
            return false;
        }
        let room = self.0.entry(room.to_owned()).or_default();
        room.read.insert(with.to_string(), at);
        true
    }
}

/// Written by somebody else than the Human of this window.
fn is_from_others(entry: &Entry) -> bool {
    entry.item.other_human.is_some()
        || entry
            .message()
            .is_some_and(|message| message.from != Sender::User)
}

impl App {
    /// The first message of a conversation that was not read, and how many there are.
    pub(crate) fn unread(&self, with: &Recipient) -> (Option<EntryId>, usize) {
        let until = self.reads.until(&self.here(), with);
        let thread = self.model.sorted.thread(with);
        let entries = thread.map_or(&[][..], |thread| &thread.entries);
        let after = |entry: &&Entry| entry.item.timestamp.millis > until;
        let news = entries.iter().rev().take_while(after);
        let mut found = (None, 0);
        for entry in news.filter(|entry| is_from_others(entry)) {
            found = (Some(entry.id()), found.1 + 1);
        }
        found
    }

    /// A conversation is read when its end is on the screen.
    pub(crate) fn note_seen(&mut self, with: &Recipient) {
        let thread = self.model.sorted.thread(with);
        let Some(last) = thread.and_then(|thread| thread.entries.last()) else {
            return;
        };
        let (at, here) = (last.item.timestamp.millis, self.here());
        if self.reads.note(&here, with, at) {
            self.keep_reads();
        }
    }

    /// Notes the first visit of a room.
    pub(crate) fn note_visit(&mut self) {
        let here = self.here();
        if self.model.status.is_none() || here.is_empty() || self.reads.0.contains_key(&here) {
            return;
        }
        let since = text::now();
        self.reads.0.insert(
            here,
            Room {
                since,
                ..Room::default()
            },
        );
        self.keep_reads();
    }

    /// Requests that ended without what the Human wanted, until they were seen.
    pub(crate) fn ended_requests(&self) -> Vec<EndedRequest> {
        let ended = self
            .model
            .status
            .iter()
            .flat_map(|status| &status.roles.ended);
        let room = self.reads.0.get(&self.here());
        let is_seen = |id| room.is_some_and(|room| room.seen.contains(id));
        ended
            .filter(|one| one.how != RoleEnd::Done && !is_seen(&one.id))
            .cloned()
            .collect()
    }

    pub(crate) fn see_ended(&mut self, id: EntryId) {
        // The daemon tells of the last day only.
        const MOST: usize = 50;
        let room = self.reads.0.entry(self.here()).or_default();
        room.seen.push(id);
        let surplus = room.seen.len().saturating_sub(MOST);
        room.seen.drain(..surplus);
        self.keep_reads();
    }

    fn keep_reads(&self) {
        if let Some(preferences) = &self.options.preferences {
            // It is a convenience, so a full disk is no reason to complain.
            let _ = self.reads.save(preferences);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_read_is_known_again() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("window.json");
        let with: Recipient = "docs@desk".parse().unwrap();
        let mut reads = Reads::load(Some(&path));
        assert_eq!(reads.until("1a", &with), u64::MAX);
        let since = 50;
        let room = Room {
            since,
            ..Room::default()
        };
        reads.0.insert("1a".into(), room);
        assert!(!reads.note("1a", &with, 50));
        assert!(reads.note("1a", &with, 60));
        reads.save(&path).unwrap();
        let again = Reads::load(Some(&path));
        assert_eq!(again, reads);
        assert_eq!(again.until("1a", &with), 60);
    }
}
