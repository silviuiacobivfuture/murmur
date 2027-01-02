//! `murmur tasks check`, and `murmur room check` with `once`.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{Check, GateSet, Reply, Request, TaskAsk};

type Asked = (Option<String>, Option<String>, Check, Option<GateSet>);

fn gates(world: &World) -> Vec<Asked> {
    let asks = world.changes().into_iter();
    let asks = asks.filter_map(|request| match request {
        Request::Task(TaskAsk::Gate {
            task,
            project,
            check,
            set,
        }) => Some((task, project, check, set)),
        _ => None,
    });
    asks.collect()
}

fn daemon() -> impl FnMut(&Request) -> Reply + Send {
    let mut others = careful(with_tasks());
    move |request| match request {
        Request::Task(TaskAsk::Gate {
            task: Some(task), ..
        }) => others(&Request::Task(TaskAsk::Show { task: task.clone() })),
        Request::Task(TaskAsk::Gate { .. }) => Reply::Done,
        request => others(request),
    }
}

#[tokio::test]
async fn each_word_is_sent_as_it_is_said() {
    let task = || Some("SHOP-3".to_owned());
    for (line, expected, said) in [
        (
            "tasks check shop-3 review off",
            (task(), None, Check::Review, Some(GateSet::Off)),
            "is off for SHOP-3",
        ),
        (
            "tasks check SHOP-3 program once",
            (task(), None, Check::Program, Some(GateSet::Once)),
            "is passed once for SHOP-3",
        ),
        (
            "tasks check SHOP-3 you-finish project",
            (task(), None, Check::YouFinish, None),
            "is as in the project for SHOP-3",
        ),
        (
            "room check SHOP program once",
            (
                None,
                Some("SHOP".into()),
                Check::Program,
                Some(GateSet::Once),
            ),
            "by each open task of SHOP",
        ),
    ] {
        let mut world = World::new();
        world.person(&[]);
        let words: Vec<_> = line.split(' ').collect();
        let code = world.run(&words, daemon()).await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(gates(&world), [expected], "{line}");
        let text = world.out.text();
        assert!(text.contains(said), "{said} in {text}");
    }
}
