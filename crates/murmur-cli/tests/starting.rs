//! `murmur agents start` and what belongs to it.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Failure, NewAgent, Reply, Request, Secret, Sender, StartAsk, StartFolders, StartInfo,
    StartReply, StartStep, Starts, Status, WorkRole,
};

fn begun() -> StartInfo {
    StartInfo {
        id: "1a".into(),
        name: Some(label("api")),
        lead: false,
        window: true,
        folder: "/work".into(),
        step: StartStep::Asked,
        since: NOW,
        failure: None,
        hint: None,
        wish: None,
    }
}

/// A daemon that shows one step after the other.
fn steps(steps: Vec<StartInfo>) -> impl FnMut(&Request) -> Reply + Send {
    let mut steps = steps.into_iter().peekable();
    let mut now = None;
    let mut has_begun = false;
    move |request| match request {
        Request::Status => {
            if has_begun && let Some(next) = steps.next() {
                now = Some(next);
            }
            let mut status: Status = status();
            for machine in &mut status.machines {
                machine.facts.get_or_insert_default().starts = Some(Starts {
                    now: now.iter().cloned().collect(),
                    ..Starts::default()
                });
            }
            Reply::Status(status)
        }
        Request::Start(StartAsk::Wish { .. } | StartAsk::Allow { .. } | StartAsk::Stop { .. }) => {
            Reply::Start(StartReply::Done)
        }
        Request::Start(_) => {
            has_begun = true;
            Reply::Start(StartReply::Begun { id: "1a".into() })
        }
        _ => Reply::Done,
    }
}

#[tokio::test]
async fn it_tells_each_step_until_the_agent_joined() {
    let mut world = World::new();
    let all = [
        StartStep::Asked,
        StartStep::Opened,
        StartStep::Running,
        StartStep::Joined,
    ];
    let all = all.map(|step| StartInfo { step, ..begun() });
    let line = [
        "agents",
        "start",
        "--on",
        "laptop",
        "--folder",
        "/work/shop",
        "--name",
        "api",
        "--role",
        "reviewer",
        "--model",
        "opus",
    ];
    assert_eq!(
        world.run(&line, steps(all.to_vec())).await,
        0,
        "{}",
        world.err.text()
    );
    let agent = NewAgent {
        folder: Some("/work/shop".into()),
        name: Some(label("api")),
        roles: vec![WorkRole::Reviewer],
        model: Some("opus".into()),
        ..NewAgent::default()
    };
    let machine = label("laptop");
    assert_eq!(
        world.changes(),
        [Request::Start(StartAsk::New { machine, agent })]
    );
    let told = world.err.text();
    for step in ["laptop opens a window", "The window is open", "Claude runs"] {
        assert!(told.contains(step), "{step}: {told}");
    }
    assert!(world.out.text().contains("api@laptop is in the room now"));
}

#[tokio::test]
async fn a_start_that_stops_says_why() {
    let mut world = World::new();
    let failure = Failure {
        code: "start.closed".into(),
        message: "Claude ended before it joined".into(),
        why: "w".into(),
        fix: "f".into(),
    };
    let stopped = StartInfo {
        failure: Some(failure),
        ..begun()
    };
    let code = world
        .run(&["agents", "start", "--no-window"], steps(vec![stopped]))
        .await;
    assert_eq!(code, 1);
    assert!(world.err.text().contains("Claude ended before it joined"));
    let Request::Start(StartAsk::New { agent, .. }) = &world.changes()[0] else {
        panic!("{:?}", world.changes());
    };
    assert_eq!(agent.window, Some(false));
}

#[tokio::test]
async fn a_window_can_be_asked_for_and_is_not_by_itself() {
    let failure = Failure {
        code: "start.closed".into(),
        message: "m".into(),
        why: "w".into(),
        fix: "f".into(),
    };
    for (flag, window) in [(None, None), (Some("--window"), Some(true))] {
        let mut world = World::new();
        let line: Vec<_> = ["agents", "start"].into_iter().chain(flag).collect();
        world
            .run(
                &line,
                steps(vec![StartInfo {
                    failure: Some(failure.clone()),
                    ..begun()
                }]),
            )
            .await;
        let Request::Start(StartAsk::New { agent, .. }) = &world.changes()[0] else {
            panic!("{:?}", world.changes());
        };
        assert_eq!(agent.window, window);
    }
}

#[tokio::test]
async fn an_agent_can_only_ask() {
    let mut world = World::new();
    let line = [
        "agents", "start", "--on", "laptop", "--as", "api", "--why", "to help",
    ];
    assert_eq!(world.run(&line, steps(vec![])).await, 0);
    let wish = StartAsk::Wish {
        machine: label("laptop"),
        from: Sender::Agent(label("api")),
        name: None,
        why: "to help".into(),
    };
    assert_eq!(world.changes(), [Request::Start(wish)]);
}

#[tokio::test]
async fn the_yes_shows_its_terms_before_the_pin_and_no_agent_can_give_it() {
    let line = [
        "agents",
        "allow-start",
        "on",
        "--on",
        "laptop",
        "--folder",
        "/work",
    ];
    let mut world = World::new();
    world.pins(&["2468"]);
    assert_eq!(
        world.run(&line, steps(vec![])).await,
        0,
        "{}",
        world.err.text()
    );
    let told = world.err.text();
    assert!(told.contains("everything inside them: /work"), "{told}");
    assert!(told.contains("has your rights"), "{told}");
    let allow = StartAsk::Allow {
        machine: label("laptop"),
        allowed: true,
        folders: Some(StartFolders {
            list: vec!["/work".into()],
            any: false,
        }),
        pin: Secret("2468".into()),
        before: None,
        password: None,
    };
    assert_eq!(world.changes(), [Request::Start(allow)]);

    let mut world = World::new();
    world.pins(&["2468"]);
    world.env.inside_claude = true;
    assert_ne!(world.run(&line, steps(vec![])).await, 0);
    assert!(world.changes().is_empty());
}

#[tokio::test]
async fn stopping_is_asked_first() {
    let line = ["agents", "stop", "api@laptop"];
    let mut world = World::new();
    world.person(&["n"]);
    assert_ne!(world.run(&line, steps(vec![])).await, 0);
    assert!(world.changes().is_empty());
    let mut world = World::new();
    let sure = [&line[..], &["--yes"]].concat();
    assert_eq!(world.run(&sure, steps(vec![])).await, 0);
    let agent = "api@laptop".parse().unwrap();
    assert_eq!(world.changes(), [Request::Start(StartAsk::Stop { agent })]);
}
