//! One goal from its beginning to its end, with everything that comes in between: an
//! order, a question, risky work, a Plane that is away and a worker that is closed.

use murmur_proto::{Mark, Risk, TaskPlan, TaskQuestion, TaskWish, Waiting};

use super::{
    flow::{code, wishes},
    plan::{key_of, plan, until},
    *,
};

const CARD: &str = "Customers can pay by card";
const RECEIPT: &str = "A receipt arrives by letter";
const GIFT: &str = "Friends can get a gift";
const PRICES: &str = "Prices are shown with taxes";

/// Its worker finishes it, and the reviewer accepts it.
async fn done(b: &Machine, key: &str) {
    b.act(agent("api"), finish(key)).await.unwrap();
    until(b, key, "the reviewer", |task| task.reviewer.is_some()).await;
    b.act(agent("eye"), proof(key)).await.unwrap();
}

/// The message that hands a task to its worker.
async fn begins(b: &Machine, key: &str) {
    let told = b.woken("s-api").await;
    let is_it = told.contains("yours now") && told.contains(&format!("{key}: "));
    assert!(is_it, "{key} in {told}");
    until(b, key, "work", |task| task.state == TaskState::InWork).await;
}

/// The Human answers with what the lead proposed.
async fn answers(machine: &Machine, wanted: &str) {
    let Reply::Inbox { items, .. } = machine.ask(Request::Inbox).await.unwrap() else {
        panic!("no inbox");
    };
    let mut found = items.into_iter().filter_map(|item| match item.what {
        Waiting::Question { item } => Some(item),
        _ => None,
    });
    let item = found.next().unwrap();
    let send = |engine: &mut Engine| {
        let to = murmur_core::Recipient::Agent("one@alpha".parse().unwrap());
        let answer = murmur_engine::Draft {
            text: wanted.into(),
            reply_to: Some(item.id),
            ..murmur_engine::Draft::default()
        };
        engine.send(Sender::User, &to, answer, now())
    };
    machine.hub.update(send).unwrap();
    machine.hub.tell(murmur_proto::Activity::HistoryChanged);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_goal_of_four_tasks_goes_all_the_way() {
    let quick = Timing {
        missing: Duration::from_millis(300),
        give_back: Duration::from_secs(2),
        ..timing()
    };
    let (a, b, plane) = shop(quick).await;
    let goal = TaskPlan {
        goal: true,
        ..TaskPlan::default()
    };
    let title = "Customers buy without calling us";
    plan(&a, title, goal).await.unwrap();
    let goal = key_of(&a, &b, title).await;
    let mut keys: Vec<String> = Vec::new();
    for (title, after, risk, asks) in [
        (CARD, None, Risk::Money, false),
        (RECEIPT, Some(0), Risk::Nothing, false),
        (GIFT, None, Risk::Nothing, true),
        (PRICES, None, Risk::Nothing, false),
    ] {
        let question = TaskQuestion {
            ask: "How much is a gift?".into(),
            proposed: "At most 20 euro".into(),
        };
        let part = TaskPlan {
            part_of: Some(goal.clone()),
            after: after.map(|one: usize| vec![keys[one].clone()]),
            risk: Some(risk),
            questions: if asks { vec![question] } else { Vec::new() },
            ..TaskPlan::default()
        };
        plan(&a, title, part).await.unwrap();
        let key = key_of(&a, &b, title).await;
        a.act(agent("one"), give(&key)).await.unwrap();
        keys.push(key);
    }
    let [card, receipt, gift, prices] = keys.as_slice() else {
        panic!("{keys:?}");
    };
    // Only the last one has nothing in its way, and the work begins without the Human.
    begins(&b, prices).await;
    let waits = [(card.clone(), TaskWish::Allow)];
    assert_eq!(wishes(&a).await, waits);
    // Plane goes away in the middle. The work goes on, and Plane gets it later.
    plane.is_gone();
    done(&b, prices).await;
    until(&a, &goal, "one is done", |task| {
        task.place.parts == Some((1, 4))
    })
    .await;
    let plane = plane.again(&a, &b);
    // The Human answers one, and allows the other.
    answers(&b, "At most 20 euro").await;
    begins(&b, gift).await;
    // Else the other machine still shows the state of before, which looks the same as later.
    until(&a, gift, "work", |task| task.state == TaskState::InWork).await;
    // Its Claude is closed in the middle, and comes back.
    b.ends("s-api").await;
    until(&a, gift, "it is back", |task| task.state == TaskState::ToDo).await;
    b.enable("s-api", "api").await;
    b.works("s-api", false).await;
    let told = b.woken("s-api").await;
    assert!(told.contains(gift.as_str()), "{told}");
    until(&b, gift, "work", |task| task.state == TaskState::InWork).await;
    done(&b, gift).await;
    let seen = b
        .until("the text", |s| s.tasks.iter().any(|one| one.key == *card))
        .await;
    let seen = seen.tasks.into_iter().find(|one| one.key == *card).unwrap();
    let allow = TaskAct::Allow {
        task: card.clone(),
        text: Some(seen.seen),
    };
    b.act(Sender::User, allow).await.unwrap();
    begins(&b, card).await;
    b.act(agent("api"), finish(card)).await.unwrap();
    until(&b, card, "the reviewer", |task| task.reviewer.is_some()).await;
    b.act(agent("eye"), proof(card)).await.unwrap();
    // Money: the Human finishes it, and nothing that comes after it begins before.
    until(&a, card, "it waits for them", |task| {
        task.marks == [Mark::NeedsFinish]
    })
    .await;
    let refused = b
        .act(agent("eye"), TaskAct::Accept { task: card.clone() })
        .await;
    assert_eq!(code(refused), "task.not_allowed");
    assert_eq!(b.turn("s-api").await, "");
    let accept = |task: &String| TaskAct::Accept { task: task.clone() };
    a.act(Sender::User, accept(card)).await.unwrap();
    begins(&b, receipt).await;
    done(&b, receipt).await;
    until(&b, &goal, "its review", |task| {
        task.state == TaskState::Review && task.reviewer.is_some()
    })
    .await;
    b.act(agent("eye"), proof(&goal)).await.unwrap();
    until(&a, &goal, "the Human", |task| {
        task.marks == [Mark::NeedsFinish]
    })
    .await;
    a.act(Sender::User, accept(&goal)).await.unwrap();
    for machine in [&a, &b] {
        machine
            .until("the end", |status| status.tasks.is_empty())
            .await;
    }
    let is_done = |task: &murmur_proto::Task| task.info.state == TaskState::Done;
    let in_plane = async {
        while !plane.tasks.lock().unwrap().iter().all(is_done) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, in_plane).await.expect("Plane has it");
}
