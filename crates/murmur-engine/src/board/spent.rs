//! Where the time of a task went, from its steps.

use murmur_proto::{Spent, SpentOn, TaskPart, TaskState};

use super::{
    state::{Fold, Step},
    text::{ALLOWED, Did, GOES_ON, PROVEN, WAITS, WRITTEN},
};

/// How it stands between two steps.
#[derive(Debug, Clone, Copy)]
struct Stand {
    since: u64,
    state: TaskState,
    is_written: bool,
    /// Its reviewer said what it tried, and the Human finishes it.
    is_proven: bool,
    /// It waits for something else.
    waits: bool,
}

impl Stand {
    /// `None` while nobody has anything to do with it.
    fn on(&self) -> Option<SpentOn> {
        Some(match self.state {
            TaskState::Later | TaskState::Done | TaskState::Cancelled => return None,
            _ if self.waits => SpentOn::Waiting,
            TaskState::ToDo => SpentOn::Waiting,
            TaskState::InWork if self.is_written => SpentOn::Test,
            TaskState::InWork => SpentOn::Work,
            TaskState::Review if self.is_proven => SpentOn::You,
            TaskState::Review => SpentOn::Review,
        })
    }

    /// What the time before a step was, now that it is known how it ended.
    fn until(&self, step: &Step) -> Option<SpentOn> {
        let on = self.on()?;
        let is_allowed = step.did == Did::Other(ALLOWED) && self.state != TaskState::Review;
        let is_finished = self.state == TaskState::Review
            && step.state == TaskState::Done
            && step.part == TaskPart::Human;
        Some(match is_allowed || is_finished {
            true => SpentOn::You,
            false => on,
        })
    }
}

impl Fold {
    /// All that is over, and what goes on since when.
    pub(super) fn spent(&self) -> (Spent, Option<(SpentOn, u64)>) {
        let mut spent = Spent::default();
        let mut stand: Option<Stand> = None;
        for step in &self.steps {
            if let Some(before) = &stand
                && let Some(on) = before.until(step)
            {
                spent.add(on, step.at.saturating_sub(before.since));
            }
            let before = stand.filter(|before| before.state == step.state);
            let keeps = |is: fn(&Stand) -> bool| before.as_ref().is_some_and(is);
            let did = |what| step.did == Did::Other(what);
            stand = Some(Stand {
                since: step.at,
                state: step.state,
                is_written: did(WRITTEN) || keeps(|one| one.is_written),
                is_proven: did(PROVEN) || keeps(|one| one.is_proven),
                waits: did(WAITS) || (keeps(|one| one.waits) && !did(GOES_ON) && !did(WRITTEN)),
            });
        }
        let now = stand.and_then(|stand| Some((stand.on()?, stand.since)));
        (spent, now)
    }
}
