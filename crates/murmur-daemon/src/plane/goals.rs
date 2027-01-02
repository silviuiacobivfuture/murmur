//! A goal is a module in Plane, with all its tasks in it. The machine that reads keeps that
//! so, whoever made the goal. What somebody put into another module stays there, and nothing
//! is ever deleted.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

use murmur_plane::{Board, External, Id, Lists, Module, NewModule, PlaneError, WorkItem};
use murmur_proto::TaskState;

use super::{change::softly, desk::Desk, labels, port::Given, shelf::state_of};

/// Plane said no. Somebody may have changed something in the meantime.
const AGAIN: Duration = Duration::from_secs(60 * 60);
/// Plane takes at most 100 at once.
const TOGETHER: usize = 100;

/// What this machine did for goals.
#[derive(Debug, Default)]
pub(super) struct Goals {
    /// Tasks that are in the module of their goal, or were. Whoever took one out wanted that.
    placed: BTreeSet<Id>,
    /// The state of each goal when its module was looked at.
    states: BTreeMap<Id, TaskState>,
    refused: BTreeMap<Id, Instant>,
}

/// The next thing to do for a goal.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Make(NewModule),
    Put(Id, Vec<Id>),
    Status(Id, &'static str),
}

fn external(goal: Id) -> External {
    External {
        source: "murmur".into(),
        id: format!("goal {goal}"),
    }
}

fn status_of(state: TaskState) -> &'static str {
    match state {
        TaskState::Later | TaskState::ToDo => Module::PLANNED,
        TaskState::InWork | TaskState::Review => Module::IN_PROGRESS,
        TaskState::Done => Module::COMPLETED,
        TaskState::Cancelled => Module::CANCELLED,
    }
}

/// Which status the module of a goal gets now. `before` is the state of the goal at the last
/// look. What the Human set stays until the goal goes on.
fn next_status(now: &str, state: TaskState, before: Option<TaskState>) -> Option<&'static str> {
    let wanted = status_of(state);
    let is_closed = |status: &str| matches!(status, Module::COMPLETED | Module::CANCELLED);
    let is_moved = before.is_some_and(|before| status_of(before) != wanted);
    let is_early = matches!(now, "backlog" | Module::PLANNED);
    let fits = match state.is_open() {
        false => !is_closed(now) || is_moved,
        true if wanted == Module::IN_PROGRESS => is_early || is_moved && is_closed(now),
        true => is_moved && is_closed(now),
    };
    (fits && now != wanted).then_some(wanted)
}

impl Desk {
    /// Does one thing for a goal. Whether there was something.
    pub(super) fn goals_next(&mut self) -> Result<bool, PlaneError> {
        self.goals.refused.retain(|_, at| at.elapsed() < AGAIN);
        let given = self.given.clone();
        let next = given.iter().find_map(|given| self.step_for(given));
        let Some((project, goal, step)) = next else {
            return Ok(false);
        };
        let is_done = match &step {
            Step::Make(new) => {
                let made = softly(self.board.module(project, new))?;
                let lists = self.shelves.get_mut(&project);
                let lists = lists.and_then(|shelf| shelf.lists.as_mut());
                made.zip(lists).is_some_and(|(made, lists)| {
                    lists.modules.retain(|one| one.id != made.value.id);
                    // It can be there by its name only. It is the goal's all the same.
                    lists.modules.push(Module {
                        external: Some(external(goal)),
                        ..made.value
                    });
                    true
                })
            }
            Step::Put(module, items) => {
                let done = softly(self.board.add_to_module(project, *module, items))?;
                if done.is_some() {
                    self.goals.placed.extend(items);
                    self.put(project, *module, items);
                }
                done.is_some()
            }
            Step::Status(module, status) => {
                let done = softly(self.board.set_module_status(project, *module, status))?;
                let lists = self.shelves.get_mut(&project);
                let lists = lists.and_then(|shelf| shelf.lists.as_mut());
                let all = lists.into_iter().flat_map(|lists| &mut lists.modules);
                for one in all.filter(|one| done.is_some() && one.id == *module) {
                    (*status).clone_into(&mut one.status);
                }
                done.is_some()
            }
        };
        if !is_done {
            self.goals.refused.insert(goal, Instant::now());
        }
        Ok(true)
    }

    /// Notes that these are in a module now. murmur did that, so it is no news.
    pub(super) fn put(&mut self, project: Id, module: Id, items: &[Id]) {
        for item in items {
            let Some(shelf) = self.shelves.get_mut(&project) else {
                return;
            };
            shelf.modules.insert(*item, module);
            if let Some(item) = shelf.items.get(item).cloned() {
                self.wrote(project, item);
            }
        }
    }

    fn step_for(&mut self, given: &Given) -> Option<(Id, Id, Step)> {
        let shelf = self.shelves.get(&given.id).filter(|one| one.is_ready())?;
        let lists = shelf.lists.as_ref().filter(|lists| lists.has_modules)?;
        let label = labels::find(lists, labels::GOAL)?;
        let is_goal = |item: &&WorkItem| item.labels.contains(&label);
        for goal in shelf.items.values().filter(is_goal) {
            if self.goals.refused.contains_key(&goal.id) {
                continue;
            }
            let state = state_of(given, lists, goal);
            let inside = shelf.modules.get(&goal.id);
            let Some(module) = module_of(lists, goal, inside) else {
                // What ended before murmur knew modules needs none.
                if !state.is_open() {
                    continue;
                }
                let new = NewModule {
                    name: goal.title.clone(),
                    status: status_of(state),
                    target: goal.target,
                    external: external(goal.id),
                };
                return Some((given.id, goal.id, Step::Make(new)));
            };
            let is_new = |item: &&WorkItem| {
                !shelf.modules.contains_key(&item.id) && !self.goals.placed.contains(&item.id)
            };
            let all = shelf.items.values();
            let its = all.filter(|one| one.id == goal.id || one.parent == Some(goal.id));
            let its = its.filter(|_| state.is_open()).filter(is_new);
            let its: Vec<_> = its.map(|one| one.id).take(TOGETHER).collect();
            if !its.is_empty() {
                return Some((given.id, goal.id, Step::Put(module.id, its)));
            }
            // A module of the Human can have more in it than this goal.
            let is_own =
                module.external == Some(external(goal.id)) || module.name.trim() == goal.title;
            let before = self.goals.states.insert(goal.id, state);
            let status = next_status(&module.status, state, before).filter(|_| is_own);
            if let Some(status) = status {
                return Some((given.id, goal.id, Step::Status(module.id, status)));
            }
        }
        None
    }
}

/// The one that the goal is in, or the one that was made for it.
fn module_of<'a>(lists: &'a Lists, goal: &WorkItem, inside: Option<&Id>) -> Option<&'a Module> {
    let by = |is_it: &dyn Fn(&Module) -> bool| lists.modules.iter().find(|one| is_it(one));
    by(&|one| Some(&one.id) == inside)
        .or_else(|| by(&|one| one.external == Some(external(goal.id))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use TaskState::{Cancelled, Done, InWork, Review, ToDo};

    #[test]
    fn a_module_goes_with_its_goal_and_what_the_human_set_stays() {
        let next = |now: &'static str, state, before| next_status(now, state, before);
        assert_eq!(next("planned", ToDo, None), None);
        assert_eq!(next("planned", InWork, Some(ToDo)), Some("in-progress"));
        assert_eq!(next("in-progress", Review, Some(InWork)), None);
        assert_eq!(next("in-progress", Done, Some(Review)), Some("completed"));
        assert_eq!(next("in-progress", Cancelled, None), Some("cancelled"));
        // It was opened again.
        assert_eq!(next("completed", ToDo, Some(Done)), Some("planned"));
        assert_eq!(next("completed", InWork, Some(Done)), Some("in-progress"));
        // The Human set these.
        assert_eq!(next("paused", InWork, Some(InWork)), None);
        assert_eq!(next("completed", InWork, None), None);
        assert_eq!(next("completed", InWork, Some(InWork)), None);
        assert_eq!(next("cancelled", Done, None), None);
    }
}
