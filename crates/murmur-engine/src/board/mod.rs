//! Tasks: what agents, the Human and murmur did to them.
//!
//! Plane is the truth about a task. The log keeps the acts, so that nothing is
//! lost while a machine or Plane is away. A task is what Plane said last, with
//! the acts on top that are not in it yet. Who works on it and reviews it is only
//! in the log.
//!
//! `state` folds the acts of one task, `may` says whether each counts, `people` knows who led when, `view` puts
//! tasks together for display, `checks` and `acts` write a new act, `telling` looks
//! after messages about tasks, `proposals` for what agents propose, `pace` after when agents write
//! and when they test, `spent` knows where the time of a task went, `story` tells Plane who did what, `free` is for projects without
//! checks, `gates` for the checks of one task, `in_plane` for what the Human changes there, `proof` for what a
//! reviewer has to say, `plan` and `planning` for goals and the order of tasks, `refusals` knows what Plane did not take, and `review` says what
//! follows as time goes by.

mod acts;
mod checks;
mod consent;
mod copy;
mod flow;
mod free;
mod gates;
mod in_plane;
mod may;
mod moved;
mod notes;
mod pace;
mod people;
mod plan;
mod planning;
mod proof;
mod proposals;
mod refusals;
mod review;
mod seats;
mod spent;
mod state;
mod story;
mod telling;
mod text;
mod view;

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::VersionVector;
use murmur_proto::{
    EntryId, PlaneInfo, ProjectRef, Refused, SharedTasks, TaskAct, TaskEntry, TaskId,
};

pub use self::{
    flow::{FlowRoom, LEAD_AWAY, flow, set_usual},
    in_plane::OrderInPlane,
    pace::{next_phase, pace_now},
    plan::Parts,
    proposals::Judging,
    refusals::Unmet,
    review::{AgentSeen, BACK_MILLIS, Due, Look, SILENT_MILLIS, Seen, due, may_review},
    seats::Seats,
    story::Story,
    telling::Telling,
    text::{task_text, text_mark},
};
use self::{people::People, state::Fate, view::KEEP_MILLIS};
use crate::{Engine, members::Moment};

/// What the machine that asks Plane said about an act: the task it made, and why
/// it wrote nothing.
type Said = (Option<TaskId>, Option<String>);

/// Far more than Plane lists at once.
const MOST_KEYS: usize = 4_000;
/// Of the key of a task, in bytes. Plane allows 12 characters before the number.
const MAX_KEY: usize = 64;

#[derive(Debug, Default)]
pub(crate) struct Board {
    acts: BTreeMap<EntryId, (Moment, TaskEntry)>,
    carried: BTreeMap<EntryId, BTreeMap<Moment, Said>>,
    pub(crate) people: People,
    proposals: proposals::Proposals,
    /// The last list from Plane. It is not in the log.
    plane: Option<SharedTasks>,
    /// A newer one, for which entries are still on their way.
    coming: Option<SharedTasks>,
    /// What Plane called tasks. It lists only open ones, and people go on naming those
    /// that are done.
    keys: BTreeMap<TaskId, String>,
    /// The same from the log, by the act that was brought to Plane then. It is still
    /// there after a restart, and on machines that were off.
    logged_keys: BTreeMap<EntryId, (Moment, String)>,
}

/// The acts of one task, in order.
type Acts<'a> = Vec<(Moment, &'a TaskEntry, Fate)>;

fn id_at(at: Moment) -> EntryId {
    EntryId {
        author: at.1,
        sequence: at.2,
    }
}

/// Whether it looks like the key of a task. People type it, and agents read it.
fn is_key(key: &str) -> bool {
    let is_plain = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    !key.is_empty() && key.len() <= MAX_KEY && key.chars().all(is_plain)
}

/// The task that an act is about.
fn subject(id: EntryId, act: &TaskAct) -> Option<TaskId> {
    match act {
        TaskAct::New { .. } => Some(TaskId::New(id)),
        act => act.task().cloned(),
    }
}

impl Board {
    /// Forgets what follows from the log, before it is read again.
    pub(crate) fn clear(&mut self) {
        self.acts.clear();
        self.carried.clear();
        self.logged_keys.clear();
        self.people = People::default();
        self.proposals = proposals::Proposals::default();
    }

    pub(crate) fn learn(&mut self, at: Moment, entry: TaskEntry) {
        let Some(entry) = self.proposals.learn(at, entry) else {
            return;
        };
        match entry.act {
            TaskAct::Carried {
                entry,
                task,
                refused,
                key,
            } => {
                let key = key.filter(|key| is_key(key));
                let before = self.logged_keys.get(&entry).map(|(at, _)| *at);
                if let Some(key) = key.filter(|_| before < Some(at)) {
                    self.logged_keys.insert(entry, (at, key));
                }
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

    /// What Plane calls the task of an act, as far as anybody here knows.
    fn known_key(&self, act: EntryId, task: Option<&TaskId>) -> Option<String> {
        let of_act = || {
            let (_, entry) = self.acts.get(&act)?;
            Some(self.canonical(&subject(act, &entry.act)?))
        };
        let task = task.cloned().or_else(of_act)?;
        self.keys.get(&task).cloned().or_else(|| {
            let groups = self.groups();
            self.logged_key(groups.get(&task)?).map(ToOwned::to_owned)
        })
    }

    fn logged_key(&self, acts: &Acts<'_>) -> Option<&str> {
        let known = acts
            .iter()
            .filter_map(|(at, ..)| self.logged_keys.get(&id_at(*at)));
        known.max_by_key(|(at, _)| *at).map(|(_, key)| key.as_str())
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
        let listed = self.listed();
        for (task, acts) in self.groups() {
            let view = self.view(&task, &acts, &listed);
            let is_open = view.is_some_and(|view| view.is_needed());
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
        self.keep_proposals(&mut kept, now, is_old);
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
            let named = list.tasks.iter();
            let named = named.filter_map(|task| Some((task.id.clone()?, task.info.key.clone())));
            self.keys.extend(named);
            if self.keys.len() > MOST_KEYS {
                let is_known = |id: &TaskId| {
                    self.acts
                        .values()
                        .any(|(_, entry)| entry.act.task() == Some(id))
                };
                self.keys.retain(|id, _| is_known(id));
            }
            self.plane = Some(list);
        }
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        self.proposals.forget(id);
        self.acts.remove(&id);
        self.logged_keys.remove(&id);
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
