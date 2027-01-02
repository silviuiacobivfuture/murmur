//! The work of a machine that only writes. It reads no more than that needs: what the
//! states and labels of a project are, and the one task that it changes.

use std::time::{Duration, Instant};

use murmur_plane::{Board, BoardError, Id, PlaneError};
use murmur_proto::Failure;

use super::{
    desk::{Desk, Step},
    orders::Orders,
    read::problem_of,
    shelf::Shelf,
};

/// Somebody may have added a state since.
const LISTS: Duration = Duration::from_secs(10 * 60);

impl Desk {
    pub(super) fn only_write(&mut self, orders: &Orders) -> Result<Step, PlaneError> {
        for shelf in self.shelves.values_mut() {
            // Nobody keeps this in step here, and whoever reads again begins anew.
            *shelf = Shelf {
                lists: shelf.lists.take().filter(|_| !orders.at_once),
                listed: shelf.listed,
                trouble: shelf.trouble.take().filter(|_| !orders.at_once),
                pause: shelf.pause,
                looked: shelf.looked,
                ..Shelf::default()
            };
        }
        if let Some(project) = self.unlisted(orders) {
            self.list(project)?;
            return Ok(Step {
                heard: true,
                ..Step::default()
            });
        }
        if let Some(done) = self.carry_next(orders)? {
            return Ok(Step {
                done: Some(done),
                heard: true,
                ..Step::default()
            });
        }
        Ok(Step {
            next: orders.pause,
            ..Step::default()
        })
    }

    /// The first project that something is to be written to, and that is not known.
    fn unlisted(&self, orders: &Orders) -> Option<Id> {
        let acts = orders.acts.iter().enumerate();
        let mine = acts.filter(|(index, (id, _))| orders.is_mine(*id) && !orders.waits(*index));
        let mut projects = mine.filter_map(|(_, (_, entry))| self.place(&entry.act)?.ok());
        projects.find(|project| {
            self.shelves.get(project).is_some_and(|shelf| {
                if shelf.trouble.is_some() {
                    return shelf.looked.is_none_or(|at| at.elapsed() >= shelf.pause);
                }
                let is_old = shelf.listed.is_none_or(|at| at.elapsed() >= LISTS);
                shelf.lists.is_none() || is_old
            })
        })
    }

    fn list(&mut self, project: Id) -> Result<(), PlaneError> {
        match self.try_list(project) {
            Err(BoardError::Plane(error)) => self.explain(project, error),
            // Only projects of the room are on a shelf.
            Ok(()) | Err(BoardError::NotAllowed(_) | BoardError::Changed { .. }) => Ok(()),
        }
    }

    fn try_list(&mut self, project: Id) -> Result<(), BoardError> {
        let about = self.board.about(project)?;
        let given = self.given.iter().find(|given| given.id == project);
        let name = given.map_or_else(String::new, |given| given.name.clone());
        if let Some(problem) = problem_of(&about, name) {
            self.set_trouble(project, Failure::from(&problem), self.timing.full);
            return Ok(());
        }
        let lists = self.board.lists(project)?;
        if let Some(shelf) = self.shelves.get_mut(&project) {
            shelf.lists = Some(lists);
            shelf.listed = Some(Instant::now());
            shelf.trouble = None;
        }
        Ok(())
    }
}
