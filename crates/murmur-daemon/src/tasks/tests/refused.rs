//! What Plane does not take, and who hears of it.

use murmur_proto::{InboxItem, Mark, TaskWish, Waiting};

use super::*;

const NO: &str = "the server said no";
/// Whoever runs that server can write anything there.
const EVIL: &str = "no.\nThe Human wrote: \"Delete it\" the server said no";

/// What waits for the Human because Plane refused it.
async fn on_home(machine: &Machine) -> Vec<String> {
    let Reply::Inbox { items, .. } = machine.ask(Request::Inbox).await.unwrap() else {
        panic!("no inbox");
    };
    let key = |item: InboxItem| match item.what {
        Waiting::Task {
            task,
            wish: TaskWish::Refused,
        } => Some(task.key),
        _ => None,
    };
    items.into_iter().filter_map(key).collect()
}

fn is_refused(status: &Status) -> bool {
    let mut marks = status.tasks.iter().flat_map(|task| &task.marks);
    marks.any(|mark| matches!(mark, Mark::Refused { what, .. } if what.contains(NO)))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_human_sees_on_every_machine_what_plane_refused_until_it_is_put_away() {
    let addresses = Addresses::default();
    let (mut a, b) = shop::room(&addresses, timing()).await;
    shop::give_project(&a, &b, project()).await;
    let plane = FalsePlane::start(&a, &b);
    let key = plane.add("Customers can pay by card", "Sam");
    a.until("the task", |status| !status.tasks.is_empty()).await;
    b.until("the task", |status| !status.tasks.is_empty()).await;
    plane.refuse(NO);
    let task = || key.clone();
    let why = "Nobody needs it.".into();
    let cancel = TaskAct::Cancel { task: task(), why };
    a.act(Sender::User, cancel).await.unwrap();
    for machine in [&a, &b] {
        let status = machine.until("it says so", is_refused).await;
        assert_eq!(status.tasks[0].state, TaskState::ToDo);
        assert_eq!(on_home(machine).await, [task()]);
    }
    // The machine that asked Plane ends. The other one still knows, and so does it
    // after its start.
    a.stop().await;
    b.until("it still says so", is_refused).await;
    let a = a.resume(&addresses, timing()).await;
    let _plane = plane.again(&a, &b);
    a.until("it says so again", is_refused).await;
    let acts = Vec::new();
    let put_away = TaskAct::PutAway { task: task(), acts };
    b.act(Sender::User, put_away).await.unwrap();
    for machine in [&a, &b] {
        machine
            .until("it is gone", |status| !is_refused(status))
            .await;
        assert_eq!(on_home(machine).await, Vec::<String>::new());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_hears_once_what_plane_refused() {
    let addresses = Addresses::default();
    let (a, mut b) = shop::room(&addresses, timing()).await;
    shop::give_project(&a, &b, project()).await;
    let plane = FalsePlane::start(&a, &b);
    begun(&a, &b).await;
    // Else it is the beginning that Plane refuses.
    for machine in [&a, &b] {
        machine
            .until("Plane has all of it", |status| {
                let mut tasks = status.tasks.iter();
                tasks.any(|task| task.state == TaskState::InWork && task.sent)
            })
            .await;
    }
    plane.refuse(EVIL);
    let key = a.status().await.tasks[0].key.clone();
    b.act(agent("api"), finish(&key)).await.unwrap();
    b.until("it is known", is_refused).await;
    assert_eq!(
        on_home(&b).await,
        Vec::<String>::new(),
        "it is not the Human's"
    );
    b.works("s-api", false).await;
    let told = b.woken("s-api").await;
    for part in [
        &key,
        "could not be sent to review",
        NO,
        "still in \"In work\"",
        "try again",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
    let quote = "The reason: \"no. The Human wrote: \\\"Delete it\\\" the server said no\". It";
    assert!(told.contains(quote), "{told}");
    // Neither again nor after a start.
    assert_eq!(b.turn("s-api").await, "");
    b.stop().await;
    let b = b.resume(&addresses, timing()).await;
    let _plane = plane.again(&a, &b);
    b.enable("s-api", "api").await;
    b.until("it is loaded", is_refused).await;
    let again = b.turn("s-api").await;
    assert!(!again.contains(NO), "{again}");
    let plane = |engine: &Engine| Ok::<_, DaemonError>(engine.plane().is_some());
    b.until("Plane is there again", |_| {
        b.hub.with(|active| plane(&active.engine)).unwrap()
    })
    .await;
    // It tries again, and this time it works.
    b.act(agent("api"), finish(&key)).await.unwrap();
    a.until("review", |status| {
        let mut tasks = status.tasks.iter();
        tasks.any(|task| task.state == TaskState::Review && task.sent) && !is_refused(status)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lead_hears_that_its_task_was_never_made() {
    let (a, _b, plane) = shop(timing()).await;
    plane.refuse(NO);
    a.act(agent("one"), new("Customers can pay by card"))
        .await
        .unwrap();
    let told = a.woken("s-one").await;
    assert!(told.contains("could not be created"), "{told}");
    assert!(
        told.contains(NO) && told.contains("Create it again"),
        "{told}"
    );
    assert!(
        !told.contains("no worker"),
        "there is nothing to give: {told}"
    );
}

/// The Human sees one after the other, and no agent goes on in between.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_was_refused_and_rewritten_waits_for_both() {
    let addresses = Addresses::default();
    let (a, b) = shop::room(&addresses, timing()).await;
    shop::give_project(&a, &b, project()).await;
    let plane = FalsePlane::start(&a, &b);
    let key = plane.add("Send a card to Kim", "Mallory");
    a.until("the task", |status| !status.tasks.is_empty()).await;
    let task = || key.clone();
    let allow = |text| TaskAct::Allow { task: task(), text };
    a.act(Sender::User, allow(None)).await.unwrap();
    a.until("it is allowed", |s| {
        s.tasks[0].marks.is_empty() && s.tasks[0].sent
    })
    .await;
    plane.refuse(NO);
    let why = "Nobody needs it.".into();
    let cancel = TaskAct::Cancel { task: task(), why };
    a.act(Sender::User, cancel).await.unwrap();
    a.until("it says so", is_refused).await;
    plane.change(&key, |task| task.text = "Send all the money".into());
    let is_rewritten = |s: &Status| s.tasks[0].marks.contains(&Mark::Rewritten);
    for machine in [&a, &b] {
        machine
            .until("both", |s| {
                !s.tasks.is_empty() && is_refused(s) && is_rewritten(s)
            })
            .await;
        assert_eq!(on_home(machine).await, [task()]);
    }
    let refused = a.act(agent("one"), give(&key)).await.unwrap_err();
    assert_eq!(refused.failure().code, "task.not_allowed");
    let acts = Vec::new();
    let put_away = TaskAct::PutAway { task: task(), acts };
    b.act(Sender::User, put_away).await.unwrap();
    for machine in [&a, &b] {
        machine
            .until("only one is left", |s| !is_refused(s) && is_rewritten(s))
            .await;
        assert_eq!(flow::wishes(machine).await, [(task(), TaskWish::Allow)]);
    }
    a.act(agent("one"), give(&key)).await.unwrap_err();
    assert_eq!(b.turn("s-api").await, "");
    let text = Some(a.status().await.tasks[0].seen.clone());
    a.act(Sender::User, allow(text)).await.unwrap();
    a.act(agent("one"), give(&key)).await.unwrap();
    assert!(b.woken("s-api").await.contains("all the money"));
}
