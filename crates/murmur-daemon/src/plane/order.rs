//! The order of tasks in Plane: which one is blocked by which. Plane tells it only with a
//! request for each task, so the one that reads asks slowly, and only about tasks that
//! changed and that nobody began.

use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

use murmur_engine::OrderInPlane;
use murmur_plane::{Board, Id, Moment, PlaneError, RelationKind, WorkItem};
use murmur_proto::{TaskId, TaskState};

use super::{
    change::softly,
    desk::Desk,
    labels,
    shelf::{Shelf, state_of, task_id},
    write::Stop,
};

/// What a work item is blocked by.
#[derive(Debug, Clone)]
pub(super) struct Order {
    /// The change up to which this is known.
    at: Moment,
    first: BTreeSet<Id>,
}

/// What this machine knows of the order.
#[derive(Debug)]
pub(super) struct Orderly {
    asked: Instant,
    /// For the log.
    pub(super) news: Vec<OrderInPlane>,
    /// What this machine said about a task, and then the one before it, until it knows
    /// the order from Plane.
    said: BTreeSet<(Id, Id)>,
}

impl Default for Orderly {
    fn default() -> Self {
        Self {
            asked: Instant::now(),
            news: Vec::new(),
            said: BTreeSet::new(),
        }
    }
}

impl Desk {
    /// Says in Plane what comes before a task, as far as it is not there. What was taken
    /// back stays, since murmur deletes nothing.
    pub(super) fn comes_after(
        &mut self,
        project: Id,
        item: Id,
        first: &[TaskId],
    ) -> Result<(), Stop> {
        let here = |id: &TaskId| match id {
            TaskId::Plane { project: at, .. } => at.0 == project.to_string(),
            TaskId::New(_) => true,
        };
        let first = first.iter().filter(|id| here(id));
        let first: BTreeSet<_> = first.filter_map(|id| self.item_of(id)).collect();
        let shelf = self.shelves.get(&project);
        let known = shelf.and_then(|shelf| shelf.orders.get(&item));
        let is_there = |id: &Id| match known {
            Some(one) => one.first.contains(id),
            None => self.orderly.said.contains(&(item, *id)),
        };
        let is_new = |id: &&Id| **id != item && !is_there(id);
        let new: Vec<_> = first.iter().filter(is_new).copied().collect();
        if new.is_empty() || softly(self.board.comes_after(project, item, &new))?.is_none() {
            return Ok(());
        }
        let shelf = self.shelves.get_mut(&project);
        match shelf.and_then(|shelf| shelf.orders.get_mut(&item)) {
            Some(known) => known.first.extend(new),
            None => self
                .orderly
                .said
                .extend(new.into_iter().map(|id| (item, id))),
        }
        Ok(())
    }

    /// How long until the next question about the order. `None` if there is none.
    pub(super) fn order_due(&self) -> Option<Duration> {
        self.unordered()?;
        let pause = self.timing.order;
        Some(pause.saturating_sub(self.orderly.asked.elapsed()))
    }

    /// The task that nobody began, whose order is not known since its last change.
    fn unordered(&self) -> Option<(Id, Id, Moment)> {
        let mut all: Vec<_> = Vec::new();
        for given in &self.given {
            let Some(shelf) = self.shelves.get(&given.id).filter(|one| one.is_ready()) else {
                continue;
            };
            let Some(lists) = &shelf.lists else { continue };
            let goal = labels::find(lists, labels::GOAL);
            let is_open = |item: &&WorkItem| !goal.is_some_and(|id| item.labels.contains(&id));
            for item in shelf.items.values().filter(is_open) {
                let state = state_of(given, lists, item);
                let rank = match state {
                    TaskState::ToDo => 0,
                    TaskState::Later => 1,
                    _ => continue,
                };
                if !self.is_ordered(shelf, item) {
                    all.push((rank, item.updated, given.id, item.id));
                }
            }
        }
        // The newest first: somebody just changed it.
        all.sort_by_key(|(rank, at, ..)| (*rank, std::cmp::Reverse(*at)));
        let (_, at, project, item) = *all.first()?;
        Some((project, item, at))
    }

    /// A change by murmur itself is known without a question.
    fn is_ordered(&self, shelf: &Shelf, item: &WorkItem) -> bool {
        let is_mine = self.mine.get(&item.id) == Some(&item.updated.micros());
        let known = shelf.orders.get(&item.id);
        known.is_some_and(|known| known.at == item.updated || is_mine)
    }

    /// Asks about one task. Whether something was asked.
    pub(super) fn order_next(&mut self) -> Result<bool, PlaneError> {
        let Some((project, item, at)) = self.unordered() else {
            return Ok(false);
        };
        if self.order_due().is_none_or(|wait| !wait.is_zero()) {
            return Ok(false);
        }
        self.orderly.asked = Instant::now();
        let found = softly(self.board.relations(project, item))?;
        let Some(shelf) = self.shelves.get_mut(&project) else {
            return Ok(true);
        };
        let found = found.unwrap_or_default();
        let of = |kind: RelationKind| {
            let of = found.iter().filter(move |one| one.kind == kind);
            let here = of.filter(|one| one.project == project);
            here.map(|one| one.item).collect::<BTreeSet<_>>()
        };
        let (first, next) = (of(RelationKind::BlockedBy), of(RelationKind::Blocking));
        let ids = |all: &BTreeSet<Id>| all.iter().map(|id| task_id(project, *id)).collect();
        let order = Order { at, first };
        let before = shelf.orders.insert(item, order.clone());
        self.orderly.said.retain(|(of, _)| *of != item);
        let before = before.map(|one| one.first).unwrap_or_default();
        let gone: BTreeSet<_> = before.difference(&order.first).copied().collect();
        if !order.first.is_empty() || !gone.is_empty() {
            self.orderly.news.push(OrderInPlane {
                task: task_id(project, item),
                first: ids(&order.first),
                gone: ids(&gone),
            });
        }
        // Somebody can also say it from the other side, and then only this one changed.
        for (other, known) in &mut shelf.orders {
            let (is_first, was_first) = (next.contains(other), known.first.contains(&item));
            if *other == item || is_first == was_first {
                continue;
            }
            let gone = match is_first {
                true => {
                    known.first.insert(item);
                    Vec::new()
                }
                false => {
                    known.first.remove(&item);
                    vec![task_id(project, item)]
                }
            };
            self.orderly.news.push(OrderInPlane {
                task: task_id(project, *other),
                first: ids(&known.first),
                gone,
            });
        }
        Ok(true)
    }
}
