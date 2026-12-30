//! Connecting Plane. Its key must be nowhere but in the request.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{PlaneAsk, PlaneCheck, Reply, Request, Secret, Status};

const PAGE: &str = "https://plane.example.com/shop/projects";

/// A daemon that finds this with a key.
fn finds(state: Status, found: PlaneCheck) -> impl FnMut(&Request) -> Reply + Send {
    let mut others = careful(state);
    move |request| match request {
        Request::Plane(PlaneAsk::Check { .. }) => Reply::PlaneCheck(found.clone()),
        other => others(other),
    }
}

fn connected(world: &World) -> Option<Request> {
    let mut changes = world.changes().into_iter();
    changes.find(|it| matches!(it, Request::Plane(PlaneAsk::Connect { .. })))
}

/// Not on the screen, and not in a question.
fn assert_secret(world: &World) {
    let prompts = world.prompts.lock().unwrap().join("\n");
    let said = world.out.text() + &world.err.text() + &prompts;
    assert!(
        !said.contains(KEY) && !said.contains("0123456789"),
        "{said}"
    );
}

#[tokio::test]
async fn five_steps_lead_to_a_connection() {
    let mut world = World::new();
    world.person(&["1", "nothing", PAGE, "", KEY, "1", "y"]);
    let line = ["plane", "connect"];
    let code = world.run(&line, finds(with_roles(), found())).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let text = world.err.text();
    for part in [
        "Step 1 of 5  Give murmur an account of its own",
        "Whoever gets hold of the key can do all that you can, in every project.",
        "the name of your workspace is missing",
        "https://plane.example.com/shop/settings/members",
        "Gitea, GitHub, Google or a company login",
        "https://plane.example.com/settings/profile/api-tokens",
        "It is kept encrypted on desk and on those that you named",
        "The key is that of murmur, Plane 1.4.1.",
        "OFFICE  The OFFICE project, only to read",
        "Never goes there: messages",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let expected = Request::Plane(PlaneAsk::Connect {
        address: "https://plane.example.com".into(),
        workspace: "shop".into(),
        key: Secret(KEY.into()),
        you: Some(person("Ana")),
        own_account: false,
    });
    assert_eq!(connected(&world), Some(expected));
    assert_secret(&world);
}

#[tokio::test]
async fn an_own_account_needs_a_yes_of_its_own() {
    let own = PlaneCheck {
        is_own_account: true,
        ..found()
    };
    for (typed, is_connected) in [
        (vec!["2", KEY, "n"], false),
        (vec!["2", KEY, "y", "4", "y"], true),
    ] {
        let mut world = World::new();
        world.person(&typed);
        let line = ["plane", "connect", PAGE];
        world.run(&line, finds(with_roles(), own.clone())).await;
        assert!(world.err.text().contains("This is your own account."));
        let sent = connected(&world);
        assert_eq!(sent.is_some(), is_connected, "{}", world.err.text());
        if let Some(Request::Plane(PlaneAsk::Connect {
            own_account, you, ..
        })) = sent
        {
            assert!(own_account && you.is_none());
        }
        assert_secret(&world);
    }
}

/// Even if murmur does not see that the account is theirs.
#[tokio::test]
async fn whoever_uses_their_own_account_can_say_that_it_is_them() {
    let mut world = World::new();
    world.person(&["2", KEY, "1", "y"]);
    let line = ["plane", "connect", PAGE];
    world.run(&line, finds(with_roles(), found())).await;
    let Some(Request::Plane(PlaneAsk::Connect {
        own_account, you, ..
    })) = connected(&world)
    else {
        panic!("{}", world.err.text());
    };
    assert_eq!(you, Some(found().account));
    assert!(own_account);
}

#[tokio::test]
async fn a_key_can_come_from_a_file() {
    let mut world = World::new();
    std::fs::write(world.folder.path().join("key"), format!("{KEY}\nmore\n")).unwrap();
    world.person(&["1", "", "1", "y"]);
    let line = ["plane", "connect", PAGE, "--key-file", "key"];
    assert_eq!(world.run(&line, finds(with_roles(), found())).await, 0);
    let Some(Request::Plane(PlaneAsk::Connect { key, .. })) = connected(&world) else {
        panic!("{}", world.err.text());
    };
    assert_eq!(key, Secret(KEY.into()));
    assert_secret(&world);
}

/// Somebody types the key where it does not belong.
#[tokio::test]
async fn a_key_on_the_command_line_is_never_repeated() {
    let glued = format!("--key={KEY}");
    for line in [
        vec!["plane", "connect", PAGE, "--key-file", KEY],
        vec!["plane", "connect", PAGE, KEY],
        vec!["plane", "connect", &glued],
        vec!["plane", "connect", KEY],
        vec!["plane", KEY],
    ] {
        for json in [false, true] {
            let mut world = World::new();
            world.person(&[]);
            let mut line = line.clone();
            line.extend(json.then_some("--json"));
            assert_ne!(world.run(&line, careful(with_roles())).await, 0);
            assert_secret(&world);
            assert_eq!(world.changes(), [], "{line:?}");
        }
    }
}

#[tokio::test]
async fn a_wrong_key_is_asked_for_again() {
    let mut others = careful(with_roles());
    let daemon = move |request: &Request| match request {
        Request::Plane(PlaneAsk::Check { key, .. }) if key.0 == "wrong" => refuse("plane.key"),
        other => others(other),
    };
    let mut world = World::new();
    world.person(&["1", "", "wrong", "y", KEY, "1", "y"]);
    let line = ["plane", "connect", PAGE];
    assert_eq!(world.run(&line, daemon).await, 0, "{}", world.err.text());
    assert!(connected(&world).is_some());
}

#[tokio::test]
async fn a_key_without_a_project_to_work_in_is_not_kept() {
    let mut useless = found();
    useless.projects.remove(0);
    let mut world = World::new();
    world.person(&["1", "", KEY]);
    let line = ["plane", "connect", PAGE];
    assert_eq!(world.run(&line, finds(with_roles(), useless)).await, 2);
    assert!(
        world
            .err
            .text()
            .contains("no project where agents could work")
    );
    assert_eq!(connected(&world), None);
}

#[tokio::test]
async fn the_connection_is_shown_looked_at_and_ended() {
    let mut world = World::new();
    assert_eq!(world.run(&["plane"], careful(with_tasks())).await, 0);
    let text = world.out.text();
    for part in [
        "Address: https://plane.example.com/shop",
        "Account: murmur",
        "You: Ana",
        "The key is on: desk, laptop",
        "Tasks: on, in SHOP",
        "SHOP: builder@desk, reviewer@laptop",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let mut world = World::new();
    let line = ["plane", "status", "--json"];
    world.run(&line, careful(with_tasks())).await;
    assert_eq!(world.json()["plane"]["workspace"], "shop");
    let mut world = World::new();
    world.run(&line, careful(with_roles())).await;
    assert!(world.json()["plane"].is_null());

    let mut world = World::new();
    let line = ["plane", "look"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert!(
        world
            .out
            .text()
            .contains("SHOP  The SHOP project, used by builder@desk")
    );
    let mut world = World::new();
    assert_eq!(world.run(&line, careful(with_roles())).await, 1);
    assert!(world.err.text().contains("plane.not_connected"));

    let mut state = with_tasks();
    state.plane.as_mut().unwrap().unsent = 2;
    let mut world = World::new();
    world.person(&["y"]);
    let line = ["plane", "disconnect"];
    assert_eq!(world.run(&line, careful(state)).await, 0);
    assert!(world.err.text().contains("2 changes are not in Plane yet"));
    assert_eq!(world.changes(), [Request::Plane(PlaneAsk::Disconnect)]);
}

/// Plane counts requests for each key and minute. Nothing that was typed is wrong.
#[tokio::test]
async fn whoever_asks_too_often_waits_and_types_nothing_again() {
    let mut others = finds(with_roles(), found());
    let mut asked = Vec::new();
    let daemon = move |request: &Request| {
        let name = match request {
            Request::Plane(PlaneAsk::Check { .. }) => "check",
            Request::Plane(PlaneAsk::Connect { .. }) => "connect",
            other => return others(other),
        };
        if asked.contains(&name) {
            return others(request);
        }
        asked.push(name);
        let Reply::Failed(mut failure) = refuse("plane.rate_limit") else {
            panic!("no failure");
        };
        failure.why = "Plane allows 60 a minute; the next is possible in 0 s".into();
        Reply::Failed(failure)
    };
    let mut world = World::new();
    world.person(&["1", "", KEY, "1", "y"]);
    let line = ["plane", "connect", PAGE];
    assert_eq!(world.run(&line, daemon).await, 0, "{}", world.err.text());
    let text = world.err.text();
    assert_eq!(
        text.matches("goes on by itself in 1 s").count(),
        2,
        "{text}"
    );
    assert!(connected(&world).is_some());
    assert_secret(&world);
}

/// Connecting asks Plane so much that the next step of the guide comes too soon.
#[tokio::test]
async fn a_project_that_is_given_right_after_connecting_waits_too() {
    let mut state = with_tasks();
    state.pin_set = true;
    let mut others = careful(state);
    let mut is_first = true;
    let daemon = move |request: &Request| match request {
        Request::Plane(PlaneAsk::Projects) if std::mem::take(&mut is_first) => {
            let Reply::Failed(mut failure) = refuse("plane.rate_limit") else {
                panic!("no failure");
            };
            failure.why = "Plane allows 60 a minute; the next is possible in 0 s".into();
            Reply::Failed(failure)
        }
        other => others(other),
    };
    let mut world = World::new();
    world.person(&["y"]);
    world.pins(&["1234"]);
    let line = ["room", "project", "notes@desk", "SHOP"];
    assert_eq!(world.run(&line, daemon).await, 0, "{}", world.err.text());
    assert!(world.err.text().contains("goes on by itself in 1 s"));
}
