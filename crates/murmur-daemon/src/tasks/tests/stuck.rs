//! Tasks that do not go on, since somebody stopped, left or is away.

use murmur_proto::{Mark, TaskAct, TaskState};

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
    assert!(told.contains("waits for the test account"), "{told}");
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
        news: LONG,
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
