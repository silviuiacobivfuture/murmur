//! Who does a new task: the lead decides, one agent, or nobody yet. A chosen agent gets
//! it right after murmur created it.

use super::*;

#[derive(Clone, Default, PartialEq)]
pub(super) enum Who {
    /// The lead gives it to an agent. Without a lead nobody has it.
    #[default]
    Open,
    Later,
    Agent(Address),
}

impl TaskSheet {
    /// The agent that gets it, unless it is a goal, which nobody works on directly.
    pub(super) fn gets_it(&self) -> Option<Address> {
        match &self.next {
            Who::Agent(agent) if !self.plan.is_goal => Some(agent.clone()),
            _ => None,
        }
    }

    pub(super) fn is_later(&self) -> bool {
        self.next == Who::Later && !self.plan.is_goal
    }

    pub(super) fn who_fields(&mut self, app: &App, ui: &mut Ui, project: &str) {
        if self.plan.is_goal {
            return;
        }
        let all = app.model.settings().map_or(&[][..], |now| &now.agents);
        let works = |one: &&Work| {
            one.roles.contains(&WorkRole::Worker) && one.project.as_deref() == Some(project)
        };
        let workers: Vec<_> = all
            .iter()
            .filter(works)
            .map(|one| one.agent.clone())
            .collect();
        // An agent of the project that was chosen before.
        if matches!(&self.next, Who::Agent(agent) if !workers.contains(agent)) {
            self.next = Who::Open;
        }
        let lead = app.model.status.as_ref().and_then(|now| now.lead.as_ref());
        let open = match lead {
            Some(_) => ("The lead decides", "It gives the task to an agent."),
            None => (
                "Nobody yet",
                "This room has no lead. Give it to an agent later.",
            ),
        };
        let later = (
            "Nobody yet, keep it in Later",
            "You move it to To do later.",
        );
        let mut options: Vec<_> = [open, later]
            .map(|(name, help)| (name.to_owned(), help.to_owned()))
            .into();
        let mut choices = vec![Who::Open, Who::Later];
        for agent in &workers {
            let task = app.tasks().iter().find(|task| {
                task.state == TaskState::InWork && task.worker.as_ref() == Some(agent)
            });
            let help = match task {
                Some(task) => format!("It works on {}. It gets this next.", task.key),
                None => "It gets the task at once.".into(),
            };
            options.push((app.model.title(agent), help));
            choices.push(Who::Agent(agent.clone()));
        }
        let now = choices.iter().position(|one| *one == self.next);
        if let Some(chosen) = pick(ui, "Who does it?", &options, now) {
            self.next = choices[chosen].clone();
        }
        if workers.is_empty() {
            let words = format!(
                "No agent of {project} is a worker yet. Open an agent and give it that role."
            );
            kit::note(ui, words);
        }
    }
}
