//! Reading projects: often what changed, and once an hour everything. Plane does not
//! tell that a task was put into another module, nor that a label was deleted.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use murmur_plane::{Board, BoardError, Id, Lists, Module, PlaneError, Project, Role, WorkItem};
use murmur_proto::{EntryId, Failure};

use super::{
    desk::Desk,
    problem::PlaneProblem,
    shelf::{Reading, Shelf, trim},
};
use crate::{PlaneTiming, hub::now};

/// Each takes a request. Projects with more show no module for the rest.
const MODULES: usize = 20;

impl Shelf {
    /// How long until this project is to be looked at.
    pub(super) fn due(&self, now: Instant, pause: Duration, timing: &PlaneTiming) -> Duration {
        let after = |at: Option<Instant>, pause: Duration| {
            at.map_or(Duration::ZERO, |at| {
                (at + pause).saturating_duration_since(now)
            })
        };
        if self.reading.is_some() {
            return Duration::ZERO;
        }
        if self.trouble.is_some() {
            return after(self.looked, self.pause);
        }
        after(self.looked, pause).min(after(self.full, timing.full))
    }

    fn is_full_due(&self, timing: &PlaneTiming) -> bool {
        let is_old = self.full.is_none_or(|at| at.elapsed() >= timing.full);
        self.lists.is_none() || is_old
    }
}

fn plane_error(error: BoardError) -> Result<PlaneError, ()> {
    match error {
        BoardError::Plane(error) => Ok(error),
        // Reading never compares, and shelves are exactly what the board allows.
        BoardError::NotAllowed(_) | BoardError::Changed { .. } => Err(()),
    }
}

impl Desk {
    /// Looks at one project. Whether anything may be new.
    pub(super) fn look(&mut self, project: Id, seen: &[EntryId]) -> Result<bool, PlaneError> {
        match self.read(project, seen) {
            Ok(is_new) => {
                if let Some(shelf) = self.shelves.get_mut(&project) {
                    shelf.looked = Some(Instant::now());
                }
                Ok(is_new)
            }
            Err(error) => {
                if let Ok(error) = plane_error(error) {
                    self.explain(project, error)?;
                }
                Ok(true)
            }
        }
    }

    fn read(&mut self, project: Id, seen: &[EntryId]) -> Result<bool, BoardError> {
        let timing = self.timing;
        let given = self.given.iter().find(|given| given.id == project);
        let given = given.ok_or(BoardError::NotAllowed(project))?;
        let shelf = self.shelves.entry(project).or_default();
        if shelf.reading.is_none() && (shelf.trouble.is_some() || shelf.is_full_due(&timing)) {
            let about = self.board.about(project)?;
            if let Some(problem) = problem_of(&about, given.name.clone()) {
                self.set_trouble(project, Failure::from(&problem), timing.full);
                return Ok(true);
            }
            let lists = self.board.lists(&about, true)?;
            shelf.modules = modules(&self.board, project, &lists)?;
            shelf.lists = Some(lists);
            (shelf.is_short, shelf.listed) = (false, Some(Instant::now()));
            shelf.trouble = None;
            shelf.reading = Some(Reading {
                seen: seen.to_vec(),
                ..Reading::default()
            });
        }
        let Some(lists) = &shelf.lists else {
            return Ok(false);
        };
        let time = now();
        let keep = |item: &WorkItem| Shelf::is_kept(given, lists, item, time);
        if let Some(reading) = &mut shelf.reading {
            let changes = self.board.changes(project, &reading.watch)?;
            for id in &changes.gone {
                reading.items.remove(id);
            }
            for item in changes.items {
                match keep(&item) {
                    true => _ = reading.items.insert(item.id, item),
                    false => _ = reading.items.remove(&item.id),
                }
            }
            reading.watch = changes.watch;
            if changes.has_more {
                return Ok(false);
            }
            trim(given, lists, &mut reading.items);
            // Only a whole list replaces the last one.
            if let Some(done) = shelf.reading.take() {
                shelf.items = done.items;
                shelf.watch = done.watch;
                shelf.seen = done.seen;
                shelf.full = Some(Instant::now());
            }
            return Ok(true);
        }
        let changes = self.board.changes(project, &shelf.watch)?;
        let is_new = !changes.items.is_empty() || !changes.gone.is_empty();
        for id in &changes.gone {
            shelf.items.remove(id);
            shelf.modules.remove(id);
            shelf.orders.remove(id);
        }
        let mut is_strange = false;
        for item in changes.items {
            let has_state = |id| lists.states.iter().any(|state| state.id == id);
            let has_label = |id: &Id| lists.labels.iter().any(|label| label.id == *id);
            is_strange |= !item.state.is_none_or(has_state) || !item.labels.iter().all(has_label);
            match keep(&item) {
                true => _ = shelf.items.insert(item.id, item),
                false => _ = shelf.items.remove(&item.id),
            }
        }
        trim(given, lists, &mut shelf.items);
        shelf.watch = changes.watch;
        if !changes.has_more {
            shelf.seen = seen.to_vec();
        }
        // Somebody made a state or a label since the lists were read.
        if is_strange {
            shelf.full = None;
        }
        Ok(is_new)
    }
}

/// Why nobody can write there.
pub(super) fn problem_of(about: &Project, name: String) -> Option<PlaneProblem> {
    match (about.is_archived, about.is_member, about.role) {
        (true, ..) => Some(PlaneProblem::Archived(name)),
        (_, false, _) => Some(PlaneProblem::Out(name)),
        (.., Some(Role::Guest)) => Some(PlaneProblem::Guest(name)),
        _ => None,
    }
}

fn modules(board: &impl Board, project: Id, lists: &Lists) -> Result<BTreeMap<Id, Id>, BoardError> {
    let mut all = BTreeMap::new();
    // Each goal makes one, so those that are over come last.
    let is_over = |one: &&Module| matches!(one.status.as_str(), "completed" | "cancelled");
    let (over, open): (Vec<_>, Vec<_>) = lists.modules.iter().partition(is_over);
    for module in open.into_iter().chain(over).take(MODULES) {
        for item in board.module_items(project, module.id)? {
            all.insert(item, module.id);
        }
    }
    Ok(all)
}
