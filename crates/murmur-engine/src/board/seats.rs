//! Who has to do with a task, by the settings of its teams.

use murmur_core::Address;
use murmur_proto::{Delivery, Finisher, Task, TaskState, TeamInfo, TeamRole};

use super::{
    checks::{has_role, settings_of},
    view::View,
};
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
    pub finisher: Finisher,
    /// The message with it was refused, by the Human or since its agent left.
    pub refused: bool,
}

impl Engine {
    /// All tasks that are open, each with who can do something about it.
    pub fn open_tasks(&self) -> Vec<(Task, Seats)> {
        let teams = self.task_teams();
        let views = self.board.views();
        let open = views.iter().filter(|view| view.state.is_open());
        let open = open.filter_map(|view| {
            let task = self.task(view, &teams)?;
            // Nobody has to do with most of them yet.
            let is_given = task.info.worker.is_some() || view.state == TaskState::Review;
            let seats = is_given.then(|| self.seats(view, &task, &teams));
            Some((task, seats.unwrap_or_default()))
        });
        open.collect()
    }

    fn seats(&self, view: &View<'_>, task: &Task, teams: &[TeamInfo]) -> Seats {
        let teams = self.teams_for(view, teams);
        let has = |agent: &Address, role| {
            let machine = self.members.find(&agent.machine);
            machine.is_some_and(|machine| self.is_same_human(machine))
                && self.require_agent(agent).is_ok()
                && has_role(agent, &teams, role)
        };
        let holds =
            |agent: &Option<Address>, role| agent.as_ref().is_some_and(|one| has(one, role));
        let members = teams.iter().flat_map(|team| &team.members);
        let reviewers = members.filter(|agent| has(agent, TeamRole::Reviewer));
        let mut reviewers: Vec<_> = reviewers.cloned().collect();
        reviewers.sort_by_key(ToString::to_string);
        reviewers.dedup();
        let lead = self.lead();
        let given = view.fold.given.filter(|_| view.state == TaskState::ToDo);
        let mut told = given
            .into_iter()
            .flat_map(|given| self.history.replies(given));
        Seats {
            worker: holds(&task.info.worker, TeamRole::Worker),
            reviewer: holds(&task.info.reviewer, TeamRole::Reviewer)
                || (lead.is_some() && task.info.reviewer == lead),
            reviewers,
            finisher: settings_of(&teams, view).map_or_else(Finisher::default, |of| of.finisher),
            refused: told.any(|message| self.messages.state(message) == Some(Delivery::Rejected)),
        }
    }
}
