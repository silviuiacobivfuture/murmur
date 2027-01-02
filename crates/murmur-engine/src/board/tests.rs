use murmur_core::{MachineId, Timestamp};
use murmur_proto::{
    AgentRef, Author, EntryId, Finisher, FlowRules, Language, Level, Mark, Priority, Task, TaskAct,
    TaskDraft, TaskEntry, TaskId, TaskInfo, TaskPart, TaskState, TriedPoint,
};

use super::{
    AgentSeen, BACK_MILLIS, Due, Look, SILENT_MILLIS, Seen, due, may_review,
    people::People,
    state::{Fate, Fold},
};
use crate::members::Moment;

mod due;

const DESK: MachineId = MachineId([1; 32]);
const LAPTOP: MachineId = MachineId([2; 32]);

fn at(author: MachineId, millis: u64) -> Moment {
    (Timestamp { millis, counter: 0 }, author, millis)
}

fn agent(machine: MachineId, name: &str) -> AgentRef {
    let agent = name.parse().unwrap();
    AgentRef { machine, agent }
}

fn by(name: &str) -> Author {
    Author::Agent(name.parse().unwrap())
}

fn draft() -> TaskDraft {
    TaskDraft {
        title: "Customers can pay by card".into(),
        why: "Many give up.".into(),
        done_when: "A card is charged.".into(),
        not: String::new(),
    }
}

fn entry(by: Author, act: TaskAct) -> TaskEntry {
    TaskEntry {
        by,
        saw: None,
        sure: false,
        after: None,
        murmur: false,
        text: None,
        free: false,
        act,
    }
}

/// `lead` on the desk leads, `api` on the laptop works and `eye` there reviews.
fn people() -> People {
    let mut people = People::default();
    people
        .choices
        .add(at(DESK, 1), DESK, &"lead".parse().unwrap());
    people
}

fn in_state(state: TaskState, by_agent: bool) -> Fold {
    Fold {
        state: Some(state),
        worker: Some(agent(LAPTOP, "api")),
        reviewer: Some(agent(LAPTOP, "eye")),
        by_agent,
        ..Fold::default()
    }
}

/// One of each kind, except a report from the machine that asks Plane.
fn acts() -> Vec<TaskAct> {
    let task = || {
        TaskId::New(EntryId {
            author: DESK,
            sequence: 1,
        })
    };
    let text = || "x".to_owned();
    vec![
        TaskAct::New {
            team: None,
            project: None,
            draft: draft(),
            module: None,
            later: false,
        },
        TaskAct::Edit {
            task: task(),
            draft: draft(),
        },
        TaskAct::Give {
            task: task(),
            to: agent(LAPTOP, "db"),
            note: text(),
        },
        TaskAct::Begin { task: task() },
        TaskAct::Finish {
            task: task(),
            result: text(),
            checked: text(),
        },
        TaskAct::GiveBack {
            task: task(),
            missing: text(),
        },
        TaskAct::Accept { task: task() },
        TaskAct::Proof {
            task: task(),
            tried: vec![text()],
            points: Vec::new(),
            text: None,
        },
        TaskAct::Wait {
            task: task(),
            what: text(),
        },
        TaskAct::Stop {
            task: task(),
            why: text(),
        },
        TaskAct::Review {
            task: task(),
            by: agent(LAPTOP, "other"),
        },
        TaskAct::Move {
            task: task(),
            to: TaskState::ToDo,
            why: text(),
        },
        TaskAct::Move {
            task: task(),
            to: TaskState::Later,
            why: text(),
        },
        TaskAct::Cancel {
            task: task(),
            why: text(),
        },
        TaskAct::Unclear {
            task: task(),
            what: text(),
        },
        TaskAct::Allow {
            task: task(),
            text: None,
        },
        TaskAct::Written {
            task: task(),
            what: text(),
            commit: None,
        },
        TaskAct::Ran {
            task: task(),
            command: text(),
            commit: text(),
            passed: true,
            seen: true,
        },
        TaskAct::Time {
            task: task(),
            due: Some(1),
            expect: None,
        },
        TaskAct::Priority {
            task: task(),
            priority: Priority::High,
        },
    ]
}

fn everybody() -> Vec<(Author, MachineId, Vec<TaskPart>)> {
    vec![
        (Author::Human, DESK, vec![TaskPart::Human]),
        (Author::Somebody, LAPTOP, vec![TaskPart::Human]),
        (by("lead"), DESK, vec![TaskPart::Lead]),
        // Only by name, on another machine than the lead.
        (by("lead"), LAPTOP, vec![]),
        (by("api"), LAPTOP, vec![TaskPart::Worker]),
        (by("api"), DESK, vec![]),
        (by("eye"), LAPTOP, vec![TaskPart::Reviewer]),
        (by("other"), DESK, vec![]),
    ]
}

/// Every state, kind of act and author, against the one table.
#[test]
fn only_what_the_table_allows_counts() {
    let people = people();
    for state in TaskState::ALL {
        for act in acts() {
            for (author, machine, parts) in everybody() {
                let mut fold = in_state(state, true);
                fold.take(
                    at(machine, 9),
                    &entry(author.clone(), act.clone()),
                    Fate::Unsent,
                    &people,
                );
                let allowed = act.allowed(state);
                let begins = matches!(act, TaskAct::Begin { .. });
                // A worker only to itself, and these give it to another one.
                let gives = matches!(act, TaskAct::Give { .. });
                let is_allowed = allowed.is_some_and(|(who, _)| match begins {
                    true => parts == [TaskPart::Worker],
                    false => who
                        .iter()
                        .any(|part| parts.contains(part) && !(gives && *part == TaskPart::Worker)),
                });
                let expected = match allowed {
                    Some((_, to)) if is_allowed => to,
                    _ => state,
                };
                assert_eq!(
                    fold.last.is_some(),
                    is_allowed,
                    "{state:?} {act:?} {author:?}"
                );
                assert_eq!(fold.state, Some(expected), "{state:?} {act:?} {author:?}");
            }
        }
    }
}

/// `TaskEntry::murmur` is only a claim by the machine that wrote the entry.
#[test]
fn to_say_that_it_was_murmur_allows_nothing_more() {
    let people = people();
    for state in TaskState::ALL {
        for act in acts() {
            for (author, machine, _) in everybody() {
                for (by_agent, saw, rounds) in [
                    (true, None, 0),
                    (false, None, 0),
                    (false, Some(TaskState::Review), 3),
                    (true, Some(TaskState::ToDo), 1),
                ] {
                    let took = |murmur: bool| {
                        let mut fold = in_state(state, by_agent);
                        fold.rounds = rounds;
                        fold.last = Some(EntryId {
                            author: DESK,
                            sequence: 1,
                        });
                        let mut entry = entry(author.clone(), act.clone());
                        entry.text = Some("a text".into());
                        (entry.murmur, entry.saw) = (murmur, saw);
                        fold.take(at(machine, 9), &entry, Fate::Unsent, &people);
                        fold
                    };
                    let (plain, claimed) = (took(false), took(true));
                    let what = format!("{state:?} {act:?} {author:?} {saw:?}");
                    assert!(claimed.counted.is_subset(&plain.counted), "{what}");
                    if !claimed.counted.is_empty() {
                        assert_eq!(claimed.state, plain.state, "{what}");
                        assert!(claimed.allowed.is_subset(&plain.allowed), "{what}");
                        assert!(plain.by_agent || !claimed.by_agent, "{what}");
                    }
                }
            }
        }
    }
}

#[test]
fn nobody_reviews_what_they_worked_on_under_any_name() {
    let mut people = people();
    let mut fold = in_state(TaskState::ToDo, true);
    let task = TaskId::New(EntryId {
        author: DESK,
        sequence: 1,
    });
    let begin = entry(by("api"), TaskAct::Begin { task: task.clone() });
    fold.take(at(LAPTOP, 10), &begin, Fate::Unsent, &people);
    assert_eq!(fold.state, Some(TaskState::InWork));
    people.renamed(
        at(LAPTOP, 20),
        &"api".parse().unwrap(),
        &"web".parse().unwrap(),
    );
    // What it did before is folded again with the names of now.
    let mut fold = in_state(TaskState::ToDo, true);
    fold.worker = Some(agent(LAPTOP, "web"));
    fold.take(at(LAPTOP, 10), &begin, Fate::Unsent, &people);
    let stop = entry(
        by("lead"),
        TaskAct::Stop {
            task: task.clone(),
            why: "x".into(),
        },
    );
    fold.take(at(DESK, 30), &stop, Fate::Unsent, &people);
    fold.state = Some(TaskState::Review);
    let review = entry(
        by("lead"),
        TaskAct::Review {
            task,
            by: agent(LAPTOP, "web"),
        },
    );
    fold.take(at(DESK, 40), &review, Fate::Unsent, &people);
    assert_eq!(fold.reviewer, Some(agent(LAPTOP, "eye")));
}
