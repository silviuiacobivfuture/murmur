//! What the Human changes in Plane, and what the list of tasks alone cannot say.

use murmur_proto::{Author, TaskAct, TaskId};

use crate::{Engine, EngineError};

/// What changed in Plane about the order of one task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderInPlane {
    pub task: TaskId,
    /// All that it is blocked by there now.
    pub first: Vec<TaskId>,
    /// Those that it was blocked by at the last look, and is not any more.
    pub gone: Vec<TaskId>,
}

impl Engine {
    /// Takes over an order that somebody made or took back in Plane. One that the lead took
    /// back here stays in Plane, since murmur deletes nothing there. So only what murmur
    /// never knew is new.
    pub fn ordered_in_plane(&mut self, one: &OrderInPlane, now: u64) -> Result<(), EngineError> {
        let task = self.board.canonical(&one.task);
        let views = self.board.views();
        let Some(view) = views.iter().find(|view| view.id == task) else {
            return Ok(());
        };
        if !view.state.is_open() || view.fold.plan.is_goal || self.rules_of(view).is_off() {
            return Ok(());
        }
        let known = |id: &TaskId| self.board.canonical(id);
        let plan = &view.fold.plan;
        let ever: Vec<_> = plan.ever.iter().map(known).collect();
        let before: Vec<_> = plan.after.iter().map(known).collect();
        let gone: Vec<_> = one.gone.iter().map(known).collect();
        let mut after = before.clone();
        after.retain(|id| !gone.contains(id));
        // Only open tasks of this room hold anything back.
        let is_here = |id: &TaskId| {
            let found = views.iter().find(|view| view.id == *id);
            found.is_some_and(|view| view.state.is_open() && !view.fold.plan.is_goal)
        };
        let new = one.first.iter().map(known);
        after.extend(new.filter(|id| !ever.contains(id) && is_here(id)));
        if after == before {
            return Ok(());
        }
        let act = TaskAct::Plan {
            task,
            goal: false,
            part_of: None,
            after: Some(after),
            asks: Vec::new(),
            note: String::new(),
        };
        match self.act_alone(Author::Human, act, Vec::new(), now) {
            // A circle, or more than fit. Then the order here stays.
            Ok(_) | Err(EngineError::Refused(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }
}
