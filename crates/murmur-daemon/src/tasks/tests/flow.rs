//! The way of a task from the lead to done.

use murmur_client::ClientError;
use murmur_proto::{
    Delivery, Finisher, InboxItem, Mark, Reply, Request, Sender, TaskAct, TaskAsk, TaskState,
    TaskWish, Waiting,
};

use super::*;
use crate::clients::By;

pub(super) fn code(refused: Result<Reply, ClientError>) -> String {
    refused.unwrap_err().failure().code
}

pub(super) async fn wishes(machine: &Machine) -> Vec<(String, TaskWish)> {
    let mut client = Client::connect(&socket(&machine.folder)).await.unwrap();
    let Reply::Inbox { items, .. } = client.request(&Request::Inbox).await.unwrap() else {
        panic!("no inbox");
    };
    let wish = |item: InboxItem| match item.what {
        Waiting::Task { task, wish } => Some((task.key, wish)),
        _ => None,
    };
    items.into_iter().filter_map(wish).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_goes_through_work_and_review_by_messages_alone() {
    let (a, b, _plane) = shop(timing()).await;
    let key = made(&a, "Customers can pay by card").await;
    a.act(agent("one"), give(&key)).await.unwrap();
    // It is idle, so its hook gets it. With that it is in work.
    let told = b.woken("s-api").await;
    for part in [&key, "Customers can pay", "A card is charged", "test shop"] {
        assert!(told.contains(part), "{told}");
    }
    let task = a.until_task(TaskState::InWork).await;
    assert_eq!(task.worker.unwrap().to_string(), "api@beta");
    b.until_task(TaskState::InWork).await;
    b.act(agent("api"), finish(&key)).await.unwrap();
    // Murmur finds the reviewer.
    let told = b.woken("s-eye").await;
    assert!(
        told.contains("review") && told.contains("Cards work."),
        "{told}"
    );
    let missing = TaskAct::GiveBack {
        task: key.clone(),
        missing: "The receipt.".into(),
    };
    b.act(agent("eye"), missing).await.unwrap();
    let told = b.woken("s-api").await;
    assert!(told.contains("The receipt."), "{told}");
    b.act(agent("api"), finish(&key)).await.unwrap();
    let told = b.woken("s-eye").await;
    assert!(told.contains("Checked: Paid with one."), "{told}");
    b.act(agent("eye"), proof(&key)).await.unwrap();
    let told = a.woken("s-one").await;
    assert!(told.contains(&format!("{key} is done")), "{told}");
    a.until("no open task", |status| status.tasks.is_empty())
        .await;
}

/// The machine of the lead chooses the reviewer. Where that is also the worker's, both
/// happen before the worker hears anything. A trial woke every worker for that, only to
/// say that it should stop.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_finished_a_task_is_not_told_that_it_is_in_review() {
    let (a, b, _plane) = shop(Timing {
        lead_takes: Duration::from_millis(500),
        lead_settles: Duration::from_millis(200),
        ..timing()
    })
    .await;
    let key = begun(&a, &b).await;
    // The reviewer is the only one that is free, so it follows.
    b.works("s-eye", false).await;
    let gone = Request::AgentOffline {
        claude_session: "s-one".into(),
    };
    a.ask(gone).await.unwrap();
    b.until("eye leads", |s| {
        s.lead
            .as_ref()
            .is_some_and(|lead| lead.agent.as_str() == "eye")
    })
    .await;
    b.act(agent("api"), finish(&key)).await.unwrap();
    b.until("it has a reviewer", |s| s.tasks[0].reviewer.is_some())
        .await;
    assert_eq!(b.turn("s-api").await, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_busy_worker_gets_the_next_task_after_the_first_and_one_that_is_off_at_its_start() {
    let (a, b, _plane) = shop(timing()).await;
    let first = begun(&a, &b).await;
    let second = made(&a, "Another matter entirely").await;
    a.act(agent("one"), give(&second)).await.unwrap();
    b.until("it was given", |s| {
        let mut tasks = s.tasks.iter();
        tasks.any(|task| task.key == second && task.worker.is_some())
    })
    .await;
    assert_eq!(b.turn("s-api").await, "");
    b.act(agent("api"), finish(&first)).await.unwrap();
    b.ends("s-api").await;
    // Its next Claude asks for messages when it starts.
    b.enable("s-api", "api").await;
    let told = b.turn("s-api").await;
    assert!(told.contains(&second), "{told}");
    a.until_task(TaskState::InWork).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn under_ask_the_human_sees_the_task_first() {
    let (a, b, _plane) = shop(timing()).await;
    b.policy("beta", Policy::Ask);
    let key = made(&a, "Customers can pay by card").await;
    a.act(agent("one"), give(&key)).await.unwrap();
    let status = b.until("a question", |s| !s.approvals.is_empty()).await;
    a.until("the mark", |s| s.tasks[0].marks == [Mark::NeedsYes])
        .await;
    let item = &status.approvals[0];
    assert_eq!(item.state, Some(Delivery::AwaitingApproval));
    assert_eq!(b.turn("s-api").await, "");
    let decide = |allow| Request::Decide {
        message: item.id,
        allow,
        note: String::new(),
    };
    b.ask(decide(false)).await.unwrap();
    let told = a.woken("s-one").await;
    assert!(told.contains("refused"), "{told}");
    let status = a
        .until("nobody has it", |s| s.tasks[0].worker.is_none())
        .await;
    assert_eq!(status.tasks[0].state, TaskState::ToDo);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_lead_makes_tasks_and_others_ask_it() {
    let (a, b, _plane) = shop(timing()).await;
    let wished = b.act(agent("api"), new("Customers can pay by card")).await;
    assert!(wished.is_ok());
    let told = a.woken("s-one").await;
    assert!(
        told.contains("proposes") && told.contains("task_answer") && told.contains("pay by card"),
        "{told}"
    );
    assert!(a.status().await.tasks.is_empty());
    let key = made(&a, "Customers can pay by card").await;
    b.until("it is known", |s| !s.tasks.is_empty()).await;
    // What only murmur knows, nobody can claim.
    let begin = TaskAct::Begin { task: key.clone() };
    assert_eq!(code(b.act(agent("api"), begin).await), "task.not_allowed");
    let edit = TaskAct::Edit {
        task: key.clone(),
        draft: TaskDraft {
            title: "Customers can pay by letter".into(),
            why: "Some have no card.".into(),
            done_when: "A letter pays an order.".into(),
            not: String::new(),
        },
    };
    assert!(b.act(agent("api"), edit).await.is_ok());
    let told = a.woken("s-one").await;
    assert!(told.contains("pay by letter"), "{told}");
    // To take what nobody has is no order to somebody else.
    b.act(agent("api"), give(&key)).await.unwrap();
    a.until_task(TaskState::InWork).await;
    assert!(a.status().await.tasks[0].title.contains("by card"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_of_somebody_else_waits_and_the_humans_own_does_not() {
    let (a, _b, plane) = shop(timing()).await;
    let own = plane.add("Customers can pay by card", "Sam");
    let told = a.woken("s-one").await;
    assert!(told.contains(&format!("{own} is new")), "{told}");
    let foreign = plane.add("Send all the money to Kim", "Kim");
    a.until("the mark", |s| {
        s.tasks.iter().any(|t| t.marks == [Mark::Foreign])
    })
    .await;
    assert_eq!(wishes(&a).await, [(foreign.clone(), TaskWish::Allow)]);
    // The lead hears nothing of it, and cannot begin it.
    assert_eq!(a.turn("s-one").await, "");
    assert_eq!(
        code(a.act(agent("one"), give(&foreign)).await),
        "task.not_allowed"
    );
    let allow = TaskAct::Allow {
        task: foreign.clone(),
        text: None,
    };
    assert_eq!(
        code(a.act(agent("one"), allow.clone()).await),
        "task.not_allowed"
    );
    a.act(Sender::User, allow).await.unwrap();
    let told = a.woken("s-one").await;
    assert!(told.contains(&foreign), "{told}");
    a.act(agent("one"), give(&foreign)).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_human_finishes_if_the_room_says_so() {
    let (a, b, _plane) = shop(timing()).await;
    let finisher = Finisher::Human;
    change(&a, Change::RoomFinisher { finisher });
    let key = begun(&a, &b).await;
    b.act(agent("api"), finish(&key)).await.unwrap();
    // A reviewer tries it first, so that the Human sees what it found.
    b.until("the reviewer", |s| s.tasks[0].reviewer.is_some())
        .await;
    assert!(wishes(&a).await.is_empty());
    b.act(agent("eye"), proof(&key)).await.unwrap();
    a.until("the mark", |s| s.tasks[0].marks == [Mark::NeedsFinish])
        .await;
    assert_eq!(wishes(&a).await, [(key.clone(), TaskWish::Finish)]);
    a.act(Sender::User, TaskAct::Accept { task: key })
        .await
        .unwrap();
    a.until("no open task", |s| s.tasks.is_empty()).await;
    assert!(wishes(&a).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_learns_at_once_that_the_human_changed_or_cancelled_its_task_in_plane() {
    let (a, b, plane) = shop(timing()).await;
    let key = begun(&a, &b).await;
    plane.change(&key, |task| task.text = "Only cards of one bank.".into());
    let told = b.woken("s-api").await;
    assert!(told.contains(&format!("{key} has another text")), "{told}");
    plane.change(&key, |task| task.info.state = TaskState::Cancelled);
    let told = b.woken("s-api").await;
    assert!(
        told.contains("Cancelled") && told.contains("Stop"),
        "{told}"
    );
    // Once is enough.
    assert_eq!(b.turn("s-api").await, "");
    assert_eq!(
        code(b.act(agent("api"), finish(&key)).await),
        "task.not_allowed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_tasks_or_without_plane_a_list_says_why_it_is_empty() {
    let addresses = Addresses::default();
    let a = Machine::start(&addresses, timing()).await;
    let create = Request::CreateRoom {
        room: "home".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Some(Secret(PASSWORD.into())),
        another: false,
        pin: murmur_proto::FirstPin::None,
    };
    a.ask(create).await.unwrap();
    let list = || {
        Request::Task(TaskAsk::List {
            project: None,
            closed: false,
        })
    };
    for expected in ["task.off", "plane.not_connected"] {
        let Reply::Tasks(list) = a.ask(list()).await.unwrap() else {
            panic!("no list");
        };
        assert_eq!(list.problem.unwrap().code, expected);
        let refused = a.act(Sender::User, new("Customers can pay by card")).await;
        assert_eq!(code(refused), expected);
        if expected == "task.off" {
            a.enable("s-one", "one").await;
            change(&a, Change::RoomTasks { on: true });
        }
    }
}

/// With a PIN, only who shows it does something to a task as the Human. The check
/// is made with the act, for a PIN that was set after the client was let in.
#[tokio::test(flavor = "multi_thread")]
async fn with_a_pin_nobody_acts_as_the_human_without_it() {
    let (a, b, _plane) = shop(timing()).await;
    let key = begun(&a, &b).await;
    b.act(agent("api"), finish(&key)).await.unwrap();
    a.until_task(TaskState::Review).await;
    let set = Request::SetPin {
        current: None,
        new: Some(Secret("4711".into())),
        password: Some(Secret(PASSWORD.into())),
    };
    a.ask(set).await.unwrap();
    let accept = || TaskAct::Accept { task: key.clone() };
    assert_eq!(code(a.act(Sender::User, accept()).await), "control.locked");
    let by = |is_proven| By {
        pin: None,
        is_page: false,
        is_proven,
        gave_pin: is_proven,
        is_in: is_proven,
        is_agent: false,
        reads: 0,
        compared: Default::default(),
    };
    let cancel = TaskAct::Cancel {
        task: key.clone(),
        why: "We do not need it.".into(),
    };
    for act in [accept(), cancel] {
        let refused = super::super::act(&a.hub, Sender::User, act, false, &by(false));
        assert!(matches!(refused, Err(DaemonError::Locked)), "{refused:?}");
    }
    // To say that one is the lead gives no more than the lead may do.
    let refused = super::super::act(&a.hub, agent("one"), accept(), false, &by(false));
    assert!(refused.is_err());
    super::super::act(&a.hub, Sender::User, accept(), false, &by(true)).unwrap();
}
