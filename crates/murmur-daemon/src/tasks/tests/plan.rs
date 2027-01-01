//! Goals, risky work and lazy leads, with the real daemon on two machines.

use murmur_proto::{Mark, Planned, Risk, TaskPlan, TaskWish};

use super::{
    flow::{code, wishes},
    *,
};

pub(super) async fn plan(
    machine: &Machine,
    title: &str,
    plan: TaskPlan,
) -> Result<TaskInfo, ClientError> {
    let ask = TaskAsk::Plan {
        from: agent("one"),
        task: Planned::New(new(title)),
        plan,
        sure: false,
    };
    match machine.ask(Request::Task(ask)).await? {
        Reply::Task(task) => Ok(task.info),
        other => panic!("{other:?}"),
    }
}

/// Its key in Plane, once both machines know it.
pub(super) async fn key_of(a: &Machine, b: &Machine, title: &str) -> String {
    let mut key = String::new();
    for machine in [a, b] {
        let status = machine.until(title, |status| {
            let mut tasks = status.tasks.iter();
            tasks.any(|task| task.title == title && task.key.starts_with("SHOP-") && task.sent)
        });
        let mut tasks = status.await.tasks.into_iter();
        key = tasks.find(|task| task.title == title).unwrap().key;
    }
    key
}

pub(super) async fn until(
    machine: &Machine,
    key: &str,
    what: &str,
    done: impl Fn(&TaskInfo) -> bool,
) {
    let is_so = |status: &Status| {
        status
            .tasks
            .iter()
            .any(|task| task.key == key && done(task))
    };
    machine.until(what, is_so).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_goal_is_reviewed_as_a_whole_and_finished_once_by_the_human() {
    let (a, b, _plane) = shop(timing()).await;
    let goal = TaskPlan {
        goal: true,
        ..TaskPlan::default()
    };
    let title = "Customers buy without calling us";
    plan(&a, title, goal).await.unwrap();
    let goal = key_of(&a, &b, title).await;
    let part = |after: &[&str]| TaskPlan {
        part_of: Some(goal.clone()),
        after: Some(after.iter().map(|one| (*one).to_owned()).collect()),
        ..TaskPlan::default()
    };
    plan(&a, "Customers can pay by card", part(&[]))
        .await
        .unwrap();
    let first = key_of(&a, &b, "Customers can pay by card").await;
    let title = "A receipt arrives by letter";
    plan(&a, title, part(&[&first])).await.unwrap();
    let second = key_of(&a, &b, title).await;
    // Both are given at once, and the order holds the second one back.
    a.act(agent("one"), give(&second)).await.unwrap();
    a.act(agent("one"), give(&first)).await.unwrap();
    for key in [&first, &second] {
        let told = b.woken("s-api").await;
        assert!(
            told.contains("yours now") && told.contains(key.as_str()),
            "{told}"
        );
        let is_begun = |task: &TaskInfo| task.state == TaskState::InWork;
        until(&a, &goal, "it goes along", is_begun).await;
        until(&b, key, "work", is_begun).await;
        b.act(agent("api"), finish(key)).await.unwrap();
        until(&b, key, "the reviewer", |task| task.reviewer.is_some()).await;
        for _ in 0..if key == &second { 2 } else { 0 } {
            let missing = "The sum is wrong.".into();
            let task = key.clone();
            let back = TaskAct::GiveBack { task, missing };
            b.act(agent("eye"), back).await.unwrap();
            b.act(agent("api"), finish(key)).await.unwrap();
        }
        assert!(wishes(&a).await.is_empty());
        b.act(agent("eye"), proof(key)).await.unwrap();
    }
    until(&b, &goal, "its reviewer", |task| {
        task.state == TaskState::Review && task.reviewer.is_some()
    })
    .await;
    let told = b.turn("s-eye").await;
    assert!(told.contains("This is a whole goal"), "{told}");
    // It comes back, and only the lead can do something about that.
    let missing = "The receipt has another sum.".into();
    let task = goal.clone();
    b.act(agent("eye"), TaskAct::GiveBack { task, missing })
        .await
        .unwrap();
    // It hears before that what is done.
    loop {
        let told = a.woken("s-one").await;
        if told.contains("came back from the review of the whole") {
            assert!(told.contains("another sum"), "{told}");
            break;
        }
    }
    plan(&a, "The receipt has the right sum", part(&[]))
        .await
        .unwrap();
    let third = key_of(&a, &b, "The receipt has the right sum").await;
    a.act(agent("one"), give(&third)).await.unwrap();
    // It may hear before that what became of the others.
    while !b.woken("s-api").await.contains("yours now") {}
    until(&b, &third, "work", |task| task.state == TaskState::InWork).await;
    b.act(agent("api"), finish(&third)).await.unwrap();
    until(&b, &third, "the reviewer", |task| task.reviewer.is_some()).await;
    b.act(agent("eye"), proof(&third)).await.unwrap();
    until(&b, &goal, "its reviewer again", |task| {
        task.state == TaskState::Review && task.reviewer.is_some()
    })
    .await;
    b.act(agent("eye"), proof(&goal)).await.unwrap();
    until(&a, &goal, "the end", |task| {
        task.marks == [Mark::NeedsFinish]
    })
    .await;
    assert_eq!(wishes(&a).await, [(goal.clone(), TaskWish::Finish)]);
    a.act(Sender::User, TaskAct::Accept { task: goal.clone() })
        .await
        .unwrap();
    a.until("no open task", |status| status.tasks.is_empty())
        .await;
    // It hears of everything at its next turn, and is asked for a lesson once.
    let told = a.turn("s-one").await;
    let asked = format!("Work was done twice in {second}, {goal}. Would one sentence");
    assert!(told.contains(&asked), "{told}");
    assert!(!a.turn("s-one").await.contains("Would one sentence"));
}

#[tokio::test(flavor = "multi_thread")]
async fn risky_work_reaches_its_worker_only_after_a_yes() {
    let (a, b, _plane) = shop(timing()).await;
    let title = "Customers can pay by card";
    let risky = TaskPlan {
        risk: Some(Risk::Money),
        ..TaskPlan::default()
    };
    plan(&a, title, risky).await.unwrap();
    let key = key_of(&a, &b, title).await;
    a.act(agent("one"), give(&key)).await.unwrap();
    until(&b, &key, "it is given", |task| task.worker.is_some()).await;
    assert_eq!(wishes(&b).await, [(key.clone(), TaskWish::Allow)]);
    assert_eq!(b.turn("s-api").await, "");
    let Reply::Task(task) = b
        .ask(Request::Task(TaskAsk::Show { task: key.clone() }))
        .await
        .unwrap()
    else {
        panic!("no task");
    };
    let allow = TaskAct::Allow {
        task: key.clone(),
        text: Some(task.info.seen),
    };
    // From the other machine, as from the phone.
    b.act(Sender::User, allow.clone()).await.unwrap();
    let told = b.woken("s-api").await;
    assert!(told.contains("yours now"), "{told}");
    until(&a, &key, "work", |task| task.state == TaskState::InWork).await;
    // It turns out to be worse, so its worker says so and waits.
    let worse = TaskAct::Risk {
        task: key.clone(),
        risk: Risk::NoWayBack,
    };
    b.act(agent("api"), worse).await.unwrap();
    assert_eq!(
        code(b.act(agent("api"), finish(&key)).await),
        "task.careful"
    );
    let told = a.woken("s-one").await;
    assert!(told.contains("cannot be undone"), "{told}");
    b.act(Sender::User, allow).await.unwrap();
    let told = b.woken("s-api").await;
    assert!(told.contains("The Human allows"), "{told}");
    b.act(agent("api"), finish(&key)).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_makes_task_after_task_is_asked_for_a_goal() {
    let (a, _b, _plane) = shop(timing()).await;
    for title in [
        "Customers can pay by card",
        "A receipt arrives by letter",
        "Visitors see the opening hours",
    ] {
        plan(&a, title, TaskPlan::default()).await.unwrap();
    }
    let title = "The shop sends a newsletter";
    let more = plan(&a, title, TaskPlan::default()).await;
    let ClientError::Refused(failure) = more.unwrap_err() else {
        panic!("not refused");
    };
    assert_eq!(failure.code, "task.needs_goal");
}
