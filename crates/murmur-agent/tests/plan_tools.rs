//! What the lead says about a task besides its text: goal, order, danger and questions.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::work::{shopping, work};
use murmur_proto::{Planned, Request, Risk, TaskAsk, TaskPlan, TaskQuestion};
use serde_json::{Value, json};

fn payment() -> Value {
    json!({
        "title": "Clienții pot plăti cu cardul direct din coș",
        "why": "Mulți renunță la comandă, pentru că pot plăti doar prin transfer.",
        "done_when": ["Un client plătește cu cardul."],
        "can_go_wrong": "money",
    })
}

fn plans(requests: &[Request]) -> Vec<(TaskPlan, bool)> {
    let plan = |request: &Request| match request {
        Request::Task(TaskAsk::Plan { plan, sure, .. }) => (plan.clone(), *sure),
        other => panic!("{other:?}"),
    };
    requests.iter().map(plan).collect()
}

#[tokio::test]
async fn a_task_is_written_together_with_its_place() {
    let (fake, mut client) = shopping().await;
    let mut task = payment();
    task["part_of"] = " SHOP-10 ".into();
    task["after"] = json!(["SHOP-1", ""]);
    task["questions"] = json!([{"ask": "Ce bănci folosim?", "proposed": "Doar banca de acum."}]);
    let (text, failed) = client.call("task_new", task).await;
    assert!(!failed, "{text}");
    let expected = TaskPlan {
        goal: false,
        part_of: Some("SHOP-10".into()),
        after: Some(vec!["SHOP-1".into()]),
        risk: Some(Risk::Money),
        questions: vec![TaskQuestion {
            ask: "Ce bănci folosim?".into(),
            proposed: "Doar banca de acum.".into(),
        }],
        ..TaskPlan::default()
    };
    assert_eq!(plans(&work(&fake)), [(expected, false)]);
}

/// An agent in a hurry says that nothing can go wrong with a payment.
#[tokio::test]
async fn nothing_can_go_wrong_with_a_payment_is_doubted_once() {
    let (fake, mut client) = shopping().await;
    fake.state().work.lead = "builder@desk".parse().ok();
    let mut task = payment();
    task["can_go_wrong"] = "nothing".into();
    let (text, failed) = client.call("task_new", task.clone()).await;
    assert!(failed && text.contains("can_go_wrong"), "{text}");
    assert_eq!(work(&fake), []);
    task["sure"] = true.into();
    let (text, failed) = client.call("task_new", task).await;
    assert!(!failed, "{text}");
    assert_eq!(plans(&work(&fake))[0].0.risk, Some(Risk::Nothing));
}

#[tokio::test]
async fn a_plan_is_changed_by_key_and_never_empty() {
    let (fake, mut client) = shopping().await;
    let (text, failed) = client.call("task_plan", json!({"task": "SHOP-1"})).await;
    assert!(failed && text.contains("it says nothing"), "{text}");
    // An empty list takes the order away. Without the word, it stays.
    let none = json!({"task": "SHOP-1", "priority": "none"});
    assert!(!client.call("task_plan", none).await.1);
    let plan = plans(&work(&fake)).pop().unwrap().0;
    assert_eq!(plan.priority, Some(murmur_proto::Priority::None));
    for (arguments, after) in [
        (json!({"task": "SHOP-1", "after": []}), Some(vec![])),
        (json!({"task": "SHOP-1", "can_go_wrong": "access"}), None),
    ] {
        let (text, failed) = client.call("task_plan", arguments).await;
        assert!(!failed, "{text}");
        let asked = work(&fake).pop().unwrap();
        let Request::Task(TaskAsk::Plan { task, plan, .. }) = asked else {
            panic!("{asked:?}");
        };
        assert_eq!(task, Planned::Known("SHOP-1".into()));
        assert_eq!(plan.after, after);
    }
}
