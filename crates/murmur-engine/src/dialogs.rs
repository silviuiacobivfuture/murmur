//! What Claude Code asks its user, from the first entry to the last.

use murmur_core::Label;
use murmur_proto::{Ask, Closed, DialogReply, EntryId, Event, Item};

use crate::{Engine, EngineError, members::Moment};

/// Derived from the log. `Engine::scan` begins with an empty one.
#[derive(Debug, Default)]
pub(crate) struct Dialogs {}

impl Dialogs {
    /// Notes an entry that counts. `is_own` says whether its author belongs to
    /// the Human of this machine; anything else has no effect here.
    ///
    /// - An answer or the end may arrive before the dialog itself.
    /// - `DialogClosed` counts only from the machine that wrote the dialog.
    /// - Several answers can arrive. The asking machine takes the first valid one
    ///   it gets, and `Closed::Murmur` tells the others which one that was.
    pub(crate) fn learn(&mut self, id: EntryId, at: Moment, event: &Event, is_own: bool) {
        let _ = (id, at, event, is_own);
    }

    /// Its entry was deleted, because it is old.
    pub(crate) fn forget(&mut self, id: EntryId) {
        let _ = id;
    }

    /// Open ones must not be deleted.
    pub(crate) fn is_open(&self, id: EntryId) -> bool {
        let _ = id;
        false
    }
}

impl Engine {
    /// Records a dialog of an agent here. Fails if the instance is not enabled,
    /// or the dialog is larger than `MAX_DIALOG` or not well formed.
    pub fn open_dialog(
        &mut self,
        claude_session: &str,
        ask: Ask,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let _ = (claude_session, ask, now);
        Err(EngineError::Unfinished)
    }

    /// Dialogs of this Human's agents that are open and have no valid answer,
    /// oldest first.
    pub fn dialogs(&self) -> Vec<Item> {
        Vec::new()
    }

    /// The Human's answer, from any of their machines. Fails if the dialog is not
    /// open any more, or the answer does not fit: a pick for every question,
    /// known choices only, one of them unless several are allowed, and
    /// `DialogReply::Allow` for a permission.
    pub fn answer_dialog(
        &mut self,
        dialog: EntryId,
        reply: DialogReply,
        now: u64,
    ) -> Result<(), EngineError> {
        let _ = (dialog, reply, now);
        Err(EngineError::Unfinished)
    }

    /// For a dialog of this machine: the first valid answer that arrived, and
    /// its entry, for `Closed::Murmur`.
    pub fn dialog_reply(&self, dialog: EntryId) -> Option<(EntryId, DialogReply)> {
        let _ = dialog;
        None
    }

    /// Ends a dialog of this machine. Doing it twice is safe.
    pub fn close_dialog(
        &mut self,
        dialog: EntryId,
        how: Closed,
        now: u64,
    ) -> Result<(), EngineError> {
        let _ = (dialog, how, now);
        Err(EngineError::Unfinished)
    }

    /// Dialogs that this machine wrote and has not closed, with the name of the
    /// agent. After a start, the daemon closes those that nobody reclaims.
    pub fn own_dialogs(&self) -> Vec<(EntryId, Label)> {
        Vec::new()
    }
}
