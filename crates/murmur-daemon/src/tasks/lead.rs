//! What the lead is told: what is new, stuck, back or done.

use std::collections::BTreeMap;

use murmur_core::{Address, Label};
use murmur_proto::{ChosenAgent, Mark, Risk, Task, TaskId, TaskState};

use super::{
    chosen,
    tell::{hash, is_by, note_of, said},
};

/// What the lead should know about a task as it is now.
fn for_lead(task: &Task, lead: &Address, chosen: Option<&Label>) -> Option<String> {
    let info = &task.info;
    let is_own = is_by(task, lead);
    let worker = info.worker.as_ref().map(ToString::to_string);
    let worker = worker.unwrap_or_else(|| "somebody".into());
    let has = |mark: &Mark| info.marks.contains(mark);
    let waits = info.marks.iter().find_map(|mark| match mark {
        Mark::Waits { what } if !is_own => Some(what),
        _ => None,
    });
    if has(&Mark::Rewritten) {
        let what = "was changed in Plane by somebody else after the Human allowed it. It waits \
                    until the Human allows it again";
        return Some(what.into());
    }
    if has(&Mark::Foreign) {
        return None;
    }
    if info.place.asks_first && !is_own {
        let risk = info
            .place
            .careful
            .map_or("each task does here", Risk::words);
        return Some(format!("needs the Human's yes before it goes on: {risk}"));
    }
    if let Some(what) = waits {
        return Some(format!("waits for {}", said(what)));
    }
    let failed = info.marks.iter().find_map(|mark| match mark {
        Mark::Error { kind } => Some(kind),
        _ => None,
    });
    match info.state {
        TaskState::Later | TaskState::ToDo if chosen.is_some() && info.worker.is_none() => {
            let agent = chosen?;
            Some(format!(
                "has no worker. In Plane somebody chose {agent} for it"
            ))
        }
        TaskState::Later => None,
        TaskState::ToDo if info.worker.is_some() => {
            let what = format!("was given to {worker}, which is not running");
            has(&Mark::AgentAway).then_some(what)
        }
        TaskState::ToDo if is_own => None,
        TaskState::ToDo => {
            let was_begun = task
                .steps
                .iter()
                .any(|step| step.state == TaskState::InWork);
            Some(match was_begun || !note_of(task).is_empty() {
                true => format!("is in \"To do\" again{}", note_of(task)),
                false => format!("is new and has no worker: {}", said(&info.title)),
            })
        }
        TaskState::InWork if has(&Mark::Silent) => Some(format!(
            "is in work, but {worker} stopped without saying how it stands"
        )),
        TaskState::InWork if has(&Mark::AgentAway) => {
            Some(format!("is in work, but {worker} is not running"))
        }
        TaskState::InWork if failed.is_some() => Some(format!(
            "is in work, but {worker} was stopped by an error: {}",
            said(failed.map_or("", String::as_str))
        )),
        TaskState::InWork if task.rounds >= 2 && !is_own && !info.place.goal => Some(format!(
            "was given back {} times{}",
            task.rounds,
            note_of(task)
        )),
        // Nobody works on a goal itself, so nobody else hears of this.
        TaskState::InWork if task.rounds > 0 && is_complete(task) => Some(format!(
            "came back from the review of the whole. Create a task in it for what is missing, or \
             open one of its tasks again{}",
            note_of(task)
        )),
        TaskState::InWork => None,
        TaskState::Review if info.reviewer.as_ref() == Some(lead) => Some(format!(
            "waits for your review. Result: {}",
            said(&task.result)
        )),
        TaskState::Review if has(&Mark::Silent) => {
            Some("is in review, but the reviewer stopped without saying how it stands".into())
        }
        TaskState::Review if failed.is_some() => Some(format!(
            "is in review, but the reviewer was stopped by an error: {}",
            said(failed.map_or("", String::as_str))
        )),
        TaskState::Review => {
            has(&Mark::AgentAway).then(|| "waits for a reviewer that is not running".into())
        }
        TaskState::Done | TaskState::Cancelled if is_own => None,
        TaskState::Done => Some(format!("is done. Result: {}", said(&task.result))),
        TaskState::Cancelled => Some(format!("was cancelled{}", note_of(task))),
    }
}

/// Of a goal: whether all its tasks are done.
fn is_complete(goal: &Task) -> bool {
    goal.info.place.parts.is_some_and(|(done, all)| done >= all)
}

/// Whether work on a task was taken up twice for nothing: it came back twice, or whoever
/// had it stopped.
fn was_hard(task: &Task) -> bool {
    let mut steps = task
        .steps
        .iter()
        .skip_while(|step| step.state != TaskState::InWork);
    task.rounds >= 2 || steps.any(|step| step.state == TaskState::ToDo && !step.note.is_empty())
}

/// Asked once with the end of a goal in which something went wrong. What comes of it is
/// only a proposal, which counts with the Human's yes.
fn lesson(goal: &Task, all: &[Task]) -> String {
    if !goal.info.place.goal || goal.info.state != TaskState::Done {
        return String::new();
    }
    let is_part = |task: &&Task| task.info.place.part_of.as_ref() == Some(&goal.info.key);
    let hard = all.iter().filter(is_part).filter(|task| was_hard(task));
    let mut hard: Vec<_> = hard.map(|task| task.info.key.as_str()).collect();
    if goal.rounds > 0 {
        hard.push(&goal.info.key);
    }
    if hard.is_empty() {
        return String::new();
    }
    format!(
        ". Work was done twice in {}. Would one sentence in the text of the room have avoided \
         that? If so, propose it with `context_propose`. If nothing comes to mind, do nothing",
        hard.join(", ")
    )
}

/// What is different from what the lead knows, and what it knows then.
pub(super) fn news(
    tasks: &[Task],
    known: &[(TaskId, u64)],
    lead: &Address,
    chosen: &[ChosenAgent],
) -> (Vec<String>, Vec<(TaskId, u64)>) {
    let known: BTreeMap<_, _> = known.iter().map(|(id, hash)| (id, *hash)).collect();
    let (mut lines, mut told) = (Vec::new(), Vec::new());
    for (id, task) in tasks
        .iter()
        .filter_map(|task| Some((task.id.as_ref()?, task)))
    {
        let before = known.get(id).copied();
        // Those that ended before it led are no news.
        if before.is_none() && !task.info.state.is_open() {
            continue;
        }
        let what = for_lead(task, lead, chosen::of(chosen, task));
        let now = what.as_deref().map_or(0, hash);
        if let Some(what) = what.filter(|_| before != Some(now)) {
            let lesson = lesson(task, tasks);
            lines.push(format!("{} {what}{lesson}", task.info.key));
        }
        told.push((id.clone(), now));
    }
    (lines, told)
}
