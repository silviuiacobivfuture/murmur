//! Projects in which murmur asks nothing of agents. One that uses a task there all the
//! same needs no role and no turn, and says in one go what elsewhere takes several
//! steps.

use murmur_core::MachineId;
use murmur_proto::{
    AgentRef, Author, Check, EntryId, FlowRules, PlaneId, TaskAct, TaskEntry, TaskId, TaskState,
};

use super::{subject, view::View};
use crate::Engine;

/// What murmur writes around the act of an agent, so that all of it happens or none.
#[derive(Debug, Default)]
pub(super) struct Around {
    pub(super) before: Vec<TaskAct>,
    pub(super) after: Vec<TaskAct>,
    /// Those after it are the agent's own word too, and not only what murmur adds.
    pub(super) is_own: bool,
}

impl Engine {
    /// What murmur makes sure of in the project of a task.
    pub(super) fn rules_of(&self, view: &View<'_>) -> FlowRules {
        let project = view.project();
        let rules = project.map(|id| self.room_state().rules_for(id));
        rules.unwrap_or_default().with(&view.fold.gates.all())
    }

    /// Whether murmur asks nothing of the agent that does this. Only the machine that
    /// writes an entry says so in it, and never because a client did.
    pub(super) fn is_free_act(&self, view: &View<'_>, entry: &TaskEntry) -> bool {
        let Author::Agent(agent) = &entry.by else {
            return false;
        };
        let rules = self.rules_of(view);
        // Nobody reviews it, so its worker is the last one.
        let is_last = matches!(entry.act, TaskAct::Accept { .. })
            && !rules.has(Check::Review)
            && !self.is_for_human(&rules, view)
            && view.fold.worker == Some(self.own_agent(agent));
        rules.is_off() || is_last
    }

    /// Whether agents are free of tasks in a project, so that nobody has to lead there.
    pub fn is_free_project(&self, project: Option<&PlaneId>) -> bool {
        let known = self.projects();
        let id = match (project, known.as_slice()) {
            (Some(id), _) => id,
            (None, [only]) => &only.id,
            _ => return false,
        };
        self.room_state().rules_for(id).is_off()
    }

    pub(super) fn around(&self, by: &Author, act: &TaskAct) -> Around {
        let mut around = Around::default();
        let Some(task) = named(act) else {
            return around;
        };
        let task = self.board.canonical(&task);
        let views = self.board.views();
        let Some(view) = views.iter().find(|view| view.id == task) else {
            return around;
        };
        if let TaskAct::Cancel { why, .. } = act {
            let parts = self.cancelled_with(view, &views, by).into_iter();
            around.before = parts
                .map(|task| TaskAct::Cancel {
                    task,
                    why: why.clone(),
                })
                .collect();
        }
        let Author::Agent(agent) = by else {
            return around;
        };
        let rules = self.rules_of(view);
        let is_finish = matches!(act, TaskAct::Finish { .. });
        if is_finish && !rules.has(Check::Review) && !self.is_for_human(&rules, view) {
            around.after.push(TaskAct::Accept { task: task.clone() });
        }
        if matches!(act, TaskAct::Proof { .. }) && !self.is_for_human(&rules, view) {
            around.is_own = true;
            around.after.push(TaskAct::Accept { task: task.clone() });
        }
        if rules.is_off() {
            let me = self.own_agent(agent);
            around.before.extend(ways_to(act, view, me, &task));
        }
        around
    }
}

fn named(act: &TaskAct) -> Option<TaskId> {
    let nobody = EntryId {
        author: MachineId([0; 32]),
        sequence: 0,
    };
    match act {
        TaskAct::New { .. } => None,
        act => subject(nobody, act),
    }
}

/// How a task gets to where an agent can finish it or have it.
fn ways_to(act: &TaskAct, view: &View<'_>, me: AgentRef, task: &TaskId) -> Vec<TaskAct> {
    let mut ways = Vec::new();
    let is_finish = matches!(act, TaskAct::Finish { .. });
    if !is_finish && !matches!(act, TaskAct::Give { .. }) {
        return ways;
    }
    if view.state == TaskState::Later {
        ways.push(TaskAct::Move {
            task: task.clone(),
            to: TaskState::ToDo,
            why: String::new(),
        });
    }
    if is_finish && matches!(view.state, TaskState::Later | TaskState::ToDo) {
        ways.push(TaskAct::Give {
            task: task.clone(),
            to: me,
            note: String::new(),
        });
        ways.push(TaskAct::Begin { task: task.clone() });
    }
    ways
}
