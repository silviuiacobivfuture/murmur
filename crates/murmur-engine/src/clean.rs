//! Keeps the history within its limits.

use std::collections::HashSet;

use murmur_core::VersionVector;
use murmur_proto::{Attachment, Delivery};
use murmur_store::{Hash, StoreError, nearly_full, spare};

use crate::{Engine, EngineError, Retention, engine::RETENTION, messages::MESSAGE_LIFETIME_MILLIS};

/// What the history uses, for display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Storage {
    /// Entries in the log, with or without their contents.
    pub entries: u64,
    /// Messages and clips that can still be read.
    pub kept: u64,
    /// Bytes they use, with everything about them.
    pub bytes: u64,
    /// Bytes in the database that were deleted and not used again yet.
    pub released: u64,
    pub disk_free: u64,
    pub disk_total: u64,
}

impl Engine {
    /// Closes messages that waited too long and deletes a little of what
    /// exceeds the limits, in one short transaction. Returns whether there may
    /// be more. To be called at start and about every hour until it returns
    /// false, after unneeded files were deleted.
    pub fn clean(&mut self, now: u64) -> Result<bool, EngineError> {
        self.transact(now, |engine| {
            engine.expire_overdue(now)?;
            let short_of = engine.disk_short_of();
            let (messages, dialogs) = (&engine.messages, &engine.dialogs);
            let leads = &engine.leads;
            // Nobody closes those of a machine that left.
            let members = &engine.members;
            let (history, releases) = (&engine.history, &engine.releases);
            let chats = &engine.chats;
            let tasks = engine.board.kept(now, |id| history.is_old(id, now));
            let mut excess = history.excess(engine.retention, short_of, now, |id| {
                messages.is_open(id)
                    || releases.is_needed(id)
                    || chats.is_needed(id)
                    || tasks.needed.contains(&id)
                    || leads.is_needed(id)
                    || (dialogs.is_open(id) && members.contains(id.author))
            });
            // All about a task goes at once, or the rest would tell something else.
            let others = excess.iter().filter_map(|id| tasks.together.get(id));
            let others: Vec<_> = others.flatten().copied().collect();
            excess.extend(others);
            excess.sort_unstable();
            excess.dedup();
            for id in &excess {
                if let Some(question) = engine.history.replied_to(*id) {
                    engine.messages.lost_answer(question);
                }
                let gone = engine.history.forget(*id);
                for id in &gone {
                    engine.talks.forget(*id);
                    engine.index.forget(*id);
                    engine.answers.forget(*id);
                    engine.bound.forget(*id);
                    engine.chats.forget(*id);
                }
                let gone = gone.into_iter().map(|id| (id.author, id.sequence));
                engine.pending.shorten.extend(gone);
                engine.messages.forget(*id);
                engine.shares.forget(*id);
                engine.dialogs.forget(*id);
                engine.board.forget(*id);
            }
            Ok(!excess.is_empty())
        })
    }

    fn expire_overdue(&mut self, now: u64) -> Result<(), EngineError> {
        let own = self.id();
        if !self.members.contains(own) {
            return Ok(());
        }
        self.date_release(now)?;
        let mut overdue = self.messages.overdue(own, now);
        // A task waits for its agent, however long that takes.
        overdue.retain(|(id, _, _)| {
            let message = self.messages.open_message(*id);
            !message.is_some_and(|message| self.brings_task(message))
        });
        for (id, receiver, since) in overdue {
            // It gets its time again once the versions are the same.
            let counts = self.delivers_since(id, receiver);
            if counts.is_none_or(|counts| {
                now.saturating_sub(counts.max(since)) < MESSAGE_LIFETIME_MILLIS
            }) {
                continue;
            }
            self.progress(id, Delivery::Expired, now)?;
        }
        Ok(())
    }

    /// Bytes the disk is short of. Deleting history makes room only inside the
    /// database, so what was deleted already counts as free.
    fn disk_short_of(&self) -> u64 {
        let Ok(space) = self.store.space() else {
            return 0;
        };
        let released = self.store.released().unwrap_or(0);
        spare(space)
            .saturating_sub(space.free)
            .saturating_sub(released)
    }

    /// Fails if only messages should still be written.
    pub(crate) fn require_space(&self) -> Result<(), EngineError> {
        match self.store.space() {
            Ok(space) if space.free < nearly_full(space) => Err(StoreError::LowSpace.into()),
            _ => Ok(()),
        }
    }

    pub fn retention(&self) -> Retention {
        self.retention
    }

    /// Takes effect at the next cleanup.
    pub fn set_retention(&mut self, retention: Retention, now: u64) -> Result<(), EngineError> {
        self.transact(now, |engine| {
            let json = serde_json::to_vec(&retention).map_err(|_| EngineError::Internal)?;
            engine.pending.settings.push((RETENTION, json));
            Ok(())
        })?;
        self.retention = retention;
        Ok(())
    }

    /// How many entries were read from the disk since the start, for tests of what a
    /// request costs.
    pub fn entries_read(&self) -> u64 {
        self.store.entries_read()
    }

    pub fn storage(&self) -> Result<Storage, EngineError> {
        let nothing = VersionVector::default();
        let space = self.store.space()?;
        Ok(Storage {
            entries: self.versions.missing_from(&nothing).map(|r| r.last).sum(),
            kept: self.history.len() as u64,
            bytes: self.history.bytes(),
            released: self.store.released()?,
            disk_free: space.free,
            disk_total: space.total,
        })
    }

    /// Looks up a file that the history mentions.
    pub fn file(&self, hash: &Hash) -> Option<Attachment> {
        self.history.file(hash).cloned()
    }

    /// Files that the history mentions. All others can be deleted.
    pub fn files_mentioned(&self) -> HashSet<Hash> {
        self.history.files().collect()
    }

    /// Files of messages that are still on their way. They must not be evicted.
    pub fn files_needed(&self) -> HashSet<Hash> {
        let open = self.messages.open();
        open.flat_map(|(_, message, _)| message.attachments.iter().map(|file| file.hash))
            .collect()
    }
}
