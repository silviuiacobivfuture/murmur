//! What the Human can do with a task now.

use murmur_proto::{Mark, NamedAct, TaskAct, TaskInfo, TaskPart, TaskState};

use crate::text::clean;

/// The commands that do something to a task in this state, from the one table that
/// says who may do what.
pub fn possible(task: &TaskInfo) -> String {
    let key = clean(&task.key);
    let (to, text) = (String::new, String::new);
    let is_foreign = task.marks.contains(&Mark::Foreign) || task.place.asks_first;
    let is_refused = |mark: &Mark| matches!(mark, Mark::Refused { .. });
    let is_refused = task.marks.iter().any(is_refused);
    let is_unmade = |mark: &Mark| matches!(mark, Mark::Refused { unmade: true, .. });
    let is_unmade = task.marks.iter().any(is_unmade);
    let acts: [(&str, NamedAct); 11] = [
        (
            "put-away",
            TaskAct::PutAway {
                task: to(),
                acts: Vec::new(),
            },
        ),
        (
            "allow",
            TaskAct::Allow {
                task: to(),
                text: None,
            },
        ),
        ("finish", TaskAct::Accept { task: to() }),
        (
            "give-back",
            TaskAct::GiveBack {
                task: to(),
                missing: text(),
            },
        ),
        (
            "take-back",
            TaskAct::Stop {
                task: to(),
                why: text(),
            },
        ),
        (
            "move",
            TaskAct::Move {
                task: to(),
                to: match task.state {
                    TaskState::ToDo => TaskState::Later,
                    _ => TaskState::ToDo,
                },
                why: text(),
            },
        ),
        (
            "to-review",
            TaskAct::Finish {
                task: to(),
                result: text(),
                checked: text(),
            },
        ),
        (
            "wait",
            TaskAct::Wait {
                task: to(),
                what: text(),
            },
        ),
        (
            "unclear",
            TaskAct::Unclear {
                task: to(),
                what: text(),
            },
        ),
        (
            "comment",
            TaskAct::Comment {
                task: to(),
                text: text(),
            },
        ),
        (
            "cancel",
            TaskAct::Cancel {
                task: to(),
                why: text(),
            },
        ),
    ];
    let can = |act: &NamedAct| {
        let allowed = act.allowed(task.state);
        allowed.is_some_and(|(who, _)| who.contains(&TaskPart::Human))
    };
    let mut words: Vec<_> = acts
        .iter()
        .filter(|(word, act)| can(act) && (*word != "allow" || is_foreign))
        .filter(|(word, _)| *word != "put-away" || is_refused)
        .filter(|(word, _)| *word == "put-away" || !is_unmade)
        .filter(|(word, _)| *word != "take-back" || task.worker.is_some())
        .map(|(word, _)| *word)
        .collect();
    if task.state == TaskState::ToDo && !is_foreign {
        words.insert(0, "give");
    }
    match words.split_first() {
        None => String::new(),
        Some((first, [])) => format!("What you can do now: `murmur tasks {first} {key}`."),
        Some((first, rest)) => format!(
            "What you can do now: `murmur tasks {first} {key}`, and in the same way {}.",
            rest.join(", ")
        ),
    }
}
