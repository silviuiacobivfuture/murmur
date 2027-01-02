//! The work of a machine that only writes. It reads no more than that needs: what the
//! states and labels of a project are, and the one task that it changes.

use std::time::{Duration, Instant};

use murmur_plane::{Board, BoardError, Id, PlaneError, WorkItem};
use murmur_proto::{Failure, TaskAct};

use super::{
    desk::{Desk, Step},
    orders::Orders,
    read::problem_of,
    shelf::{Shelf, task_id},
};

/// Somebody may have added a state since.
const LISTS: Duration = Duration::from_secs(10 * 60);

/// Whether an act can need the modules or the sizes of a project.
fn needs_all(act: &TaskAct) -> bool {
    !matches!(
        act,
        TaskAct::Begin { .. }
            | TaskAct::Finish { .. }
            | TaskAct::GiveBack { .. }
            | TaskAct::Accept { .. }
            | TaskAct::Proof { .. }
            | TaskAct::Stop { .. }
            | TaskAct::Wait { .. }
            | TaskAct::Written { .. }
            | TaskAct::Ran { .. }
            | TaskAct::Comment { .. }
    )
}

impl Desk {
    pub(super) fn only_write(&mut self, orders: &Orders) -> Result<Step, PlaneError> {
        for shelf in self.shelves.values_mut() {
            // Nobody keeps this in step here, and whoever reads again begins anew.
            *shelf = Shelf {
                lists: shelf.lists.take().filter(|_| !orders.at_once),
                is_short: shelf.is_short,
                listed: shelf.listed,
                trouble: shelf.trouble.take().filter(|_| !orders.at_once),
                pause: shelf.pause,
                looked: shelf.looked,
                ..Shelf::default()
            };
        }
        if let Some((project, all)) = self.unlisted(orders) {
            self.list(project, all)?;
            return Ok(Step {
                heard: true,
                ..Step::default()
            });
        }
        if let Some(done) = self.carry_next(orders)? {
            return Ok(Step {
                done: Some(done),
                heard: true,
                is_new: self.saw_other_text(orders),
                ..Step::default()
            });
        }
        Ok(Step {
            next: orders.pause,
            ..Step::default()
        })
    }

    /// Whether somebody wrote the text of a task anew that this machine wrote to. An agent
    /// must not go on for long with it, so the machine that reads is told at once.
    fn saw_other_text(&self, orders: &Orders) -> bool {
        self.shelves.iter().any(|(project, shelf)| {
            shelf.items.values().any(|item| {
                let texts = orders.texts.get(&task_id(*project, item.id));
                texts.is_some_and(|texts| self.is_by_others(item, texts))
            })
        })
    }

    /// The first project that something is to be written to, and that is not known, and
    /// whether that needs all of its lists. A machine that only writes may send few
    /// requests, and most steps of a worker need no more than the states.
    fn unlisted(&self, orders: &Orders) -> Option<(Id, bool)> {
        let acts = orders.acts.iter().enumerate();
        let mine = acts.filter(|(index, (id, _))| orders.is_mine(*id) && !orders.waits(*index));
        let mut projects = mine.filter_map(|(_, (_, entry))| {
            let project = self.place(&entry.act)?.ok()?;
            Some((project, needs_all(&entry.act)))
        });
        projects.find(|(project, all)| {
            self.shelves.get(project).is_some_and(|shelf| {
                if shelf.trouble.is_some() {
                    return shelf.looked.is_none_or(|at| at.elapsed() >= shelf.pause);
                }
                let is_old = shelf.listed.is_none_or(|at| at.elapsed() >= LISTS);
                shelf.lists.is_none() || is_old || *all && shelf.is_short
            })
        })
    }

    fn list(&mut self, project: Id, all: bool) -> Result<(), PlaneError> {
        match self.try_list(project, all) {
            Err(BoardError::Plane(error)) => self.explain(project, error),
            // Only projects of the room are on a shelf.
            Ok(()) | Err(BoardError::NotAllowed(_) | BoardError::Changed { .. }) => Ok(()),
        }
    }

    fn try_list(&mut self, project: Id, all: bool) -> Result<(), BoardError> {
        let about = self.board.about(project)?;
        let given = self.given.iter().find(|given| given.id == project);
        let name = given.map_or_else(String::new, |given| given.name.clone());
        if let Some(problem) = problem_of(&about, name) {
            self.set_trouble(project, Failure::from(&problem), self.timing.full);
            return Ok(());
        }
        let lists = self.board.lists(&about, all)?;
        if let Some(shelf) = self.shelves.get_mut(&project) {
            shelf.lists = Some(lists);
            shelf.is_short = !all;
            shelf.listed = Some(Instant::now());
            shelf.trouble = None;
        }
        Ok(())
    }

    /// Reads the states and labels again if the work item has one that is not known: another
    /// own machine made it a moment ago, and without it a task in review looks as if in work.
    pub(super) fn knows_marks(&mut self, project: Id, item: &WorkItem) -> Result<(), BoardError> {
        let shelf = self.shelves.get_mut(&project);
        let Some(lists) = shelf.and_then(|shelf| shelf.lists.as_mut()) else {
            return Ok(());
        };
        let has_state = |id| lists.states.iter().any(|state| state.id == id);
        let has_label = |id: &Id| lists.labels.iter().any(|label| label.id == *id);
        if item.state.is_none_or(has_state) && item.labels.iter().all(has_label) {
            return Ok(());
        }
        let now = self.board.lists(&self.board.about(project)?, false)?;
        (lists.states, lists.labels) = (now.states, now.labels);
        Ok(())
    }
}
