//! Writes down what a task has to do with others, and what is checked before.

use murmur_proto::{
    Author, Check, EntryId, Held, LOOSE_TASKS, MAX_AFTER, MAX_GOAL_TASKS, MAX_TASK_QUESTIONS,
    Planned, Refused, TaskAct, TaskEntry, TaskId, TaskPlan, TaskState,
};

use super::{notes, view::View};
use crate::{Engine, EngineError};

const DAY_MILLIS: u64 = 24 * 60 * 60 * 1000;
/// Said with a question that a task waits for.
const WHY_ASKED: &str = "A task waits for this. The first answer is what the agent would do.";

fn form<T>(what: impl Into<String>) -> Result<T, Refused> {
    Err(Refused::TaskForm(what.into()))
}

impl Engine {
    /// Writes a new task with its place, or gives another place to one that is there.
    /// All of it happens or none.
    pub fn plan_task(
        &mut self,
        by: &Author,
        task: Planned,
        plan: TaskPlan<TaskId>,
        sure: bool,
        now: u64,
    ) -> Result<TaskId, EngineError> {
        if plan.questions.len() > MAX_TASK_QUESTIONS {
            return Ok(form(format!(
                "it has more than {MAX_TASK_QUESTIONS} questions"
            ))?);
        }
        let is_loose = !plan.goal && plan.part_of.is_none();
        let is_new = matches!(task, Planned::New(_));
        self.transact(now, |engine| {
            let task = match task {
                Planned::New(act) => {
                    if is_loose {
                        engine.check_loose(by, &act, now)?;
                    }
                    TaskId::New(engine.act(by.clone(), act, None, sure, now)?)
                }
                Planned::Known(task) => task,
            };
            let asks = engine.ask_about(by, &plan, now)?;
            let goal = plan.part_of.clone();
            if !is_loose || plan.after.is_some() || !asks.is_empty() {
                let act = TaskAct::Plan {
                    task: task.clone(),
                    goal: plan.goal,
                    part_of: plan.part_of,
                    after: plan.after,
                    asks,
                    note: String::new(),
                };
                engine.act(by.clone(), act, None, sure, now)?;
            }
            if let Some(goal) = goal {
                engine.gates_from_goal(&task, &goal, now)?;
            }
            if let Some(risk) = plan.risk {
                let act = TaskAct::Risk {
                    task: task.clone(),
                    risk,
                };
                engine.act(by.clone(), act, None, sure, now)?;
            }
            if plan.due.is_some() || plan.expect.is_some() {
                let act = TaskAct::Time {
                    task: task.clone(),
                    due: plan.due,
                    expect: plan.expect,
                };
                engine.act(by.clone(), act, None, sure, now)?;
            }
            if let Some(priority) = plan.priority.filter(|one| !is_new || !one.is_none()) {
                let act = TaskAct::Priority {
                    task: task.clone(),
                    priority,
                };
                engine.act(by.clone(), act, None, sure, now)?;
            }
            Ok(task)
        })
    }

    /// The Human answers them where they answer every question, on any machine.
    fn ask_about(
        &mut self,
        by: &Author,
        plan: &TaskPlan<TaskId>,
        now: u64,
    ) -> Result<Vec<EntryId>, EngineError> {
        if plan.questions.is_empty() {
            return Ok(Vec::new());
        }
        let Author::Agent(agent) = by else {
            return Ok(form("only an agent asks the Human")?);
        };
        if plan.goal {
            return Ok(form(
                "ask with the task that needs the answer, and not with its goal",
            )?);
        }
        let session = self.session_named(agent).ok_or(EngineError::NotEnabled)?;
        let mut asks = Vec::new();
        for one in &plan.questions {
            if one.ask.trim().is_empty() || one.proposed.trim().is_empty() {
                return Ok(form("a question needs a text and what you would do")?);
            }
            let options = vec![one.proposed.clone()];
            asks.push(self.ask_human(&session, &one.ask, WHY_ASKED, options, now)?);
        }
        Ok(asks)
    }

    /// The lead makes a goal of what is more than a few tasks, so that somebody looks at
    /// the whole.
    fn check_loose(&self, by: &Author, act: &TaskAct, now: u64) -> Result<(), Refused> {
        let (Author::Agent(_), TaskAct::New { project, later, .. }) = (by, act) else {
            return Ok(());
        };
        let projects = self.projects();
        let project = project.as_ref().or(match projects.as_slice() {
            [only] => Some(&only.id),
            _ => None,
        });
        let Some(project) = project.filter(|_| !later) else {
            return Ok(());
        };
        if !self.room_state().rules_for(project).has(Check::Proof) {
            return Ok(());
        }
        let views = self.board.views();
        let is_loose = |view: &&View<'_>| {
            let made = view.fold.made.filter(|_| view.fold.by_agent);
            view.project() == Some(project)
                && view.state.is_open()
                && view.state != TaskState::Later
                && !view.fold.plan.is_goal
                && made.is_some_and(|at| at.saturating_add(DAY_MILLIS) > now)
                && self.goal_of(view, &views).is_none()
        };
        match views.iter().filter(is_loose).count() >= LOOSE_TASKS {
            true => Err(Refused::Held(Held::NeedsGoal)),
            false => Ok(()),
        }
    }

    /// Before somebody gives a task another place, or says what can go wrong.
    pub(super) fn check_plan(
        &self,
        view: &View<'_>,
        entry: &TaskEntry,
        all: &[View<'_>],
    ) -> Result<(), Refused> {
        match &entry.act {
            TaskAct::Risk { risk, .. } => {
                let is_agent = matches!(entry.by, Author::Agent(_));
                match is_agent && view.fold.plan.is_lowered_by(*risk) {
                    true => Err(Refused::Held(Held::Careful(view.fold.plan.risk))),
                    false => Ok(()),
                }
            }
            TaskAct::Plan {
                goal,
                part_of,
                after,
                ..
            } => {
                let is_new = matches!(view.state, TaskState::ToDo | TaskState::Later);
                if *goal && (!is_new || view.fold.worker.is_some()) {
                    return form("an agent has it already, so it cannot become a goal");
                }
                let is_goal = *goal || view.fold.plan.is_goal;
                if is_goal && (part_of.is_some() || self.goal_of(view, all).is_some()) {
                    return form("a goal cannot be a part of another goal");
                }
                if let Some(part_of) = part_of {
                    self.check_goal(view, part_of, all)?;
                }
                let after = after.as_deref().unwrap_or_default();
                if after.len() > MAX_AFTER {
                    return form(format!("it comes after more than {MAX_AFTER} others"));
                }
                if is_goal && !after.is_empty() {
                    return form("the order is between tasks, and not between goals");
                }
                for id in after {
                    let first = self.known(id, all)?;
                    if first.fold.plan.is_goal {
                        return form("it can come after a task, and not after a goal");
                    }
                    if self.waits_for(&first.id, &view.id, all) {
                        return Err(Refused::Held(Held::Circle(first.key())));
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn known<'v, 'a>(&self, id: &TaskId, all: &'v [View<'a>]) -> Result<&'v View<'a>, Refused> {
        let id = self.board.canonical(id);
        let found = all.iter().find(|one| one.id == id);
        found.ok_or_else(|| Refused::TaskUnknown(self.typed(&id)))
    }

    fn check_goal(
        &self,
        view: &View<'_>,
        part_of: &TaskId,
        all: &[View<'_>],
    ) -> Result<(), Refused> {
        let goal = self.known(part_of, all)?;
        if !goal.fold.plan.is_goal {
            return form("what it should be a part of is not a goal");
        }
        if !goal.state.is_open() {
            return form("that goal is over");
        }
        if goal.fold.worker.is_some() {
            return form("an agent has that goal as a whole, so it gets no tasks");
        }
        if goal.project() != view.project() {
            return form("a goal has only tasks of its own project");
        }
        let parts = self.parts(goal, all);
        let is_new = parts.iter().all(|part| part.id != view.id);
        match is_new && parts.len() >= MAX_GOAL_TASKS {
            true => Err(Refused::Held(Held::GoalFull)),
            false => Ok(()),
        }
    }

    /// Everybody can read the order in Plane, where entries mean nothing.
    pub(super) fn complete_plan(&self, act: &mut TaskAct, all: &[View<'_>]) {
        let TaskAct::Plan {
            after: Some(after),
            note,
            ..
        } = act
        else {
            return;
        };
        let after: Vec<_> = after.iter().map(|id| self.board.canonical(id)).collect();
        let first = all.iter().filter(|view| after.contains(&view.id));
        let keys: Vec<_> = first
            .filter(|view| view.plane.is_some())
            .map(View::key)
            .collect();
        *note = match keys.is_empty() {
            true => String::new(),
            false => notes::after(&keys.join(", "), self.room_settings().language),
        };
    }

    /// The open tasks of a goal that go with it when somebody cancels it.
    pub(super) fn cancelled_with(
        &self,
        view: &View<'_>,
        all: &[View<'_>],
        by: &Author,
    ) -> Vec<TaskId> {
        if !view.fold.plan.is_goal {
            return Vec::new();
        }
        let is_agent = matches!(by, Author::Agent(_));
        let parts = self.parts(view, all).into_iter();
        let open = parts.filter(|part| part.state.is_open() && (!is_agent || part.fold.by_agent));
        open.map(|part| part.id.clone()).collect()
    }
}
