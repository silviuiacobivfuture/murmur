//! The checks that the Human turned on or off for one task, or let pass once.

use std::collections::BTreeMap;

use murmur_proto::{Author, Check, Gate, GateSet, Refused, TaskAct, TaskId, TaskState};

use super::view::View;
use crate::{Engine, EngineError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Gates(BTreeMap<Check, GateSet>);

impl Gates {
    /// `to` is the state of the task after the act. A goal holds them for its tasks until it
    /// is closed.
    pub(super) fn take(&mut self, act: &TaskAct, to: TaskState, is_goal: bool) {
        match act {
            TaskAct::Gate {
                check,
                set: Some(set),
                ..
            } => _ = self.0.insert(*check, *set),
            TaskAct::Gate { check, .. } => _ = self.0.remove(check),
            _ => {}
        }
        self.0
            .retain(|check, set| *set != GateSet::Once || !is_past(*check, to, is_goal));
    }

    pub(super) fn all(&self) -> Vec<Gate> {
        let all = self.0.iter();
        all.map(|(check, set)| Gate {
            check: *check,
            set: *set,
        })
        .collect()
    }
}

fn is_past(check: Check, state: TaskState, is_goal: bool) -> bool {
    match is_goal {
        true => !state.is_open(),
        false => check.is_past(state),
    }
}

impl Engine {
    /// Whether saying this about a check of a task changes anything.
    pub(super) fn check_gate(
        &self,
        view: &View<'_>,
        check: Check,
        set: Option<GateSet>,
    ) -> Result<(), Refused> {
        let no = |why: String| Err(Refused::Gate(why));
        if self.rules_of(view).is_off() {
            return no("murmur checks nothing in its project".into());
        }
        if set.is_some() && is_past(check, view.state, view.fold.plan.is_goal) {
            return no(format!("{} is past it already", view.key()));
        }
        Ok(())
    }

    /// The same for all of these tasks, or for none.
    pub fn set_gates(
        &mut self,
        by: &Author,
        tasks: Vec<TaskId>,
        (check, set): (Check, Option<GateSet>),
        now: u64,
    ) -> Result<(), EngineError> {
        self.transact(now, |engine| {
            for task in tasks {
                let act = TaskAct::Gate { task, check, set };
                engine.act(by.clone(), act, None, true, now)?;
            }
            Ok(())
        })
    }

    /// A task that comes to a goal later has the checks of that goal too. The Human said
    /// so for the goal, whoever planned the task.
    pub(super) fn gates_from_goal(
        &mut self,
        task: &TaskId,
        goal: &TaskId,
        now: u64,
    ) -> Result<(), EngineError> {
        let goal = self.board.canonical(goal);
        let gates = {
            let views = self.board.views();
            let found = views.iter().find(|view| view.id == goal);
            found.map_or_else(Vec::new, |view| view.fold.gates.all())
        };
        for Gate { check, set } in gates {
            let act = TaskAct::Gate {
                task: task.clone(),
                check,
                set: Some(set),
            };
            match self.act_alone(Author::Human, act, Vec::new(), now) {
                // It is past this check.
                Ok(_) | Err(EngineError::Refused(Refused::Gate(_))) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}
