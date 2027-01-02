//! Why messages were sent, and which task of the Human they are about.

use std::collections::btree_map::Entry;

use murmur_core::MachineId;
use murmur_proto::{EntryId, Reason};

use super::Messages;

/// What is kept in memory of the reason for a message.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Known {
    /// Where the rest of it can be read.
    pub(crate) entry: EntryId,
    pub(crate) task: Option<EntryId>,
    pub(super) together: bool,
}

impl Messages {
    pub(crate) fn explain(&mut self, message: EntryId, entry: EntryId, reason: &Reason) {
        let known = Known {
            entry,
            task: reason.task,
            together: reason.together,
        };
        // The first one was there when the message was decided about.
        if let Entry::Vacant(place) = self.reasons.entry(message) {
            place.insert(known);
            if let Some(task) = reason.task {
                self.by_task.entry(task).or_default().insert(message);
            }
        }
    }

    pub(crate) fn reason(&self, message: EntryId) -> Option<Known> {
        self.reasons.get(&message).copied()
    }

    /// Whether `task` is a message from the Human that lets the agents of
    /// `machine` write to others about it. `is_theirs` says whether a machine
    /// belongs to the Human who wrote the task.
    pub(crate) fn may_work_together(
        &self,
        task: EntryId,
        machine: MachineId,
        is_theirs: impl Fn(MachineId) -> bool,
    ) -> bool {
        let Some(user) = self.tracked.get(&task).filter(|task| task.from_user) else {
            return false;
        };
        let is_allowed = self.reasons.get(&task).is_some_and(|r| r.together);
        // It got the task from the Human, or from an agent of theirs that works
        // on it. Otherwise another Human could hand it to themselves.
        let has_it = user.receiver == machine
            || self.by_task.get(&task).into_iter().flatten().any(|id| {
                is_theirs(id.author) && self.tracked.get(id).is_some_and(|m| m.receiver == machine)
            });
        is_allowed && has_it
    }

    pub(super) fn leave_task(&mut self, message: EntryId, reason: Known) {
        if let Some(task) = reason.task
            && let Some(messages) = self.by_task.get_mut(&task)
        {
            messages.remove(&message);
            if messages.is_empty() {
                self.by_task.remove(&task);
            }
        }
    }
}
