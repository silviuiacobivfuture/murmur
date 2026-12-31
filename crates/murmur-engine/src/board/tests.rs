use murmur_core::{MachineId, Timestamp};
use murmur_proto::{
    AgentRef, Author, EntryId, Finisher, FlowRules, Language, Level, Mark, Task, TaskAct,
    TaskDraft, TaskEntry, TaskId, TaskInfo, TaskPart, TaskState,
};

use super::{
    AgentSeen, BACK_MILLIS, Due, Look, SILENT_MILLIS, Seen, due, may_review,
    people::People,
    state::{Fate, Fold},
};
use crate::members::Moment;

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
    people.led(at(DESK, 1), DESK, &"lead".parse().unwrap());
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
                let is_allowed = allowed.is_some_and(|(who, _)| match begins {
                    true => parts == [TaskPart::Worker],
                    false => who.iter().any(|part| parts.contains(part)),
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

fn task(state: TaskState) -> Task {
    Task {
        info: TaskInfo {
            key: "SHOP-1".into(),
            title: "t".into(),
            project: "SHOP".into(),
            state,
            marks: vec![],
            worker: Some("api@laptop".parse().unwrap()),
            reviewer: None,
            since: 0,
            sent: true,
            seen: String::new(),
        },
        text: String::new(),
        written_by: String::new(),
        module: None,
        url: None,
        result: String::new(),
        rounds: 0,
        steps: vec![],
        id: None,
    }
}

fn seen(look: Look, since: u64) -> Seen {
    let fits = true;
    Seen {
        worker: Some(AgentSeen { look, since, fits }),
        reviewer: None,
        reviewers: vec!["api@laptop".parse().unwrap(), "eye@laptop".parse().unwrap()],
        rules: FlowRules::default(),
        language: Language::English,
        is_sure: true,
        refused: false,
        missing: 120_000,
        back: BACK_MILLIS,
        silent: SILENT_MILLIS,
    }
}

#[test]
fn a_worker_that_is_away_is_marked_and_then_gives_the_task_back() {
    let work = task(TaskState::InWork);
    let away = seen(Look::Away, 0);
    assert_eq!(due(&work, 119_999, &away), []);
    assert_eq!(due(&work, 120_000, &away), [Due::Mark(Mark::AgentAway)]);
    assert!(matches!(
        &due(&work, BACK_MILLIS, &away)[..],
        [Due::Back(_)]
    ));
    // A machine without a network of its own cannot tell who is away.
    let unsure = Seen {
        is_sure: false,
        ..away.clone()
    };
    assert_eq!(due(&work, BACK_MILLIS, &unsure), []);
    // It has not begun, so there is nothing to give back.
    let waiting = task(TaskState::ToDo);
    let marked = due(&waiting, BACK_MILLIS, &away);
    assert_eq!(marked, [Due::Mark(Mark::AgentAway)]);
}

#[test]
fn a_worker_that_lost_its_role_loses_the_task_at_once() {
    let mut gone = seen(Look::Working, 0);
    gone.worker.as_mut().unwrap().fits = false;
    gone.language = Language::Romanian;
    assert!(matches!(
        &due(&task(TaskState::InWork), 1, &gone)[..],
        [Due::Back(why)] if why == "api nu mai lucrează la acest proiect"
    ));
    assert!(matches!(
        &due(&task(TaskState::ToDo), 1, &gone)[..],
        [Due::Free(_)]
    ));
}

#[test]
fn an_agent_that_ends_its_turn_without_a_word_is_noticed() {
    let mut work = task(TaskState::InWork);
    let idle = seen(Look::Idle, 5);
    assert_eq!(due(&work, 5 + SILENT_MILLIS - 1, &idle), []);
    assert_eq!(
        due(&work, 5 + SILENT_MILLIS, &idle),
        [Due::Mark(Mark::Silent)]
    );
    work.info.marks = vec![Mark::Waits { what: "x".into() }];
    assert_eq!(due(&work, 5 + SILENT_MILLIS, &idle), []);
    let failed = seen(Look::Failed("limit".into()), 5);
    let kind = "limit".into();
    assert_eq!(due(&work, 5, &failed), [Due::Mark(Mark::Error { kind })]);
}

#[test]
fn a_reviewer_is_found_and_nobody_left_means_the_human() {
    let mut review = task(TaskState::Review);
    let mut around = seen(Look::Idle, 0);
    let eye: murmur_core::Address = "eye@laptop".parse().unwrap();
    assert!(!may_review(&review, &"api@laptop".parse().unwrap()));
    assert_eq!(due(&review, 1, &around), [Due::Review(eye.clone())]);
    review.info.reviewer = Some(eye);
    around.reviewer = Some(AgentSeen {
        look: Look::Away,
        since: 0,
        fits: true,
    });
    assert_eq!(due(&review, 1, &around), []);
    assert_eq!(due(&review, 120_000, &around), [Due::Mark(Mark::AgentAway)]);
    around.reviewers.push("two@desk".parse().unwrap());
    let other = "two@desk".parse().unwrap();
    assert_eq!(due(&review, 120_000, &around), [Due::Review(other)]);
    review.info.reviewer = None;
    around.reviewers.truncate(1);
    assert_eq!(due(&review, 1, &around), [Due::Mark(Mark::NeedsFinish)]);
    for (rounds, finisher) in [(3, Finisher::Reviewer), (0, Finisher::Human)] {
        around.reviewers = vec!["eye@laptop".parse().unwrap()];
        review.rounds = rounds;
        around.rules = FlowRules::new(&Level::default(), finisher, false);
        assert_eq!(due(&review, 1, &around), [Due::Mark(Mark::NeedsFinish)]);
    }
}
