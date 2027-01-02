//! Tasks that do not go on, since somebody stopped, left or is away.

use murmur_proto::{AgentStatus, Mark, TaskAct, TaskState, TurnEnd};

use super::*;

const SHORT: Duration = Duration::from_millis(300);

fn is_marked(mark: Mark) -> impl Fn(&Status) -> bool {
    move |status| status.tasks.iter().any(|task| task.marks.contains(&mark))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_stops_without_a_word_is_noticed_and_the_lead_told() {
    let silent = Timing {
        silent: SHORT,
        ..timing()
    };
    let (a, b, _plane) = shop(silent).await;
    let key = begun(&a, &b).await;
    b.works("s-api", false).await;
    a.until("the mark", is_marked(Mark::Silent)).await;
    let told = a.woken("s-one").await;
    assert!(told.contains("without saying"), "{told}");
    // Once it says what it waits for, that is what everybody sees.
    let wait = TaskAct::Wait {
        task: key,
        what: "the test account".into(),
    };
    b.act(agent("api"), wait).await.unwrap();
    let told = a.woken("s-one").await;
    assert!(told.contains("waits for \"the test account\""), "{told}");
    a.until("no other mark", |s| s.tasks[0].marks.len() == 1)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_is_away_gives_its_task_back_and_gets_it_again() {
    let away = Timing {
        missing: SHORT,
        give_back: Duration::from_secs(2),
        ..timing()
    };
    let (a, b, _plane) = shop(away).await;
    let key = begun(&a, &b).await;
    b.ends("s-api").await;
    a.until("the mark", is_marked(Mark::AgentAway)).await;
    let task = a.until_task(TaskState::ToDo).await;
    assert_eq!(task.worker.unwrap().to_string(), "api@beta");
    b.enable("s-api", "api").await;
    b.works("s-api", false).await;
    let told = b.woken("s-api").await;
    assert!(
        told.contains(&key) && told.contains("before you were away"),
        "{told}"
    );
    a.until_task(TaskState::InWork).await;
}

/// What it waits for may be long there, and nobody would open it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_waits_and_is_closed_is_away_too() {
    let away = Timing {
        missing: SHORT,
        ..timing()
    };
    let (a, b, _plane) = shop(away).await;
    let task = begun(&a, &b).await;
    let what = "the test account".into();
    b.act(agent("api"), TaskAct::Wait { task, what })
        .await
        .unwrap();
    b.ends("s-api").await;
    a.until("the mark", is_marked(Mark::AgentAway)).await;
    b.until("the mark there", is_marked(Mark::AgentAway)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_leaves_loses_its_task_and_the_lead_hears_why() {
    let (a, b, _plane) = shop(timing()).await;
    begun(&a, &b).await;
    let claude_session = "s-api".into();
    b.ask(Request::DisableAgent { claude_session })
        .await
        .unwrap();
    a.until("nobody has it", |s| {
        s.tasks[0].state == TaskState::ToDo && s.tasks[0].worker.is_none()
    })
    .await;
    let mut told = a.woken("s-one").await;
    if !told.contains("again") {
        // It was told in between that the worker is gone.
        told = a.woken("s-one").await;
    }
    assert!(told.contains("is in \"To do\" again"), "{told}");
}

/// With the lead's machine gone, another one of the Human takes tasks back.
#[tokio::test(flavor = "multi_thread")]
async fn tasks_are_looked_after_while_the_machine_of_the_lead_is_off() {
    let away = Timing {
        missing: SHORT,
        give_back: SHORT,
        ..timing()
    };
    let (mut a, b, plane) = shop(away).await;
    begun(&a, &b).await;
    b.until("it is in work", |s| s.tasks[0].state == TaskState::InWork)
        .await;
    drop(plane);
    a.stop().await;
    b.ends("s-api").await;
    let task = b.until_task(TaskState::ToDo).await;
    assert!(!task.sent);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_not_woken_for_every_piece_of_news() {
    let calm = Timing {
        task_news: LONG,
        ..timing()
    };
    let (a, _b, plane) = shop(calm).await;
    plane.add("Customers can pay by card", "Sam");
    assert!(a.woken("s-one").await.contains("SHOP-1"));
    let second = plane.add("Another matter entirely", "Sam");
    a.until("it is known", |s| s.tasks.len() == 2).await;
    let claude_session = "s-one".into();
    let wait = a.ask(Request::Wait { claude_session });
    assert!(timeout(Duration::from_secs(1), wait).await.is_err());
    // On its next turn it gets them all the same.
    assert!(a.turn("s-one").await.contains(&second));
}

/// What a hook saw counts at once, on every machine, and until the next turn.
#[tokio::test(flavor = "multi_thread")]
async fn how_a_turn_ended_shows_in_the_marks() {
    let addresses = Addresses::default();
    let silent = Timing {
        silent: SHORT,
        ..timing()
    };
    let (a, mut b) = shop::room(&addresses, silent).await;
    let plane = FalsePlane::start(&a, &b);
    shop::give_project(&a, &b, project()).await;
    begun(&a, &b).await;
    let error = || TurnEnd::Error {
        kind: "rate_limit".into(),
        until: None,
    };
    let ends = [
        (
            error(),
            vec![Mark::Error {
                kind: "rate_limit".into(),
            }],
        ),
        (TurnEnd::Interrupted, vec![Mark::Interrupted]),
    ];
    for (end, marks) in ends {
        b.reports("s-api", false, Some(end)).await;
        a.until("the mark", |s| s.tasks[0].marks == marks).await;
        // An end that says nothing about the task changes nothing.
        b.works("s-api", false).await;
        b.works("s-api", true).await;
        a.until("no mark", |s| s.tasks[0].marks.is_empty()).await;
    }
    // Something wakes it later, so it is not silent. That is known after a restart.
    b.reports("s-api", false, Some(TurnEnd::Later)).await;
    drop(plane);
    b.stop().await;
    let b = b.resume(&addresses, silent).await;
    let is_idle = |status: &Status| {
        let mut agents = status.machines.iter().flat_map(|machine| &machine.agents);
        agents.any(|one| one.name.as_str() == "api" && one.status == AgentStatus::Idle)
    };
    b.enable("s-api", "api").await;
    b.works("s-api", false).await;
    b.until("it is idle", is_idle).await;
    tokio::time::sleep(SHORT * 3).await;
    let task = b.status().await.tasks.remove(0);
    // Nor does it count as away for all the time before.
    assert_eq!((task.state, task.marks), (TaskState::InWork, vec![]));
    // What ran in the background ended with its Claude.
    b.ends("s-api").await;
    b.enable("s-api", "api").await;
    b.works("s-api", false).await;
    b.until("it is silent", is_marked(Mark::Silent)).await;
}

/// The Human sees that nobody reviews it, and the lead is told.
#[tokio::test(flavor = "multi_thread")]
async fn a_reviewer_that_stops_without_a_word_is_noticed() {
    let (a, b, _plane) = shop(timing()).await;
    let key = begun(&a, &b).await;
    b.act(agent("api"), finish(&key)).await.unwrap();
    assert!(b.woken("s-eye").await.contains(&key));
    b.works("s-eye", true).await;
    b.reports("s-eye", false, Some(TurnEnd::Silent)).await;
    a.until("the mark", is_marked(Mark::Silent)).await;
    let told = a.woken("s-one").await;
    assert!(told.contains("the reviewer stopped"), "{told}");
}

/// Else it would be reminded in every turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_agent_stays_so_until_it_acts_on_its_task() {
    let (a, b, _plane) = shop(timing()).await;
    let key = begun(&a, &b).await;
    let is_working = |status: &Status| {
        let mut agents = status.machines.iter().flat_map(|machine| &machine.agents);
        agents.any(|one| one.name.as_str() == "api" && one.status == AgentStatus::Working)
    };
    b.reports("s-api", false, Some(TurnEnd::Silent)).await;
    a.until("it is silent", is_marked(Mark::Silent)).await;
    b.works("s-api", true).await;
    a.until("it works", is_working).await;
    assert_eq!(a.status().await.tasks[0].marks, [Mark::Silent]);
    let wait = TaskAct::Wait {
        task: key.clone(),
        what: "the test account".into(),
    };
    b.act(agent("api"), wait).await.unwrap();
    a.until("it said so", |s| {
        matches!(s.tasks[0].marks[..], [Mark::Waits { .. }])
    })
    .await;
    // The next time it is as if nothing had been.
    b.act(agent("api"), finish(&key)).await.unwrap();
    a.until("nothing is wrong", |s| s.tasks[0].marks.is_empty())
        .await;
}

/// The message to the reviewer is the lead's. So nobody else writes it, and everybody
/// sees why the task does not go on.
#[tokio::test(flavor = "multi_thread")]
async fn a_finished_task_waits_for_the_machine_of_the_lead_and_says_so() {
    let away = Timing {
        missing: SHORT,
        ..timing()
    };
    let addresses = Addresses::default();
    let (mut a, b) = shop::room(&addresses, away).await;
    let plane = FalsePlane::start(&a, &b);
    shop::give_project(&a, &b, project()).await;
    let key = begun(&a, &b).await;
    b.until("it is in work", |s| s.tasks[0].state == TaskState::InWork)
        .await;
    a.stop().await;
    b.act(agent("api"), finish(&key)).await.unwrap();
    let waits = || Mark::Waits {
        what: "the lead's machine".into(),
    };
    let status = b.until("it says so", is_marked(waits())).await;
    let task = &status.tasks[0];
    assert_eq!((task.state, &task.reviewer), (TaskState::Review, &None));

    let a = a.resume(&addresses, away).await;
    a.enable("s-one", "one").await;
    // Until Plane's list is there, nobody knows what the task is called.
    tokio::time::sleep(SHORT * 3).await;
    let _plane = plane.again(&a, &b);
    let told = b.woken("s-eye").await;
    assert!(told.contains(&key) && told.contains("review"), "{told}");
    for machine in [&a, &b] {
        let is_given = |s: &Status| s.tasks[0].reviewer.is_some() && s.tasks[0].marks.is_empty();
        machine.until("the reviewer has it", is_given).await;
    }
    assert_eq!(b.turn("s-eye").await, "", "it came twice");
}
