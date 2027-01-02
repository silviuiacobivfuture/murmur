//! What follows for a task as time goes by: who is away, who said nothing, who
//! can review it. It only looks, and the daemon acts on it.

use murmur_core::Address;
use murmur_proto::{Check, FlowRules, Language, Mark, Task, TaskPart, TaskState};

use super::notes;

/// A worker that is away for this long gives its task back.
pub const BACK_MILLIS: u64 = 30 * 60 * 1000;
/// An agent that ended its turn may still be about to say something.
pub const SILENT_MILLIS: u64 = 60 * 1000;

/// What an agent does, as far as its task is concerned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    Working,
    Idle,
    /// It ended its turn without a word, although it was reminded. `since` is when,
    /// and it lasts until the agent acts on a task.
    Silent,
    /// Its Claude ended, or its machine cannot be reached.
    Away,
    /// It waits for an answer of the Human.
    Asks,
    /// The last turn ended with this kind of error.
    Failed(String),
    /// The Human stopped its last turn.
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSeen {
    pub look: Look,
    /// In Unix milliseconds.
    pub since: u64,
    /// It still has the role, and the project of the task.
    pub fits: bool,
}

/// What is known about everybody who has to do with a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub worker: Option<AgentSeen>,
    pub reviewer: Option<AgentSeen>,
    /// Who could review it now, best first. The lead comes last.
    pub reviewers: Vec<Address>,
    /// Of a goal: who worked on one of its tasks, so that they cannot review it.
    pub barred: Vec<Address>,
    /// Of its project.
    pub rules: FlowRules,
    /// Of the room's tasks, for what murmur says about this one.
    pub language: Language,
    /// This machine was on the network long enough to judge others.
    pub is_sure: bool,
    /// The message with it was refused.
    pub refused: bool,
    /// When an agent counts as away, in milliseconds.
    pub missing: u64,
    /// See `BACK_MILLIS`.
    pub back: u64,
    /// See `SILENT_MILLIS`.
    pub silent: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Due {
    Mark(Mark),
    /// It goes back to To do. Its worker may still get it again.
    Back(String),
    /// Its worker will not come back to it.
    Free(String),
    /// Somebody else has to review it.
    Review(Address),
}

/// Nobody who ever worked on a task reviews it.
pub fn may_review(task: &Task, agent: &Address) -> bool {
    let is_worker = task.info.worker.as_ref() == Some(agent);
    // Murmur writes that an agent began, in the name of that agent.
    let has_worked = task.steps.iter().any(|step| {
        let is_work = step.part == TaskPart::Worker
            || (step.part == TaskPart::Murmur && step.state == TaskState::InWork);
        is_work && step.by.as_ref() == Some(agent)
    });
    !is_worker && !has_worked
}

fn is_away(agent: &AgentSeen, seen: &Seen, now: u64, limit: u64) -> bool {
    agent.look == Look::Away && seen.is_sure && agent.since.saturating_add(limit) <= now
}

/// What to do about a task now, and the marks that only time shows.
pub fn due(task: &Task, now: u64, seen: &Seen) -> Vec<Due> {
    if seen.rules.is_off() {
        return Vec::new();
    }
    let mut all = follows(task, now, seen);
    if !seen.rules.has(Check::Reminders) {
        all.retain(|due| *due != Due::Mark(Mark::Silent));
    }
    all
}

fn follows(task: &Task, now: u64, seen: &Seen) -> Vec<Due> {
    match task.info.state {
        TaskState::ToDo => match (&task.info.worker, &seen.worker) {
            (Some(name), Some(worker)) if worker.fits && seen.refused => {
                vec![Due::Free(notes::refused(&name.agent, seen.language))]
            }
            (Some(name), Some(worker)) if !worker.fits => {
                vec![Due::Free(notes::left(&name.agent, seen.language))]
            }
            (Some(name), None) => vec![Due::Free(notes::left(&name.agent, seen.language))],
            (Some(_), Some(worker)) if is_away(worker, seen, now, seen.missing) => {
                vec![Due::Mark(Mark::AgentAway)]
            }
            _ => Vec::new(),
        },
        TaskState::InWork => in_work(task, now, seen),
        TaskState::Review => in_review(task, now, seen),
        TaskState::Later | TaskState::Done | TaskState::Cancelled => Vec::new(),
    }
}

fn in_work(task: &Task, now: u64, seen: &Seen) -> Vec<Due> {
    // Somebody began it in Plane, and murmur knows nobody to look at.
    let Some(name) = &task.info.worker else {
        return Vec::new();
    };
    let Some(worker) = seen.worker.as_ref().filter(|worker| worker.fits) else {
        return vec![Due::Back(notes::left(&name.agent, seen.language))];
    };
    let has_said = task
        .info
        .marks
        .iter()
        .any(|mark| matches!(mark, Mark::Waits { .. } | Mark::Rewritten))
        || task.info.place.asks_first;
    // Whoever wrote it may rest until it is their turn to test.
    let has_written = task.info.place.time.written.is_some();
    let mark = match &worker.look {
        Look::Away if is_away(worker, seen, now, seen.back) => {
            return vec![Due::Back(notes::was_away(&name.agent, seen.language))];
        }
        Look::Away if is_away(worker, seen, now, seen.missing) => Mark::AgentAway,
        Look::Asks => Mark::AsksYou,
        Look::Failed(kind) => Mark::Error { kind: kind.clone() },
        Look::Interrupted => Mark::Interrupted,
        Look::Idle if !has_said && !has_written => {
            // It cannot say anything about a task that it only got since.
            let since = worker.since.max(task.info.since);
            match since.saturating_add(seen.silent) <= now {
                true => Mark::Silent,
                false => return Vec::new(),
            }
        }
        // Another task may have come since.
        Look::Silent if !has_said && worker.since >= task.info.since => Mark::Silent,
        Look::Idle | Look::Silent | Look::Away | Look::Working => return Vec::new(),
    };
    vec![Due::Mark(mark)]
}

/// Why a reviewer does not go on. Only what it surely knows counts: a message
/// with the task may still wait for the Human.
fn stopped(task: &Task, reviewer: &AgentSeen) -> Option<Mark> {
    if reviewer.since < task.info.since {
        return None;
    }
    match &reviewer.look {
        Look::Asks => Some(Mark::AsksYou),
        Look::Failed(kind) => Some(Mark::Error { kind: kind.clone() }),
        Look::Interrupted => Some(Mark::Interrupted),
        Look::Silent => Some(Mark::Silent),
        Look::Idle | Look::Away | Look::Working => None,
    }
}

fn in_review(task: &Task, now: u64, seen: &Seen) -> Vec<Due> {
    // Only the Human can finish it. The reviewer looks at it first.
    let rules = &seen.rules;
    let is_theirs = rules.has(Check::YouFinish) || task.info.place.is_yours();
    let is_yours = is_theirs && !task.proof.points.is_empty();
    let may_review =
        |task, agent: &Address| may_review(task, agent) && !seen.barred.contains(agent);
    if is_yours || !rules.has(Check::Review) || task.rounds >= rules.most_rounds {
        return vec![Due::Mark(Mark::NeedsFinish)];
    }
    let present = task.info.reviewer.as_ref().zip(seen.reviewer.as_ref());
    let present = present.filter(|(name, one)| one.fits && may_review(task, name));
    let is_missing = present.is_some_and(|(_, one)| is_away(one, seen, now, seen.missing));
    if let Some((_, reviewer)) = present.filter(|_| !is_missing) {
        let mark = stopped(task, reviewer).map(Due::Mark);
        return mark.into_iter().collect();
    }
    let mut others = seen.reviewers.iter();
    let other =
        others.find(|one| task.info.reviewer.as_ref() != Some(*one) && may_review(task, one));
    match other {
        Some(other) => vec![Due::Review(other.clone())],
        None if is_missing => vec![Due::Mark(Mark::AgentAway)],
        None => vec![Due::Mark(Mark::NeedsFinish)],
    }
}
