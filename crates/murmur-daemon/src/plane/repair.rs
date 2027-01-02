//! Keeps the labels of agents in Plane as the log has them.

use std::time::{Duration, Instant};

use murmur_plane::PlaneError;

use super::{
    desk::Desk,
    labels,
    news::{Happened, News},
    orders::Orders,
    shelf::{self, task_id},
};

const REPAIRS: u32 = 3;
/// Another machine gave the task just now, and its entry is on the way.
const ON_THE_WAY: Duration = Duration::from_secs(2 * 60);

/// The same with one account. Then it is mostly the Human who set it, and who waits.
const SOON: Duration = Duration::from_secs(30);

impl Desk {
    fn on_the_way(&self, orders: &Orders) -> Duration {
        match self.known.is_one() {
            false => ON_THE_WAY,
            // Nobody else writes, so it was the Human.
            true if orders.others.is_empty() => Duration::ZERO,
            true => SOON,
        }
    }

    /// Puts one label right, if one is wrong: whoever works on a task by the log has
    /// theirs there, and nobody else. One that somebody set is a wish, and is only
    /// taken away once that is stored: it is nowhere else.
    pub(super) fn repair_next(&mut self, orders: &Orders) -> Result<bool, PlaneError> {
        let Some(workers) = &orders.workers else {
            return Ok(false);
        };
        let names = labels::names(workers.values());
        let now = Instant::now();
        let hour = Duration::from_secs(60 * 60);
        self.repairs
            .retain(|_, (since, _)| now.duration_since(*since) < hour);
        let mut wrong = None;
        for given in &self.given {
            let Some(shelf) = self.shelves.get(&given.id).filter(|one| one.is_ready()) else {
                continue;
            };
            let Some(lists) = &shelf.lists else { continue };
            for item in shelf.items.values() {
                let id = task_id(given.id, item.id);
                let has: Vec<_> = labels::of_agents(lists, item).collect();
                let wanted = workers.get(&id).and_then(|agent| names.get(agent));
                let is_right = match (wanted, has.as_slice()) {
                    (None, []) => true,
                    (Some(wanted), [one]) => one.name == *wanted,
                    _ => false,
                };
                // A task that ended keeps what it had. Nobody works on it.
                let is_open = shelf::state_of(given, lists, item).is_open();
                let tried = self.repairs.get(&id).map_or(0, |(_, count)| *count);
                if is_right || !is_open || tried >= REPAIRS {
                    continue;
                }
                let by_us = item.updated_by.is_some() && item.updated_by == self.known.account;
                if by_us && self.mine.get(&item.id) != Some(&item.updated.micros()) {
                    let since = *self.strange.entry(item.id).or_insert(now);
                    if now.duration_since(since) < self.on_the_way(orders) {
                        continue;
                    }
                }
                let asked = has.iter().filter(|one| Some(&one.name) != wanted);
                let asked: Vec<_> = asked.filter_map(|one| labels::wish(one)).collect();
                if !asked.is_empty() && self.kept.get(&id) != Some(&asked) {
                    if self.wishes.iter().any(|wish| wish.task == id) {
                        continue;
                    }
                    self.wishes.push(News {
                        task: id,
                        key: format!("{}-{}", given.key, item.number),
                        what: asked.into_iter().map(Happened::Wish).collect(),
                    });
                    return Ok(true);
                }
                wrong = Some((given.id, item.id, id, wanted.cloned()));
                break;
            }
        }
        let Some((project, item, id, wanted)) = wrong else {
            return Ok(false);
        };
        self.repairs.entry(id.clone()).or_insert((now, 0)).1 += 1;
        self.set_label(project, item, wanted.as_deref())?;
        // Whoever sets the same one again wishes it again.
        self.kept.remove(&id);
        Ok(true)
    }

    /// Says that wishes are stored, so that their labels can go.
    pub(super) fn keep(&mut self, wishes: &[News]) {
        for wish in wishes {
            let agents = wish.what.iter().filter_map(|happened| match happened {
                Happened::Wish(agent) => Some(agent.clone()),
                _ => None,
            });
            self.kept.insert(wish.task.clone(), agents.collect());
        }
    }
}
