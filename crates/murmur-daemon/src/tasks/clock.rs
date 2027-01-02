//! What only time and the phase of a project tell an agent: that its task takes longer
//! than expected, that it is due soon, or that it is its turn to test.
//!
//! Each of these has a token, which depends on what it is about: the task, its due date,
//! the phase. An agent hears a token once, so nothing is said again without something new.

use murmur_core::Address;
use murmur_proto::{GateSet, MayTest, ProjectPace, Task, TaskState, WorkPhase, day_of, long};

use super::{pace::threads, tell::hash};

/// Older ones are about what is over.
const MAX_TOKENS: usize = 60;

/// What an agent hears, if it did not hear it yet.
#[derive(Default)]
struct Said(Vec<(u64, String)>);

impl Said {
    fn say(&mut self, token: &str, line: String) {
        self.0.push((hash(token), line));
    }
}

fn of_time(said: &mut Said, task: &Task, is_mine: bool, now: u64) {
    let (info, time) = (&task.info, &task.info.place.time);
    let (key, id) = (&info.key, format!("{:?}", task.id));
    let whose = match (is_mine, &info.worker) {
        (false, Some(worker)) => format!(" {worker} has it."),
        (false, None) => " No agent has it.".into(),
        (true, _) => String::new(),
    };
    let what = match is_mine {
        true => "Bring it to an end, or say with `waiting` what holds you up.",
        false => "Make it smaller, give it to somebody who is free, or move the day.",
    };
    if let Some(due) = time.due {
        let day = day_of(due);
        if time.is_late(now) {
            let late = long(now.saturating_sub(due));
            said.say(
                &format!("late {id} {due}"),
                format!("{key} is late: it was due on {day}, {late} ago.{whose} {what}"),
            );
        } else if time.is_nearly_late(now) {
            let left = long(due - now);
            said.say(
                &format!("soon {id} {due}"),
                format!("{key} is nearly late: it is due on {day}, in {left}.{whose} {what}"),
            );
        }
    }
    if is_mine
        && info.state == TaskState::InWork
        && time.is_over(now)
        && let Some(expected) = time.expected()
    {
        let spent = time.spent_until(now);
        said.say(
            &format!("over {id} {expected}"),
            format!(
                "{key} was in work for {}, and {} was expected. {what}",
                long(spent.work + spent.test),
                long(expected)
            ),
        );
    }
}

/// How much of the processor tests may use, in words that help with a command.
pub(super) fn limit(pace: &ProjectPace, may: MayTest) -> String {
    let percent = match may {
        MayTest::Turn => pace.rule.share(),
        _ => pace.rule.processor,
    };
    format!(
        "Use at most {percent} percent of the processor, which is {} threads here",
        threads(percent)
    )
}

fn of_phase(said: &mut Said, pace: &ProjectPace, tasks: &[&Task], me: &Address) {
    let (project, since) = (&pace.project, pace.since);
    let mine = |state| {
        tasks.iter().filter(move |task| {
            let who = match state {
                TaskState::Review => &task.info.reviewer,
                _ => &task.info.worker,
            };
            task.info.project == *project && task.info.state == state && who.as_ref() == Some(me)
        })
    };
    let written = |task: &&&Task| task.info.place.time.written.is_some();
    let keys = |tasks: Vec<&&Task>| {
        let keys: Vec<_> = tasks.iter().map(|task| task.info.key.as_str()).collect();
        keys.join(", ")
    };
    let to_test = keys(mine(TaskState::InWork).filter(written).collect());
    let to_write = keys(
        mine(TaskState::InWork)
            .filter(|task| !written(task))
            .collect(),
    );
    let to_review = keys(mine(TaskState::Review).collect());
    let has_work = [&to_test, &to_write, &to_review]
        .iter()
        .any(|keys| !keys.is_empty());
    let may = pace.may_test(me);
    match pace.phase {
        _ if may == MayTest::Free => {}
        WorkPhase::Test if may == MayTest::Turn && has_work => {
            let all = [&to_review, &to_test, &to_write];
            let all: Vec<_> = all.into_iter().filter(|keys| !keys.is_empty()).collect();
            let all: Vec<_> = all.into_iter().map(String::as_str).collect();
            let all = all.join(", ");
            said.say(
                &format!("turn {project} {since} {all}"),
                format!(
                    "{project} is in its test phase, and it is your turn to test: {all}. {}. \
                     Say `finished` or what you decide as soon as you know it, since others wait.",
                    limit(pace, may)
                ),
            );
        }
        WorkPhase::Test if has_work => said.say(
            &format!("wait {project} {since}"),
            format!(
                "{project} is in its test phase now, and others test first. Run no tests. murmur \
                 tells you when it is your turn."
            ),
        ),
        WorkPhase::Write if may.is_yes() && !to_test.is_empty() => said.say(
            &format!("may {project} {to_test}"),
            format!(
                "Few agents write in {project} now, so you can test {to_test}. {}. Then say \
                 `finished`.",
                limit(pace, may)
            ),
        ),
        // Before the first change nobody heard of another phase.
        WorkPhase::Write if since > 0 && !to_write.is_empty() => said.say(
            &format!("write {project} {since}"),
            format!("{project} is in its phase Write now. Go on with {to_write}."),
        ),
        _ => {}
    }
}

/// The Human changed what counts for one task.
fn of_gates(said: &mut Said, task: &Task) {
    for gate in &task.info.place.gates {
        let (key, check) = (&task.info.key, gate.check.word());
        let words = match gate.set {
            GateSet::On => format!("turned \"{check}\" on for {key}"),
            GateSet::Off => format!("turned \"{check}\" off for {key}, so do not do it"),
            GateSet::Once => format!("lets {key} pass \"{check}\" once, so do not do it now"),
        };
        let token = format!("gate {:?} {:?}", task.id, gate);
        said.say(&token, format!("The Human {words}."));
    }
}

/// What this agent does not know yet, and which tokens it knows afterwards.
pub(super) fn news(
    paces: &[ProjectPace],
    tasks: &[Task],
    known: &[u64],
    (me, leads): (&Address, bool),
    now: u64,
) -> (Vec<String>, Vec<u64>) {
    let mut said = Said::default();
    let open = tasks
        .iter()
        .filter(|task| task.info.state.is_open() && task.info.state != TaskState::Later);
    let open: Vec<_> = open.collect();
    for pace in paces {
        of_phase(&mut said, pace, &open, me);
    }
    for task in &open {
        let is_mine = match task.info.state {
            TaskState::InWork => task.info.worker.as_ref() == Some(me),
            TaskState::Review => task.info.reviewer.as_ref() == Some(me),
            _ => false,
        };
        if is_mine || leads {
            of_time(&mut said, task, is_mine, now);
            of_gates(&mut said, task);
        }
    }
    let mut all: Vec<u64> = known.to_vec();
    let mut lines = Vec::new();
    for (token, line) in said.0 {
        if !all.contains(&token) {
            all.push(token);
            lines.push(line);
        }
    }
    let old = all.len().saturating_sub(MAX_TOKENS);
    all.drain(..old);
    (lines, all)
}

#[cfg(test)]
mod tests;
