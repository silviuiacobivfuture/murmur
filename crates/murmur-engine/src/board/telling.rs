//! Messages between agents that bring a task: from the lead to its worker, from
//! the worker to the reviewer, and back. Each replies to the act that it tells of.
//! They are messages like any other, so the Human sees them first if they want
//! that. But they do not expire while the task waits for that agent, and are not
//! handed out once it does not.

use murmur_core::{Address, Recipient};
use murmur_proto::{Author, Delivery, EntryId, Message, Sender, TaskAct, TaskId, TaskState};

use super::{subject, view::View};
use crate::{Draft, Engine, EngineError};

/// Whom to tell of an act, in the same transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Telling {
    pub from: Sender,
    pub to: Address,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// It says something that is still so, or is about no task.
    Now,
    /// Its agent works on another task, or has to review one first.
    Later,
    /// The task went on without it.
    Over,
}

impl Engine {
    pub(super) fn tell(
        &mut self,
        id: EntryId,
        act: &TaskAct,
        tell: Vec<Telling>,
        now: u64,
    ) -> Result<(), EngineError> {
        for Telling { from, to, text } in tell {
            let draft = Draft {
                text,
                reply_to: Some(id),
                // Work goes to and fro here, and the rounds have a limit of their own.
                begins: true,
                ..Draft::default()
            };
            match self.send(from, &Recipient::Agent(to), draft, now) {
                // Somebody left in the meantime. What was done still counts, unless
                // it is only of use to that agent.
                Err(EngineError::UnknownAgent(_)) if !matches!(act, TaskAct::Give { .. }) => {}
                Err(error) => return Err(error),
                Ok(_) => {}
            }
        }
        Ok(())
    }

    /// Whether an open message brings a task, and is still true.
    pub(crate) fn brings_task(&self, message: &Message) -> bool {
        self.told_act(message).is_some() && self.place(message) != Place::Over
    }

    /// Whether to hand a message out now.
    pub(crate) fn is_timely(&self, message: &Message) -> bool {
        self.place(message) == Place::Now
    }

    fn told_act(&self, message: &Message) -> Option<(EntryId, &TaskAct)> {
        let id = message.reply_to?;
        let (_, entry) = self.board.acts.get(&id)?;
        Some((id, &entry.act))
    }

    fn place(&self, message: &Message) -> Place {
        let Some((id, act)) = self.told_act(message) else {
            return Place::Now;
        };
        let is_step = matches!(
            act,
            TaskAct::Give { .. }
                | TaskAct::GiveBack { .. }
                | TaskAct::Finish { .. }
                | TaskAct::Review { .. }
                | TaskAct::Allow { .. }
        );
        let Some(task) = subject(id, act).filter(|_| is_step) else {
            return Place::Now;
        };
        let task = self.board.canonical(&task);
        let views = self.board.views();
        let Some(view) = views.iter().find(|view| view.id == task) else {
            return Place::Over;
        };
        // The Human sees it first, and then the agent.
        let is_open = matches!(act, TaskAct::Give { .. } | TaskAct::Allow { .. });
        let must_wait = is_open && self.is_foreign_task(view);
        let is_current = match act {
            TaskAct::Allow { .. } => view.state.is_open(),
            TaskAct::Give { .. } => {
                view.fold.given == Some(id)
                    && matches!(view.state, TaskState::ToDo | TaskState::InWork)
            }
            TaskAct::GiveBack { .. } => view.state == TaskState::InWork,
            _ => view.state == TaskState::Review,
        };
        // There nobody has to do one after the other.
        let is_free = self.rules_of(view).is_off();
        match is_current {
            false => Place::Over,
            true if must_wait => Place::Later,
            true if !is_free && view.state == TaskState::ToDo && self.must_wait(view, &views) => {
                Place::Later
            }
            true => Place::Now,
        }
    }

    /// Whether the worker of a task has something else to do first, or cannot begin it.
    fn must_wait(&self, view: &View<'_>, all: &[View<'_>]) -> bool {
        let worker = view.fold.worker.as_ref();
        let is_busy = |other: &View<'_>| {
            other.id != view.id
                && other.state == TaskState::InWork
                && other.fold.worker.as_ref() == worker
                && !other.fold.paced.is_written()
        };
        let has_first = !self.is_quiet(view, all)
            && worker.is_some_and(|worker| self.owes_review(worker, all).is_some());
        all.iter().any(is_busy)
            || has_first
            || self.not_ready(view, all).is_some()
            || all.iter().any(|other| self.goes_before(other, view, all))
    }

    /// Whether the same worker has a more important task, or one that is due earlier, and
    /// nothing holds that one back.
    fn goes_before(&self, other: &View<'_>, view: &View<'_>, all: &[View<'_>]) -> bool {
        other.id != view.id
            && other.state == TaskState::ToDo
            && other.fold.worker.is_some()
            && other.fold.worker == view.fold.worker
            && other.fold.paced.turn() < view.fold.paced.turn()
            && other.fold.waits.is_none()
            && !other.is_unmade
            && !self.rules_of(other).is_off()
            && !self.is_foreign_task(other)
            && !self.needs_yes(&other.fold)
            && self.not_ready(other, all).is_none()
    }

    /// Whether the worker of a task read that it is theirs, but could not begin, since
    /// something came before it in the same moment. That is over now, and nobody would
    /// say so.
    pub fn was_told_too_early(&self, task: &TaskId) -> bool {
        let views = self.board.views();
        let Some(view) = views.iter().find(|view| view.id == *task) else {
            return false;
        };
        let is_read = |given| {
            let mut told = self.history.replies(given);
            told.any(|told| self.messages.state(told) == Some(Delivery::Delivered))
        };
        view.state == TaskState::ToDo
            && !self.rules_of(view).is_off()
            && view.fold.given.is_some_and(is_read)
            && !self.is_foreign_task(view)
            && !self.must_wait(view, &views)
    }

    fn outdated(&self) -> Vec<EntryId> {
        let own = self.id();
        let open = self.messages.open().filter(|(_, message, state)| {
            message.machine == own
                && *state != Delivery::Queued
                && self.place(message) == Place::Over
        });
        open.map(|(id, ..)| id).collect()
    }

    /// Whether `close_outdated` has something to do.
    pub fn has_outdated(&self) -> bool {
        !self.outdated().is_empty()
    }

    /// Closes messages for agents here that bring a task which went on without
    /// them. Returns how many.
    pub fn close_outdated(&mut self, now: u64) -> Result<usize, EngineError> {
        let over = self.outdated();
        let count = over.len();
        if count > 0 {
            self.transact(now, |engine| {
                over.into_iter()
                    .try_for_each(|id| engine.progress(id, Delivery::Expired, now))
            })?;
        }
        Ok(count)
    }

    /// A worker here was given these messages. What they bring is in work now.
    pub(crate) fn begin_told(
        &mut self,
        claude_session: &str,
        told: &[EntryId],
        now: u64,
    ) -> Result<(), EngineError> {
        let agent = self.agents.session(claude_session)?.name.clone();
        for act in told {
            let Some((_, entry)) = self.board.acts.get(act) else {
                continue;
            };
            let Some(task) = subject(*act, &entry.act) else {
                continue;
            };
            let id = self.board.canonical(&task);
            let views = self.board.views();
            let view = views.iter().find(|view| view.id == id);
            if view.is_some_and(|view| self.rules_of(view).is_off()) {
                continue;
            }
            // A yes to another text comes only to the one that has the task.
            if !matches!(entry.act, TaskAct::Give { .. } | TaskAct::Allow { .. }) {
                continue;
            }
            let by = Author::Agent(agent.clone());
            match self.act_alone(by, TaskAct::Begin { task }, Vec::new(), now) {
                // Another one of these messages began a task already, or it went on.
                Ok(_) | Err(EngineError::Refused(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}
