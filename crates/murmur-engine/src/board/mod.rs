//! Tasks: what agents, the Human and murmur did to them.
//!
//! Plane is the truth about a task. The log keeps the acts, so that nothing is
//! lost while a machine or Plane is away. A task is what Plane said last, with
//! the acts on top that are not in it yet. Who works on it and reviews it is only
//! in the log.
//!
//! `state` folds the acts of one task, `people` knows who led when, `view` puts
//! tasks together for display, `checks` and `acts` write a new act, `telling` looks
//! after messages about tasks, `free` is for projects without checks, `proof` for what a
//! reviewer has to say, `refusals` knows what Plane did not take, and `review` says what
//! follows as time goes by.

mod acts;
mod checks;
mod flow;
mod free;
mod moved;
mod notes;
mod people;
mod proof;
mod refusals;
mod review;
mod seats;
mod state;
mod telling;
mod text;
mod view;

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::VersionVector;
use murmur_proto::{
    EntryId, PlaneInfo, ProjectRef, Refused, SharedTasks, TaskAct, TaskEntry, TaskId,
};

pub use self::{
    flow::{FlowRoom, LEAD_AWAY, flow},
    refusals::Unmet,
    review::{AgentSeen, BACK_MILLIS, Due, Look, SILENT_MILLIS, Seen, due, may_review},
    seats::Seats,
    telling::Telling,
    text::{task_text, text_mark},
};
use self::{people::People, state::Fate, view::KEEP_MILLIS};
use crate::{Engine, members::Moment};

/// What the machine that asks Plane said about an act: the task it made, and why
/// it wrote nothing.
type Said = (Option<TaskId>, Option<String>);

#[derive(Debug, Default)]
pub(crate) struct Board {
    acts: BTreeMap<EntryId, (Moment, TaskEntry)>,
    carried: BTreeMap<EntryId, BTreeMap<Moment, Said>>,
    pub(crate) people: People,
    /// The last list from Plane. It is not in the log.
    plane: Option<SharedTasks>,
    /// A newer one, for which entries are still on their way.
    coming: Option<SharedTasks>,
}

/// The acts of one task, in order.
type Acts<'a> = Vec<(Moment, &'a TaskEntry, Fate)>;

fn id_at(at: Moment) -> EntryId {
    EntryId {
        author: at.1,
        sequence: at.2,
    }
}

/// The task that an act is about. `None` for a report about another act.
fn subject(id: EntryId, act: &TaskAct) -> Option<TaskId> {
    match act {
        TaskAct::New { .. } => Some(TaskId::New(id)),
        TaskAct::Edit { task, .. }
        | TaskAct::Give { task, .. }
        | TaskAct::Begin { task }
        | TaskAct::Finish { task, .. }
        | TaskAct::GiveBack { task, .. }
        | TaskAct::Accept { task }
        | TaskAct::Proof { task, .. }
        | TaskAct::Wait { task, .. }
        | TaskAct::Stop { task, .. }
        | TaskAct::Review { task, .. }
        | TaskAct::Move { task, .. }
        | TaskAct::Cancel { task, .. }
        | TaskAct::Unclear { task, .. }
        | TaskAct::PutAway { task, .. }
        | TaskAct::Allow { task, .. } => Some(task.clone()),
        TaskAct::Carried { .. } => None,
    }
}

/// As `subject`, to write another name for the same task.
fn subject_mut(act: &mut TaskAct) -> Option<&mut TaskId> {
    match act {
        TaskAct::Edit { task, .. }
        | TaskAct::Give { task, .. }
        | TaskAct::Begin { task }
        | TaskAct::Finish { task, .. }
        | TaskAct::GiveBack { task, .. }
        | TaskAct::Accept { task }
        | TaskAct::Proof { task, .. }
        | TaskAct::Wait { task, .. }
        | TaskAct::Stop { task, .. }
        | TaskAct::Review { task, .. }
        | TaskAct::Move { task, .. }
        | TaskAct::Cancel { task, .. }
        | TaskAct::Unclear { task, .. }
        | TaskAct::PutAway { task, .. }
        | TaskAct::Allow { task, .. } => Some(task),
        TaskAct::New { .. } | TaskAct::Carried { .. } => None,
    }
}

impl Board {
    /// Forgets what follows from the log, before it is read again.
    pub(crate) fn clear(&mut self) {
        self.acts.clear();
        self.carried.clear();
        self.people = People::default();
    }

    pub(crate) fn learn(&mut self, at: Moment, entry: TaskEntry) {
        match entry.act {
            TaskAct::Carried {
                entry,
                task,
                refused,
            } => {
                let said = self.carried.entry(entry).or_default();
                said.insert(at, (task, refused));
            }
            _ => {
                self.acts.insert(id_at(at), (at, entry));
            }
        }
    }

    /// Two machines may ask Plane for a while. If one of them wrote it, it is there.
    fn fate(&self, act: EntryId) -> Fate {
        match self.carried.get(&act) {
            None => Fate::Unsent,
            Some(said) if said.values().any(|(_, refused)| refused.is_none()) => Fate::Written,
            Some(_) => Fate::Refused,
        }
    }

    /// The one name for a task that has two: once Plane has it, that is its own.
    fn canonical(&self, task: &TaskId) -> TaskId {
        let TaskId::New(entry) = task else {
            return task.clone();
        };
        let said = self
            .carried
            .get(entry)
            .into_iter()
            .flat_map(BTreeMap::values);
        let mut named = said.filter_map(|(task, refused)| match refused {
            None => task.as_ref(),
            Some(_) => None,
        });
        named.next().unwrap_or(task).clone()
    }

    fn groups(&self) -> BTreeMap<TaskId, Acts<'_>> {
        let mut groups: BTreeMap<TaskId, Acts<'_>> = BTreeMap::new();
        for (id, (at, entry)) in &self.acts {
            if let Some(task) = subject(*id, &entry.act) {
                let group = groups.entry(self.canonical(&task)).or_default();
                group.push((*at, entry, self.fate(*id)));
            }
        }
        for acts in groups.values_mut() {
            acts.sort_unstable_by_key(|(at, ..)| *at);
        }
        groups
    }

    /// Whether the last list from Plane was made after an act was written there.
    fn is_covered(&self, act: EntryId, plane: &SharedTasks) -> bool {
        let said = self.carried.get(&act).into_iter().flatten();
        let mut written = said.filter(|(_, (_, refused))| refused.is_none());
        written.any(|(at, _)| {
            plane.seen.is_empty()
                || plane
                    .seen
                    .iter()
                    .any(|seen| seen.author == at.1 && at.2 <= seen.sequence)
        })
    }

    /// Entries that must stay, and for all others those that go together: a task
    /// of which only a part is left would look as if it was open.
    pub(crate) fn kept(&self, now: u64, is_old: impl Fn(EntryId) -> bool) -> Kept {
        let mut kept = Kept::default();
        for (task, acts) in self.groups() {
            let is_open = self.view(&task, &acts).is_some_and(|view| view.is_needed());
            let ids: Vec<_> = acts.iter().map(|(at, ..)| id_at(*at)).collect();
            let reports = ids.iter().filter_map(|id| self.carried.get(id));
            let reports = reports.flat_map(|said| said.keys().map(|at| id_at(*at)));
            let all: Vec<_> = ids.iter().copied().chain(reports).collect();
            let newest = acts.last().map_or(0, |(at, ..)| at.0.millis);
            let is_kept = newest.saturating_add(KEEP_MILLIS) > now;
            if is_open || is_kept || !all.iter().all(|id| is_old(*id)) {
                kept.needed.extend(all);
            } else {
                for id in &all {
                    kept.together.insert(*id, all.clone());
                }
            }
        }
        kept
    }

    /// A list can overtake the entries that it was made from. A task would then
    /// show up twice, or go back for a moment. So it waits for them.
    pub(crate) fn turn_over(&mut self, versions: &VersionVector) {
        let has_all = |list: &mut SharedTasks| {
            let mut seen = list.seen.iter();
            seen.all(|seen| versions.seen(seen.author) >= seen.sequence)
        };
        if let Some(list) = self.coming.take_if(has_all) {
            self.plane = Some(list);
        }
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        self.acts.remove(&id);
        self.carried.retain(|_, said| {
            said.retain(|at, _| id_at(*at) != id);
            !said.is_empty()
        });
    }
}

#[derive(Debug, Default)]
pub(crate) struct Kept {
    pub(crate) needed: BTreeSet<EntryId>,
    pub(crate) together: BTreeMap<EntryId, Vec<EntryId>>,
}

impl Engine {
    /// The list of the machine that asks Plane, on that one and on the others.
    /// `None` once the room is not connected any more.
    pub fn set_plane(&mut self, plane: Option<SharedTasks>) {
        if plane.is_none() {
            self.board.plane = None;
        }
        self.board.coming = plane;
        self.board.turn_over(&self.versions);
    }

    /// What the last list said about the connection. `None` without one.
    pub fn plane(&self) -> Option<&PlaneInfo> {
        let list = self.board.coming.as_ref().or(self.board.plane.as_ref());
        list.map(|list| &list.plane)
    }

    /// Whether anybody works with tasks.
    pub fn has_tasks(&self) -> bool {
        !self.task_projects().is_empty()
    }

    /// What has to be there before there can be tasks, in the order in which the
    /// Human sets it up. `None` if all of it is.
    pub fn no_tasks_because(&self, is_connected: bool) -> Option<Refused> {
        if !self.room_state().tasks {
            return Some(Refused::TasksOff);
        }
        if !is_connected && self.plane().is_none() {
            return Some(Refused::PlaneNotConnected);
        }
        (!self.has_tasks()).then_some(Refused::NoProject)
    }

    /// The projects that agents have here. None while tasks are off.
    fn task_projects(&self) -> Vec<ProjectRef> {
        match self.room_state().tasks {
            true => self.projects(),
            false => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
