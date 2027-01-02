//! Goals, order and risky work in the terminal.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Planned, Priority, Reply, Request, Risk, TaskAnswer, TaskAsk, TaskPlan, day_end,
};

fn plans(world: &World) -> Vec<(Option<String>, TaskPlan)> {
    let plan = |request| match request {
        Request::Task(TaskAsk::Plan { task, plan, .. }) => match task {
            Planned::Known(key) => Some((Some(key), plan)),
            Planned::New(_) => Some((None, plan)),
        },
        _ => None,
    };
    world.changes().into_iter().filter_map(plan).collect()
}

#[tokio::test]
async fn the_human_plans_by_key() {
    let mut world = World::new();
    world.person(&["y"]);
    let line = [
        "tasks",
        "plan",
        "shop-3",
        "--part-of",
        "shop-2",
        "--after",
        "SHOP-1,shop-2",
        "--risk",
        "money",
        "--priority",
        "urgent",
    ];
    let code = world.run(&line, careful(with_tasks())).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let expected = TaskPlan {
        goal: false,
        part_of: Some("SHOP-2".into()),
        after: Some(vec!["SHOP-1".into(), "SHOP-2".into()]),
        risk: Some(Risk::Money),
        priority: Some(Priority::Urgent),
        ..TaskPlan::default()
    };
    assert_eq!(plans(&world), [(Some("SHOP-3".into()), expected)]);
    let mut world = World::new();
    world.person(&[]);
    let code = world
        .run(&["tasks", "plan", "SHOP-3"], careful(with_tasks()))
        .await;
    assert_ne!(code, 0);
    assert!(
        world.err.text().contains("--part-of"),
        "{}",
        world.err.text()
    );
}

#[tokio::test]
async fn show_says_what_holds_a_task_and_what_you_were_asked() {
    let mut others = careful(with_tasks());
    let daemon = move |request: &Request| {
        let mut reply = others(request);
        if let Reply::Task(task) = &mut reply {
            task.info.place.part_of = Some("SHOP-9".into());
            task.info.place.after = vec!["SHOP-8".into()];
            task.info.place.careful = Some(Risk::Money);
            task.info.place.priority = Priority::High;
            task.info.place.time.start = day_end("2027-01-05");
            task.info.place.not_ready = Some("SHOP-8 is not done yet".into());
            task.answers = vec![TaskAnswer {
                ask: "Which bank?".into(),
                answer: Some("The one from today".into()),
            }];
        }
        reply
    };
    let mut world = World::new();
    assert_eq!(world.run(&["tasks", "show", "SHOP-3"], daemon).await, 0);
    let text = world.out.text();
    for part in [
        "A part of SHOP-9",
        "Comes after SHOP-8",
        "Risky work: money can be lost",
        "Priority: high",
        "Started on 2027-01-05",
        "SHOP-8 is not done yet",
        "Which bank?",
        "The one from today",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
}
