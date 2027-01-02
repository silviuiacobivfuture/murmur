//! What an agent reads about time: how late it is, how its tasks stand against that, how
//! old it is what it reads, and whether it may run tests now.
//!
//! murmur cannot hold back what an agent runs. So all of this only says it.

use murmur_core::Address;
use murmur_proto::{
    MayTest, ProjectPace, STALE_MILLIS, SpentOn, Status, TaskInfo, TaskState, day_of, long,
};

use crate::{frame, room_text::work_of, text};

/// How long ago, in words. Nothing that another clock wrote is from the future.
fn ago(at: u64, now: u64) -> String {
    format!("{} ago", long(now.saturating_sub(at)))
}

/// What is known of the time of a task. `now`: `None` for a text that is compared with an
/// older one, which must not change only because time goes by.
pub(crate) fn of_task(info: &TaskInfo, now: Option<u64>) -> String {
    let time = &info.place.time;
    let mut out = String::new();
    if time.written.is_some() {
        out += ", written and not tested";
    }
    let Some(now) = now.filter(|_| info.state.is_open()) else {
        if let Some(due) = time.due.filter(|_| info.state.is_open()) {
            out += &format!(", due {}", day_of(due));
        }
        return out;
    };
    let spent = time.spent_until(now);
    let worked = spent.work + spent.test;
    if worked > 0 {
        out += &format!(", in work for {}", long(worked));
    }
    if let Some((what, since)) = time.now.filter(|(what, _)| *what != SpentOn::Work) {
        let what = match what {
            SpentOn::Waiting => "waits",
            SpentOn::Test => "waits for its tests",
            SpentOn::Review => "in review",
            SpentOn::You => "waits for the Human",
            SpentOn::Work => "in work",
        };
        out += &format!(", {what} since {}", long(now.saturating_sub(since)));
    }
    if let Some(expect) = time.expect {
        out += &format!(", {} expected", long(expect));
    } else if let Some(usual) = time.usual {
        out += &format!(", {} is usual", long(usual));
    }
    if time.is_over(now) {
        out += ", LONGER THAN EXPECTED";
    }
    if let Some(due) = time.due {
        out += &format!(", due {}", day_of(due));
        out += &match due.checked_sub(now) {
            Some(left) if time.is_nearly_late(now) => format!(" in {}, NEARLY LATE", long(left)),
            Some(left) => format!(" in {}", long(left)),
            None => format!(", LATE since {}", long(now - due)),
        };
    }
    out += &format!(", last news {}", ago(info.since, now));
    if is_old(info, now) {
        out += ", which is old: ask before you rely on it";
    }
    out
}

fn is_old(info: &TaskInfo, now: u64) -> bool {
    let is_active = matches!(info.state, TaskState::InWork | TaskState::Review);
    is_active && now.saturating_sub(info.since) > STALE_MILLIS
}

/// The tasks that an agent works on or reviews now.
fn mine<'a>(status: &'a Status, me: &Address) -> impl Iterator<Item = &'a TaskInfo> {
    let is_mine = |task: &&TaskInfo| match task.state {
        TaskState::InWork => task.worker.as_ref() == Some(me),
        TaskState::Review => task.reviewer.as_ref() == Some(me),
        _ => false,
    };
    let mine = status.tasks.iter().filter(is_mine);
    let mine = mine.filter(|task| !status.settings.is_free(&task.project));
    mine.take(3)
}

/// What makes the time worth a new line: another step, another limit, or one that is over.
pub(crate) fn signs(status: &Status, me: &Address, now: u64) -> String {
    let of = |task: &TaskInfo| {
        let time = &task.place.time;
        let step = time.now.map(|(step, _)| step);
        let limits = (time.due, time.expect);
        let over = (
            time.is_over(now),
            time.is_nearly_late(now),
            time.is_late(now),
        );
        format!(
            "{} {step:?} {limits:?} {over:?} {}",
            task.key,
            is_old(task, now)
        )
    };
    mine(status, me).map(of).collect::<Vec<_>>().join("; ")
}

/// How the tasks of an agent stand in time. Empty if it has none open.
pub(crate) fn of_turn(status: &Status, me: &Address, now: u64) -> String {
    let lines: Vec<_> = mine(status, me)
        .map(|task| format!(" {}{}.", frame::key(&task.key), of_task(task, Some(now))))
        .collect();
    match lines.is_empty() {
        true => String::new(),
        false => format!("It is {}.{}\n", text::utc(now), lines.concat()),
    }
}

/// How many threads of this machine are that part of its processor.
fn threads(percent: u8) -> usize {
    let all = std::thread::available_parallelism().map_or(1, usize::from);
    (all * usize::from(percent) / 100).max(1)
}

/// What an agent may do about tests in a project now.
pub(crate) fn may_test(pace: &ProjectPace, me: &Address) -> String {
    let key = frame::key(&pace.project);
    let may = pace.may_test(me);
    let percent = match may {
        MayTest::Turn => pace.rule.share(),
        _ => pace.rule.processor,
    };
    let limit = format!(
        "Use at most {percent} percent of the processor, which is {} threads here.",
        threads(percent)
    );
    match may {
        MayTest::Free => format!("You may run tests in {key} when you want."),
        MayTest::Yes => format!("You may run tests in {key} now, since few agents write. {limit}"),
        MayTest::Turn => {
            format!("{key} is in its test phase, and it is your turn to test. {limit}")
        }
        MayTest::Quiet => format!(
            "Run no tests, builds or servers in {key} now, since many agents write. Write the code \
             and its tests, commit, and call `task_move` with `written`. Then you can begin the \
             next task. murmur tells you when you can test."
        ),
        MayTest::NotYet => format!(
            "{key} is in its test phase, and others test first. Run no tests, and begin no new \
             task. murmur tells you when it is your turn."
        ),
    }
}

/// The pace of the project that an agent works in. `None` where it is free.
pub(crate) fn pace_of<'a>(status: &'a Status, me: &Address) -> Option<&'a ProjectPace> {
    let own = work_of(&status.settings, me)?;
    if own.roles.is_empty() || !status.settings.tasks {
        return None;
    }
    let pace = status.settings.pace_of(own.project.as_deref()?)?;
    pace.rule.on.then_some(pace)
}

/// A part of what an agent always knows, see `room_text`. Without numbers that change.
pub(crate) fn part(status: &Status, me: &Address) -> Option<String> {
    let may = may_test(pace_of(status, me)?, me);
    Some(format!(
        "{may} Call `task_check` before each check: it says whether the same one passed on this \
         commit already."
    ))
}

#[cfg(test)]
mod tests;
