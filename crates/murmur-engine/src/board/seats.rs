//! Who has to do with a task, by its project and the roles of agents.

use murmur_core::Address;
use murmur_proto::{AgentRef, Delivery, FlowRules, Task, TaskState, WorkRole};

use super::{Parts, view::View};
use crate::Engine;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seats {
    /// Its worker still has that role.
    pub worker: bool,
    /// Its reviewer still has that role, or leads.
    pub reviewer: bool,
    /// Who could review it, in no order. Without anybody else it is the lead, and
    /// that is not in here.
    pub reviewers: Vec<Address>,
    /// Of its project.
    pub rules: FlowRules,
    /// The message with it was refused, by the Human or since its agent left.
    pub refused: bool,
    /// What it is called now is no stand-in, so agents can be told of it.
    pub has_key: bool,
    /// Of a goal: what its tasks say about it.
    pub parts: Option<Parts>,
}

impl Engine {
    /// All tasks that are open, each with who can do something about it.
    pub fn open_tasks(&self) -> Vec<(Task, Seats)> {
        let views = self.board.views();
        let open = views.iter().filter(|view| view.state.is_open());
        let open = open.filter_map(|view| {
            let task = self.task(view, &views)?;
            // Nobody has to do with most of them yet.
            let is_given = task.info.worker.is_some() || view.state == TaskState::Review;
            let parts = self.parts_of(view, &views);
            let seats = is_given.then(|| Seats {
                parts: parts.clone(),
                ..self.seats(view, &task)
            });
            Some((
                task,
                seats.unwrap_or_else(|| Seats {
                    rules: self.rules_of(view),
                    parts,
                    ..Seats::default()
                }),
            ))
        });
        open.collect()
    }

    fn seats(&self, view: &View<'_>, task: &Task) -> Seats {
        let project = self.project_for(view);
        let has = |agent: &Address, role| {
            let machine = self.members.find(&agent.machine);
            let agent = machine.map(|machine| AgentRef {
                machine,
                agent: agent.agent.clone(),
            });
            let both = agent.zip(project.as_ref());
            both.is_some_and(|(agent, project)| self.has_role(&agent, project, role))
        };
        let holds =
            |agent: &Option<Address>, role| agent.as_ref().is_some_and(|one| has(one, role));
        let agents = self.own_agents().into_iter();
        let addresses = agents.filter_map(|agent| self.address_of(&agent));
        let mut reviewers: Vec<_> = addresses
            .filter(|agent| has(agent, WorkRole::Reviewer))
            .collect();
        reviewers.sort_by_key(ToString::to_string);
        let lead = self.lead();
        let given = view.fold.given.filter(|_| view.state == TaskState::ToDo);
        let mut told = given
            .into_iter()
            .flat_map(|given| self.history.replies(given));
        Seats {
            worker: holds(&task.info.worker, WorkRole::Worker),
            reviewer: holds(&task.info.reviewer, WorkRole::Reviewer)
                || (lead.is_some() && task.info.reviewer == lead),
            reviewers,
            rules: self.rules_of(view),
            refused: told.any(|message| self.messages.state(message) == Some(Delivery::Rejected)),
            has_key: view.has_key(),
            parts: None,
        }
    }
}
