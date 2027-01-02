//! Whether whoever did something to a task could do it at that moment, as the log shows it.

use murmur_proto::{AgentRef, Author, REVIEW_ROUNDS, TaskAct, TaskEntry, TaskPart};

use super::{people::People, state::Fold};
use crate::members::Moment;

impl Fold {
    /// What whoever did this is to the task at that moment. `TaskEntry::murmur` is
    /// only a claim by the machine that wrote it, so it never adds anything here.
    pub(super) fn parts(
        &self,
        at: Moment,
        entry: &TaskEntry,
        actor: Option<&AgentRef>,
        people: &People,
    ) -> Vec<TaskPart> {
        let Some(actor) = actor else {
            return vec![TaskPart::Human];
        };
        let mut parts = Vec::new();
        if people.lead_at(at).as_ref() == Some(actor) {
            parts.push(TaskPart::Lead);
        }
        // Whoever takes what nobody has is its worker with that.
        let takes = matches!(&entry.act, TaskAct::Give { to, .. }
            if self.worker.is_none() && people.present(to, at) == *actor);
        let is_worker = self.worker.as_ref() == Some(actor) || takes;
        // Only the machine of its worker can know that a task reached it.
        if is_worker && matches!(entry.act, TaskAct::Begin { .. } | TaskAct::Checked { .. }) {
            parts.push(TaskPart::Murmur);
        }
        if entry.free {
            use TaskPart::{Lead, Murmur, Reviewer, Worker};
            parts.extend([Worker, Reviewer, Lead, Murmur]);
            return parts;
        }
        // Every agent of the Human can say something about a task. It is no work on it.
        if matches!(entry.act, TaskAct::Comment { .. }) {
            parts.push(TaskPart::Reviewer);
            return parts;
        }
        // What murmur does in the name of an agent is never its work or review.
        if !entry.murmur {
            if is_worker {
                parts.push(TaskPart::Worker);
            }
            if self.reviewer.as_ref() == Some(actor) {
                parts.push(TaskPart::Reviewer);
            }
        }
        parts
    }

    /// What the table cannot say, since it depends on the task's past.
    pub(super) fn fits(
        &self,
        entry: &TaskEntry,
        at: Moment,
        part: Option<TaskPart>,
        people: &People,
    ) -> bool {
        let is_human = part == Some(TaskPart::Human);
        match &entry.act {
            TaskAct::Review { by, .. } => entry.free || !self.has_worked(&people.present(by, at)),
            // A worker gives a task only to itself.
            TaskAct::Give { to, .. } if part == Some(TaskPart::Worker) => {
                entry.free
                    || matches!(&entry.by, Author::Agent(agent)
                        if to.machine == at.1 && to.agent == *agent)
            }
            TaskAct::Accept { .. } => {
                is_human
                    || entry.free
                    || (self.rounds < REVIEW_ROUNDS
                        && self
                            .reviewer
                            .as_ref()
                            .is_some_and(|one| !self.has_worked(one)))
            }
            TaskAct::GiveBack { .. } => {
                is_human
                    || entry.free
                    || self
                        .reviewer
                        .as_ref()
                        .is_some_and(|one| !self.has_worked(one))
            }
            TaskAct::Cancel { .. } | TaskAct::Edit { .. } => is_human || self.by_agent,
            TaskAct::Follow { .. } => self.plan.is_goal,
            TaskAct::Risk { risk, .. } => is_human || !self.plan.is_lowered_by(*risk),
            _ => true,
        }
    }
}
