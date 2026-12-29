//! What the page offers for a task, and what it sends when somebody presses it.
//! `tests/tasks.mjs` in murmur-web makes the lines of `task_acts.txt` with the
//! code of the page itself. Here the real daemon gets each of them.

use murmur_engine::Engine;
use murmur_proto::{Mark, NamedAct, TaskId};
use serde::Deserialize;
use serde_json::Value;

use super::*;

const LINES: &str = include_str!("../../../../murmur-web/tests/common/task_acts.txt");

/// One button on the page of a task.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    state: TaskState,
    /// Somebody else wrote it.
    foreign: bool,
    /// `api` has it.
    worker: bool,
    act: String,
    body: Value,
}

fn lines() -> Vec<Line> {
    LINES
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}")))
        .collect()
}

/// A task as the line says, as it comes to that.
async fn task(a: &Machine, b: &Machine, plane: &FalsePlane, line: &Line, number: usize) -> String {
    let by = if line.foreign { "Kim" } else { "Sam" };
    let key = plane.add(&format!("Customers can pay in way number {number}"), by);
    let is = |state: TaskState| {
        let key = key.clone();
        move |status: &Status| {
            let mut tasks = status.tasks.iter();
            tasks.any(|task| task.key == key && task.state == state && task.sent)
        }
    };
    b.until("the task", is(TaskState::ToDo)).await;
    a.until("the task", is(TaskState::ToDo)).await;
    if line.worker {
        a.act(Sender::User, give(&key)).await.unwrap();
        b.until("its worker", |status| {
            let mut tasks = status.tasks.iter();
            tasks.any(|task| task.key == key && task.worker.is_some())
        })
        .await;
    }
    match line.state {
        TaskState::ToDo => {}
        TaskState::InWork | TaskState::Review => {
            let begin = |engine: &mut Engine| {
                let task: TaskId = engine.task_id(&key).unwrap();
                let by = Author::Agent("api".parse().unwrap());
                engine.act_alone(by, TaskAct::Begin { task }, vec![], now())
            };
            b.hub.update(begin).unwrap();
            if line.state == TaskState::Review {
                b.act(agent("api"), finish(&key)).await.unwrap();
            }
            a.until("its state", is(line.state)).await;
        }
        state => {
            plane.change(&key, |task| task.info.state = state);
            let there = async {
                while shown(a, &key).await.state != state {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            };
            timeout(PATIENCE, there).await.expect("moved in Plane");
        }
    }
    key
}

/// What the page reads when it opens a task.
async fn shown(a: &Machine, key: &str) -> TaskInfo {
    let ask = serde_json::json!({"ask": "show", "task": key});
    let ask = serde_json::from_value(ask).unwrap();
    match a.ask(Request::Task(ask)).await.unwrap() {
        Reply::Task(task) => task.info,
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn all_that_the_page_offers_works() {
    let (a, b, plane) = shop(timing()).await;
    let lines = lines();
    assert!(lines.len() > 30, "{}", lines.len());
    for (number, line) in lines.iter().enumerate() {
        let what = format!("{} in {:?}, line {}", line.act, line.state, number + 1);
        let key = task(&a, &b, &plane, line, number).await;
        let before = shown(&a, &key).await;
        assert_eq!(before.state, line.state, "{what}");
        assert_eq!(
            before.marks.contains(&Mark::Foreign),
            line.foreign,
            "{what}"
        );
        assert_eq!(before.worker.is_some(), line.worker, "{what}");

        let body = line
            .body
            .to_string()
            .replace("SHOP-1\"", &format!("{key}\""));
        let ask: TaskAsk = serde_json::from_str(&body).unwrap_or_else(|e| panic!("{e}: {body}"));
        let TaskAsk::Act { act, .. } = &ask else {
            panic!("{body}");
        };
        let act: NamedAct = act.clone();
        let (_, wanted) = act.allowed(line.state).expect(&what);
        if let Err(error) = a.ask(Request::Task(ask)).await {
            panic!("{what}: {error:?}");
        }
        let after = shown(&a, &key).await;
        assert_eq!(after.state, wanted, "{what}");
        assert!(!after.marks.contains(&Mark::Foreign) || !matches!(act, TaskAct::Allow { .. }));
        let waits = after
            .marks
            .iter()
            .any(|mark| matches!(mark, Mark::Waits { .. }));
        let is_wait = matches!(&act, TaskAct::Wait { .. } | TaskAct::Unclear { .. });
        assert_eq!(waits, is_wait, "{what}");
        // Plane gets it, and the page sees that.
        let written = async {
            while !shown(&a, &key).await.sent {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        timeout(PATIENCE, written).await.expect(&what);
        assert_eq!(shown(&a, &key).await.state, wanted, "{what}: Plane said no");
        if wanted.is_open() {
            let why = "The next one comes.".into();
            let cancel = TaskAct::Cancel { task: key, why };
            a.act(Sender::User, cancel).await.unwrap();
        }
        b.until("nothing is open", |status| status.tasks.is_empty())
            .await;
    }
}

/// Two screens, or the page was open for long. The page shows the reason, so there
/// has to be one in words.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_too_late_is_refused_in_words() {
    let (a, _b, plane) = shop(timing()).await;
    let key = plane.add("Customers can pay by card", "Sam");
    a.until("the task", |status| !status.tasks.is_empty()).await;
    let accept = || TaskAct::Accept { task: key.clone() };
    a.act(Sender::User, accept()).await.unwrap();
    let long = TaskAct::Move {
        task: key.clone(),
        to: TaskState::ToDo,
        why: "x".repeat(murmur_proto::MAX_TASK_NOTE + 1),
    };
    let gone = TaskAct::Accept {
        task: "SHOP-99".into(),
    };
    for (act, code) in [
        (accept(), "task.not_allowed"),
        (long, "task.form"),
        (gone, "task.unknown"),
    ] {
        let refused = a.act(Sender::User, act).await.unwrap_err();
        let failure = refused.failure();
        assert_eq!(failure.code, code, "{failure:?}");
        assert!(!failure.why.is_empty() && !failure.fix.is_empty());
        // That is the name of a field for agents, and nothing that one can press.
        assert!(
            !failure.fix.contains('`') || code != "task.form",
            "{failure:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_waits_no_longer_once_the_field_is_empty() {
    let (a, _b, plane) = shop(timing()).await;
    let task = plane.add("Customers can pay by card", "Sam");
    a.until("the task", |status| !status.tasks.is_empty()).await;
    for (what, marks) in [("the bank", 1), ("", 0)] {
        let (task, what) = (task.clone(), what.to_owned());
        let wait = TaskAct::Wait { task, what };
        a.act(Sender::User, wait).await.unwrap();
        assert_eq!(shown(&a, "SHOP-1").await.marks.len(), marks);
    }
}

/// The page finds its icon and its words by these names.
#[test]
fn the_page_knows_every_state_and_every_mark() {
    let page = include_str!("../../../../murmur-web/page/views/tasks.js");
    let text = String::new;
    let marks = [
        Mark::Waits { what: text() },
        Mark::AsksYou,
        Mark::NeedsYes,
        Mark::Foreign,
        Mark::AgentAway,
        Mark::Silent,
        Mark::Error { kind: text() },
        Mark::Interrupted,
        Mark::NeedsFinish,
        Mark::Refused {
            what: text(),
            by: None,
            yours: true,
            unmade: false,
        },
    ];
    let marks = marks.map(|mark| serde_json::to_value(mark).unwrap()["mark"].clone());
    let states = TaskState::ALL.map(|state| serde_json::to_value(state).unwrap());
    for name in marks.iter().chain(&states) {
        let entry = format!("\n  {}: [", name.as_str().unwrap());
        assert!(page.contains(&entry), "{name}");
    }
}
