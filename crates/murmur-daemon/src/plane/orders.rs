//! What one machine has to do in Plane at the moment.

use std::{collections::BTreeMap, time::Duration};

use murmur_core::MachineId;
use murmur_engine::Story;
use murmur_proto::{AgentRef, EntryId, TaskAct, TaskEntry, TaskId};

use super::{authors::Before, port::Given};

/// What the log wants at the moment.
#[derive(Debug, Clone, Default)]
pub(super) struct Orders {
    pub(super) given: Vec<Given>,
    pub(super) acts: Vec<(EntryId, TaskEntry)>,
    pub(super) workers: Option<BTreeMap<TaskId, AgentRef>>,
    /// The last entry of each machine that is here now.
    pub(super) seen: Vec<EntryId>,
    /// Between two looks at a project.
    pub(super) pause: Duration,
    /// Somebody pressed "Refresh".
    pub(super) at_once: bool,
    /// This machine reads for all. Else it only writes.
    pub(super) reads: bool,
    pub(super) own: Option<MachineId>,
    /// Those that write what was done on them.
    pub(super) others: Vec<MachineId>,
    /// The texts that a task has here: in the last list, and by the log.
    pub(super) texts: BTreeMap<TaskId, Vec<String>>,
    /// The texts that the Human allowed. Empty if murmur has an account of its own.
    pub(super) before: BTreeMap<TaskId, Before>,
    /// Who did what lately, for the one that reads.
    pub(super) stories: Vec<Story>,
    /// How many requests this machine may send in a minute.
    pub(super) share: usize,
}

impl Orders {
    /// Whether this machine has to carry out an act.
    pub(super) fn is_mine(&self, act: EntryId) -> bool {
        self.own == Some(act.author) || self.reads && !self.others.contains(&act.author)
    }

    /// Whether another machine has to do something first: to the same task, or to the
    /// goal that it becomes a part of. Plane would else be asked for a step that does
    /// not fit yet.
    pub(super) fn waits(&self, index: usize) -> bool {
        let Some((_, entry)) = self.acts.get(index) else {
            return false;
        };
        let (goal, first) = match &entry.act {
            TaskAct::Plan { part_of, after, .. } => (part_of.as_ref(), after.as_deref()),
            _ => (None, None),
        };
        let first = first.unwrap_or_default();
        let wanted = [entry.act.task(), goal];
        self.acts[..index].iter().any(|(id, before)| {
            let made = TaskId::New(*id);
            let about = match &before.act {
                TaskAct::New { .. } => Some(&made),
                act => act.task(),
            };
            // Of those that come before it, only that they are there matters.
            !self.is_mine(*id)
                && (about.is_some() && wanted.contains(&about) || first.contains(&made))
        })
    }
}
