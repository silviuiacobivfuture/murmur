//! Several tasks for one result: goals, the order of tasks, and what has to be there
//! before somebody begins one. All of it follows from the log, so every machine sees the
//! same.

use std::collections::BTreeSet;

use murmur_core::Address;
use murmur_proto::{
    AgentRef, Check, Delivery, EntryId, Event, FlowRules, Held, Mark, Risk, TaskAct, TaskAnswer,
    TaskId, TaskPlace, TaskState,
};

use super::{state::Fold, view::View};
use crate::Engine;

/// What a task says about its place, besides its text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Plan {
    pub(super) is_goal: bool,
    pub(super) part_of: Option<TaskId>,
    pub(super) after: Vec<TaskId>,
    /// All that ever came before it. An order that somebody took back stays in Plane.
    pub(super) ever: BTreeSet<TaskId>,
    pub(super) risk: Option<Risk>,
    /// Entries of questions to the Human.
    pub(super) asks: BTreeSet<EntryId>,
}

impl Plan {
    /// Takes over what an act says about it.
    pub(super) fn take(&mut self, act: &TaskAct) {
        match act {
            TaskAct::Plan {
                goal,
                part_of,
                after,
                asks,
                ..
            } => {
                self.is_goal |= *goal;
                if part_of.is_some() {
                    self.part_of.clone_from(part_of);
                }
                if let Some(after) = after {
                    self.after.clone_from(after);
                    self.ever.extend(after.iter().cloned());
                }
                self.asks.extend(asks);
            }
            TaskAct::Risk { risk, .. } => self.risk = Some(*risk),
            _ => {}
        }
    }

    /// Whether somebody says that nothing can go wrong, after it was said that
    /// something can.
    pub(super) fn is_lowered_by(&self, risk: Risk) -> bool {
        self.risk.is_some_and(Risk::is_risky) && !risk.is_risky()
    }
}

/// What the tasks of a goal say about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parts {
    /// The state that it has to go to now.
    pub follow: Option<TaskState>,
    /// Who worked on one of them, and so cannot review the whole.
    pub worked: Vec<Address>,
}

impl Engine {
    fn is_part(&self, view: &View<'_>, goal: &View<'_>) -> bool {
        if view.fold.plan.is_goal {
            return false;
        }
        match &view.fold.plan.part_of {
            Some(own) => self.board.canonical(own) == goal.id,
            // Somebody put it below the goal in Plane.
            None => {
                let above = view.plane.and_then(|task| task.info.place.part_of.as_ref());
                above.is_some() && above == goal.plane.map(|task| &task.info.key)
            }
        }
    }

    /// The tasks of a goal.
    pub(super) fn parts<'v, 'a>(&self, goal: &View<'_>, all: &'v [View<'a>]) -> Vec<&'v View<'a>> {
        all.iter().filter(|view| self.is_part(view, goal)).collect()
    }

    pub(super) fn goal_of<'v, 'a>(
        &self,
        view: &View<'_>,
        all: &'v [View<'a>],
    ) -> Option<&'v View<'a>> {
        let mut goals = all.iter().filter(|one| one.fold.plan.is_goal);
        goals.find(|goal| self.is_part(view, goal))
    }

    /// Those that have to be done first and are not. An order in a circle counts for
    /// nothing, or all in it would wait for ever. Two machines that were apart can make
    /// one.
    fn before<'v, 'a>(&self, view: &View<'_>, all: &'v [View<'a>]) -> Vec<&'v View<'a>> {
        let first = view.fold.plan.after.iter();
        let first: Vec<_> = first.map(|id| self.board.canonical(id)).collect();
        if first.is_empty() {
            return Vec::new();
        }
        all.iter()
            .filter(|one| first.contains(&one.id) && one.state.is_open())
            .filter(|one| !self.waits_for(&one.id, &view.id, all))
            .collect()
    }

    /// Whether `task` comes after `first`, also through others.
    pub(super) fn waits_for(&self, task: &TaskId, first: &TaskId, all: &[View<'_>]) -> bool {
        let mut seen = BTreeSet::new();
        let mut open = vec![task.clone()];
        while let Some(next) = open.pop() {
            if next == *first {
                return true;
            }
            if !seen.insert(next.clone()) {
                continue;
            }
            let view = all.iter().find(|view| view.id == next);
            let after = view.into_iter().flat_map(|view| &view.fold.plan.after);
            open.extend(after.map(|id| self.board.canonical(id)));
        }
        false
    }

    /// Why it is risky work, if it is. In Strict everything is, whatever can happen.
    fn risk_of(&self, view: &View<'_>, rules: &FlowRules) -> Option<Option<Risk>> {
        if !rules.has(Check::Careful) || view.fold.plan.is_goal {
            return None;
        }
        let risk = view.fold.plan.risk.filter(|risk| risk.is_risky());
        (risk.is_some() || rules.is_all_careful()).then_some(risk)
    }

    /// Whether it waits for the Human to allow risky work, by the text that it has now.
    pub(super) fn needs_care(&self, view: &View<'_>) -> bool {
        let is_before = matches!(view.state, TaskState::ToDo | TaskState::InWork);
        if !is_before || view.fold.cared.contains(&view.fold.seen) {
            return false;
        }
        match self.risk_of(view, &self.rules_of(view)) {
            None => false,
            Some(Some(_)) => true,
            // What they wrote in Plane themselves is their word.
            Some(None) => {
                let is_foreign =
                    |task: &murmur_proto::Task| task.info.marks.contains(&Mark::Foreign);
                view.is_ours() || view.plane.is_none_or(is_foreign)
            }
        }
    }

    /// What the Human finishes after everybody else: goals and risky work.
    pub(super) fn is_yours(&self, view: &View<'_>, rules: &FlowRules) -> bool {
        !rules.is_off() && (view.fold.plan.is_goal || self.risk_of(view, rules).is_some())
    }

    /// Whether a message about the task waits for the Human.
    pub(super) fn needs_yes(&self, fold: &Fold) -> bool {
        let mut about = fold.last_told().flat_map(|act| self.history.replies(act));
        about.any(|id| {
            self.messages.open_message(id).is_some()
                && self.messages.state(id) == Some(Delivery::AwaitingApproval)
        })
    }

    fn open_asks(&self, view: &View<'_>) -> Vec<EntryId> {
        if view.fold.plan.asks.is_empty() || !view.state.is_open() {
            return Vec::new();
        }
        let open = self.open_questions();
        open.filter(|id| view.fold.plan.asks.contains(id)).collect()
    }

    /// Why nobody can begin this task now.
    pub(super) fn not_ready(&self, view: &View<'_>, all: &[View<'_>]) -> Option<Held> {
        let rules = self.rules_of(view);
        if rules.is_off() {
            return None;
        }
        if view.fold.plan.is_goal {
            return Some(Held::Goal(view.key()));
        }
        if self.needs_care(view) {
            return Some(Held::Careful(self.risk_of(view, &rules).flatten()));
        }
        if rules.has(Check::Ready) {
            let open = self.open_asks(view).len();
            if open > 0 {
                return Some(Held::QuestionOpen(open));
            }
        }
        let paced = || self.pace_holds(view, all);
        if !rules.has(Check::Order) {
            return paced();
        }
        let first = self.before(view, all);
        let first = first.first().map(|first| Held::NotReady {
            after: first.key(),
            state: first.state,
        });
        first
            .or_else(|| self.same_copy(view, all).map(Held::SameCopy))
            .or_else(paced)
    }

    pub(super) fn place_of(&self, view: &View<'_>, all: &[View<'_>]) -> TaskPlace {
        let plan = &view.fold.plan;
        let rules = self.rules_of(view);
        if rules.is_off() {
            return TaskPlace {
                priority: view.fold.paced.priority,
                ..TaskPlace::default()
            };
        }
        let risk = self.risk_of(view, &rules);
        let is_to_begin = view.state == TaskState::ToDo && !plan.is_goal;
        let not_ready = is_to_begin.then(|| self.not_ready(view, all)).flatten();
        let parts = plan.is_goal.then(|| {
            let parts = self.parts(view, all);
            let is = |state: TaskState| parts.iter().filter(|one| one.state == state).count();
            let cancelled = is(TaskState::Cancelled);
            (is(TaskState::Done), parts.len().saturating_sub(cancelled))
        });
        let has_order = rules.has(Check::Order) && view.state.is_open();
        let before = has_order.then(|| self.before(view, all));
        TaskPlace {
            goal: plan.is_goal,
            part_of: self.goal_of(view, all).map(View::key),
            after: before.into_iter().flatten().map(View::key).collect(),
            careful: risk.flatten(),
            all_careful: risk == Some(None),
            asks_first: self.needs_care(view),
            questions: self.open_asks(view),
            not_ready: not_ready.map(|held| held.to_string()),
            parts,
            priority: view.fold.paced.priority,
            time: self.time_of(view),
            gates: view.fold.gates.all(),
        }
    }

    /// What its tasks say about a goal. `None` for any other task.
    pub(super) fn parts_of(&self, goal: &View<'_>, all: &[View<'_>]) -> Option<Parts> {
        if !goal.fold.plan.is_goal {
            return None;
        }
        let parts = self.parts(goal, all);
        let is = |state: TaskState| parts.iter().any(|part| part.state == state);
        let is_begun = is(TaskState::InWork) || is(TaskState::Review) || is(TaskState::Done);
        let is_over = is(TaskState::Done) && parts.iter().all(|part| !part.state.is_open());
        // After it was given back, something of it has to change first.
        let moment = |fold: &Fold| (fold.since, fold.latest);
        let latest = parts.iter().map(|part| moment(&part.fold)).max();
        let is_changed = goal.fold.rounds == 0 || latest > Some(moment(&goal.fold));
        let follow = match goal.state {
            TaskState::Later | TaskState::ToDo if is_begun => Some(TaskState::InWork),
            TaskState::InWork if is_over && is_changed => Some(TaskState::Review),
            // Without a task there is nothing more to wait for.
            TaskState::Review if !is_over && !parts.is_empty() => Some(TaskState::InWork),
            _ => None,
        };
        let worked: BTreeSet<_> = parts.iter().flat_map(|part| part.fold.workers()).collect();
        let worked = worked.into_iter();
        Some(Parts {
            follow,
            worked: worked.filter_map(|agent| self.address_of(agent)).collect(),
        })
    }

    /// Whether an agent worked on it, or on one of its tasks.
    pub(super) fn has_worked_in(
        &self,
        agent: &AgentRef,
        view: &View<'_>,
        all: &[View<'_>],
    ) -> bool {
        let is_goal = view.fold.plan.is_goal;
        view.fold.has_worked(agent)
            || (is_goal
                && self
                    .parts(view, all)
                    .iter()
                    .any(|part| part.fold.has_worked(agent)))
    }

    /// What the Human was asked about a task, with what they said.
    pub fn task_answers(&self, task: &TaskId) -> Vec<TaskAnswer> {
        let views = self.board.views();
        let Some(view) = views.iter().find(|view| view.id == *task) else {
            return Vec::new();
        };
        let open = self.open_asks(view);
        let text = |id: EntryId| {
            let item = self.items(vec![id]).ok()?.pop()?;
            match item.event {
                Event::Question(question) => Some(question.text),
                Event::Message(message) => Some(message.text),
                _ => None,
            }
        };
        let asks = view.fold.plan.asks.iter();
        asks.filter_map(|id| {
            let mut replies = self.history.replies(*id);
            let said = replies.find(|reply| {
                self.is_same_human(reply.author) && self.messages.is_from_user(*reply)
            });
            Some(TaskAnswer {
                ask: text(*id)?,
                answer: said.filter(|_| !open.contains(id)).and_then(text),
            })
        })
        .collect()
    }
}
