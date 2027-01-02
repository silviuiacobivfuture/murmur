//! The time of tasks for a terminal: when one is due, where its time went, and which
//! checks ran on which commit.

use murmur_proto::{FLOW_DAYS, FlowTime, Priority, SpentOn, TaskInfo, day_of, long};

use crate::{
    look::{Look, Tone},
    text::{clean, count, indent},
};

/// "Written, not tested", and how late it is. For one line in a list.
pub fn short(look: &Look, task: &TaskInfo) -> Vec<String> {
    let time = &task.place.time;
    let mut all = Vec::new();
    if time.written.is_some() {
        all.push("written, not tested".into());
    }
    // Only these two change what anybody does next.
    match task.place.priority {
        Priority::Urgent if task.state.is_open() => all.push("urgent".into()),
        Priority::High if task.state.is_open() => all.push("high priority".into()),
        _ => {}
    }
    let now = look.now();
    if let Some(due) = time.due.filter(|_| task.state.is_open()) {
        let day = day_of(due);
        all.push(match time.is_late(now) {
            true => format!("late, due {day}"),
            false => format!("due {day}"),
        });
    }
    all
}

pub fn time(look: &Look, task: &TaskInfo) -> String {
    let time = &task.place.time;
    let now = look.now();
    let mut lines = Vec::new();
    if let Some(written) = time.written {
        let commit = time.commit.as_deref().map(clean);
        let commit = commit.map_or_else(String::new, |commit| format!(", commit {commit}"));
        lines.push(format!(
            "Written, not tested, for {}{commit}",
            look.since(written)
        ));
    }
    if let Some(due) = time.due {
        let left = match due.checked_sub(now) {
            _ if !task.state.is_open() => String::new(),
            Some(left) if time.is_nearly_late(now) => format!(", nearly late: {} left", long(left)),
            Some(left) => format!(", {} left", long(left)),
            None => format!(", late for {}", long(now - due)),
        };
        lines.push(format!("Due on {}{left}", day_of(due)));
    }
    if let Some(start) = time.start {
        lines.push(format!("Started on {}", day_of(start)));
    }
    if let Some(expect) = time.expect {
        let size = time.estimate.as_ref();
        let size = size.map_or_else(String::new, |one| {
            format!(", {} in Plane", clean(&one.word))
        });
        lines.push(format!("Should take {}{size}", long(expect)));
    }
    let spent = time.spent_until(now);
    let parts = SpentOn::ALL.into_iter().filter(|on| spent.on(*on) > 0);
    let parts: Vec<_> = parts
        .map(|on| format!("{} {}", on.word(), long(spent.on(on))))
        .collect();
    if !parts.is_empty() {
        lines.push(format!("Time so far: {}", parts.join(", ")));
    }
    let lines = lines.iter().map(|line| indent(line, 2, look.width));
    lines.collect::<String>() + &super::gate::lines(look, &task.place)
}

/// The checks that agents ran, and on which commit.
pub fn checks(look: &Look, task: &TaskInfo) -> String {
    let lines = task.place.time.checks.iter().map(|run| {
        let (command, commit) = (clean(&run.command), clean(&run.commit));
        let how = if run.passed { "passed" } else { "failed" };
        let seen = match run.seen {
            true => "murmur saw it",
            false => "its agent says so",
        };
        let words = format!("`{command}` {how} on {commit}, {seen}");
        indent(&words, 2, look.width)
    });
    lines.collect()
}

/// Where the time of a project went.
pub fn sums(look: &Look, time: &FlowTime) -> String {
    let tasks = count(time.tasks, "task", "tasks");
    let title = format!("Where the time went ({tasks}, last {FLOW_DAYS} days)");
    let mut text = look.heading(&title);
    for on in SpentOn::ALL {
        let words = format!("{}: {}", on.word(), long(time.spent.on(on)));
        text += &indent(&words, 2, look.width);
    }
    if let Some(loss) = &time.loss {
        let words = format!(
            "Largest loss: {} That is {} percent of all the time.",
            loss.words, loss.percent
        );
        let words = indent(&words, 2, look.width);
        text += &look.paint(Tone::Warn, words.trim_end_matches('\n'));
        text.push('\n');
        text += &indent(&loss.fix, 2, look.width);
    }
    text
}
