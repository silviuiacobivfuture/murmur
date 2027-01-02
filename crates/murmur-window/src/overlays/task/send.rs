//! What is missing in the sheet of a task, and what it sends.

use super::*;

impl TaskSheet {
    /// What is missing before it can be sent.
    pub(super) fn lacks(&self, app: &App) -> Option<String> {
        if self.waiting {
            return Some("It is on its way".into());
        }
        let is_empty = |text: &str| text.trim().is_empty();
        if let About::Write(Writes::Place, _) = &self.about {
            return self.plan.lacks().map(Into::into);
        }
        if let About::Act(act, _) = &self.about {
            if act.needs_agent() && self.who.is_none() {
                return Some("Choose an agent first".into());
            }
            if *act == Act::ToReview && !is_empty(&self.words) && is_empty(&self.done_when) {
                return Some("Say how you checked it".into());
            }
            let words = act.words().filter(|words| !words.is_optional);
            return words
                .filter(|_| is_empty(&self.words))
                .map(|_| "Write it first".into());
        }
        let length = self.title.trim().chars().count();
        if !(MIN_TITLE..=MAX_TITLE).contains(&length) {
            return Some(format!(
                "The title needs {MIN_TITLE} to {MAX_TITLE} characters"
            ));
        }
        if is_empty(&self.words) || is_empty(&self.done_when) {
            return Some("Say why, and when it is done".into());
        }
        let is_new = matches!(self.about, About::New);
        if is_new && self.project_for(app).is_none() {
            return Some("Choose a project first".into());
        }
        self.plan.lacks().filter(|_| is_new).map(Into::into)
    }

    fn draft(&self) -> TaskDraft {
        let said = |text: &str| text.trim().to_owned();
        TaskDraft {
            title: said(&self.title),
            why: said(&self.words),
            done_when: said(&self.done_when),
            not: said(&self.not),
        }
    }

    pub(super) fn send(&mut self, app: &mut App, sure: bool) {
        let from = Sender::User;
        let act = |act| {
            Some(TaskAsk::Act {
                from: Sender::User,
                act,
                sure,
            })
        };
        let draft = self.draft();
        let (key, said, ask) = match &self.about {
            About::Act(act, task) => {
                let mut ask = act.ask(&task.key, &self.words, self.who.as_ref(), sure);
                if let Some(TaskAsk::Act {
                    act: TaskAct::Finish { checked, .. },
                    ..
                }) = &mut ask
                {
                    self.done_when.trim().clone_into(checked);
                }
                (Some(task.key.clone()), act.done(), ask)
            }
            About::Write(Writes::Text, task) => {
                let task = task.key.clone();
                let key = Some(task.clone());
                (key, "Changed", act(TaskAct::Edit { task, draft }))
            }
            About::Write(Writes::Place, task) => {
                let ask = TaskAsk::Plan {
                    from,
                    task: Planned::Known(task.key.clone()),
                    plan: self.plan.said(Some(&task.place)),
                    sure,
                };
                (Some(task.key.clone()), "Planned", Some(ask))
            }
            About::New => {
                let new = TaskAct::New {
                    team: None,
                    project: self.project_for(app).map(|one| one.id.clone()),
                    draft,
                    module: None,
                    later: self.is_later(),
                };
                // Its place goes together with it, so that it happens as a whole.
                let ask = match self.plan.is_empty() {
                    true => act(new),
                    false => Some(TaskAsk::Plan {
                        from,
                        task: Planned::New(new),
                        plan: self.plan.said(None),
                        sure,
                    }),
                };
                let said = match self.plan.is_goal {
                    true => "Created the goal",
                    false => "Created the task",
                };
                (None, said, ask)
            }
        };
        let Some(ask) = ask else {
            return;
        };
        let to = self.gets_it().filter(|_| key.is_none());
        let action = match to {
            Some(to) => Action::NewTask { to },
            None => Action::Task { key, said },
        };
        self.failure = None;
        self.waiting = app.act_in(&self.room, action, Request::Task(ask));
    }
}
