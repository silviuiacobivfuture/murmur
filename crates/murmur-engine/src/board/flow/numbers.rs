//! How long tasks take, and how many are done. There is no number about an agent here.

use std::collections::BTreeMap;

use murmur_proto::{FLOW_DAYS, FLOW_ENOUGH, FlowTime, Task, TaskPart, TaskState, Trend};

use super::{DAY, entered};

/// How long it was in a state, over all rounds. `None` if it never was.
pub(super) fn spent(task: &Task, state: TaskState) -> Option<u64> {
    let pairs = task.steps.iter().zip(task.steps.iter().skip(1));
    let mut pairs = pairs.filter(|(step, _)| step.state == state).peekable();
    pairs.peek()?;
    Some(
        pairs
            .map(|(step, next)| next.at.saturating_sub(step.at))
            .sum(),
    )
}

/// Says of each open task how long work usually takes in its project.
pub fn set_usual(tasks: &mut [Task]) {
    let mut took: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    let done = tasks.iter().filter(|task| {
        task.info.state == TaskState::Done && !task.info.place.goal && !task.steps.is_empty()
    });
    for task in done {
        took.entry(task.info.project.clone())
            .or_default()
            .extend(spent(task, TaskState::InWork));
    }
    let usual = |project: &String| median(took.get(project)?.iter().copied());
    for task in tasks.iter_mut() {
        if task.info.state.is_open() && !task.info.place.goal {
            task.info.place.time.usual = usual(&task.info.project);
        }
    }
}

/// Where the time of a project went, over what is open and what was done lately.
pub(super) fn time(work: &[&Task], done: &[&Task], now: u64) -> Option<FlowTime> {
    let open = work.iter().filter(|task| task.info.state.is_open());
    let all = open.chain(done);
    FlowTime::of(all.map(|task| task.info.place.time.spent_until(now)))
}

/// `None` if there are too few to say so.
pub(super) fn median(values: impl Iterator<Item = u64>) -> Option<u64> {
    let mut values: Vec<_> = values.collect();
    values.sort_unstable();
    (values.len() >= FLOW_ENOUGH).then(|| values[values.len() / 2])
}

pub(super) fn trend(done: &[&Task], came_back: usize, now: u64) -> Option<Trend> {
    if done.len() < FLOW_ENOUGH {
        return None;
    }
    let mut days = vec![0; FLOW_DAYS];
    for task in done {
        let ago = now.saturating_sub(entered(task)) / DAY;
        let ago = usize::try_from(ago).unwrap_or(usize::MAX);
        if let Some(day) = FLOW_DAYS
            .checked_sub(ago.saturating_add(1))
            .and_then(|day| days.get_mut(day))
        {
            *day += 1;
        }
    }
    let took = done.iter().filter_map(|task| {
        let mut steps = task.steps.iter();
        let begun = steps.find(|step| step.state == TaskState::InWork)?;
        Some(entered(task).saturating_sub(begun.at))
    });
    let reviewed = done.iter().filter(|task| {
        task.steps
            .iter()
            .any(|step| step.state == TaskState::Review)
    });
    let reviewed: Vec<_> = reviewed.collect();
    let at_once = reviewed.iter().filter(|task| task.rounds == 0).count();
    Some(Trend {
        done: days,
        median_ms: median(took),
        you_ms: median(done.iter().filter_map(|task| waited_for_you(task))),
        first_try_percent: (reviewed.len() >= FLOW_ENOUGH)
            .then(|| u8::try_from(at_once * 100 / reviewed.len()).unwrap_or(100)),
        came_back,
    })
}

/// From the last time that agents had done their part until the Human finished it.
/// `None` if somebody else did, or if it was in Plane.
fn waited_for_you(task: &Task) -> Option<u64> {
    let done = task
        .steps
        .iter()
        .rposition(|step| step.state == TaskState::Done)?;
    let (before, rest) = task.steps.split_at(done);
    let done = rest.first()?;
    let is_human = done.part == TaskPart::Human && done.note.is_empty();
    let last = before
        .last()
        .filter(|last| last.state == TaskState::Review)?;
    is_human.then(|| done.at.saturating_sub(last.at))
}
