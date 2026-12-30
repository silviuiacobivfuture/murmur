//! What a room has, and changes to it that need the Human's yes.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Change, ChangeAsk, Finisher, HumanInfo, Lack, Language, PlaneId, ProjectRef, Reply, Request,
    RoomAsk, Sender, Status, WorkRole,
};

/// The texts and roles that were sent.
fn patch(world: &World) -> murmur_proto::RoomPatch<murmur_core::Address> {
    let changes = world.changes();
    let patch = changes.iter().find_map(|request| match request {
        Request::Room(RoomAsk::Change { patch, .. }) => Some(patch.clone()),
        _ => None,
    });
    patch.unwrap_or_else(|| panic!("{changes:?} {}", world.err.text()))
}

fn asked(world: &World) -> Vec<(Sender, murmur_proto::NamedChange, String)> {
    let changes = world.changes().into_iter();
    let ask = |request| match request {
        Request::Change(ChangeAsk::Ask { from, change, why }) => Some((from, change, why)),
        _ => None,
    };
    changes.filter_map(ask).collect()
}

/// The yes and no to changes that were sent, with the outcome that they name.
fn answers(world: &World) -> Vec<(bool, String)> {
    let changes = world.changes().into_iter();
    let answer = |request| match request {
        Request::Change(ChangeAsk::Answer { allow, seen, id }) => {
            assert_eq!(id, CHANGE);
            Some((allow, seen))
        }
        _ => None,
    };
    changes.filter_map(answer).collect()
}

fn with_pin() -> Status {
    Status {
        pin_set: true,
        ..with_tasks()
    }
}

/// What `murmur room` prints.
async fn shown(state: Status) -> String {
    let mut world = World::new();
    assert_eq!(world.run(&["room"], careful(state)).await, 0);
    world.out.text()
}

#[tokio::test]
async fn a_room_is_shown_in_full() {
    let mut state = with_tasks();
    state.lead = Some("notes@desk".parse().unwrap());
    state.humans = vec![HumanInfo {
        name: Some(label("ann")),
        is_owner: true,
        is_you: true,
        machines: vec![label("desk")],
    }];
    let text = shown(state).await;
    let mut at = 0;
    for part in [
        "home\n",
        "Ready: it has a lead and a worker.",
        "Lead\n  notes@desk\n",
        "Project SHOP\n  builder@desk, worker\n  reviewer@laptop, reviewer\n",
        "Everything that customers see",
        "Written by you",
        "Messages between its agents: not set",
        "Tasks: on, in SHOP",
        "Language of tasks: English",
        "Who finishes tasks: a reviewer",
        "Tasks that others write: you are asked before one begins",
        "SHOP, The shop: 3 open tasks, “Checking” means Review",
        "Machines\n  desk, ",
        "ann, which is you, owns the room",
        "PIN of this room: not set",
        "Default password for new rooms here: not set",
        "Default PIN for new rooms here: not set",
    ] {
        let next = text[at..].find(part);
        at += next.unwrap_or_else(|| panic!("{part} is missing or too early: {text}"));
    }
}

#[tokio::test]
async fn a_room_says_what_it_lacks_and_for_whom_its_policy_does_not_count() {
    let mut state = with_tasks();
    state.settings.lacks = vec![Lack::Lead, Lack::Worker];
    state.settings.approval = Some(murmur_core::Policy::Auto);
    state.settings.agents[1].counts = false;
    let text = shown(state).await;
    assert!(text.contains("needs a lead and a worker"), "{text}");
    assert!(text.contains("Messages between its agents: auto"), "{text}");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let part = "Without a project notes@desk, gets no tasks. It came later";
    assert!(text.contains(part), "{text}");
    assert!(
        text.contains("`murmur policy include notes@desk`"),
        "{text}"
    );

    let mut world = World::new();
    assert_eq!(world.run(&["room"], daemon(empty(), vec![])).await, 0);
    assert!(world.out.text().contains("murmur setup"));
}

#[tokio::test]
async fn a_room_as_json_has_all_that_is_shown() {
    let mut world = World::new();
    let mut others = careful(with_tasks());
    let daemon = move |request: &Request| match request {
        Request::Defaults(_) => Reply::Defaults {
            password: true,
            pin: false,
        },
        other => others(other),
    };
    assert_eq!(world.run(&["room", "--json"], daemon).await, 0);
    let json = world.json();
    assert_eq!(json["room"], "home");
    assert_eq!(json["settings"]["projects"][0]["key"], "SHOP");
    assert_eq!(json["settings"]["agents"][0]["project"], "SHOP");
    assert_eq!(json["defaults"]["password"], true);
    assert_eq!(json["defaults"]["pin"], false);
}

#[tokio::test]
async fn texts_are_written_put_back_and_removed() {
    let mut world = World::new();
    let line = ["room", "set", "purpose", "Something new"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(patch(&world).purpose.as_deref(), Some("Something new"));

    let mut world = World::new();
    let line = ["room", "set", "purpose", "--back"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(patch(&world).purpose.as_deref(), Some("The old purpose"));

    let mut world = World::new();
    std::fs::write(world.folder.path().join("rules.md"), "One\nTwo\n").unwrap();
    let line = ["room", "set", "rules", "--file", "rules.md"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(patch(&world).rules.as_deref(), Some("One\nTwo"));

    let mut world = World::new();
    world.stdin("When the tests pass\n");
    let line = ["room", "set", "done"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(patch(&world).done.as_deref(), Some("When the tests pass"));

    let mut world = World::new();
    let line = ["room", "set", "language", "ro"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(patch(&world).language, Some(Language::Romanian));
}

#[tokio::test]
async fn what_cannot_be_is_refused_before_anything_is_sent() {
    let long = "x".repeat(501);
    for (line, code) in [
        (vec!["set", "rules", "--back"], "cli.usage"),
        (vec!["set", "language", "xx"], "cli.usage"),
        (vec!["set", "purpose", &long], "room.text_too_long"),
        (vec!["role", "builder@desk", "none", "worker"], "cli.usage"),
        (vec!["role", "builder", "worker"], "address.invalid"),
        // Nobody can choose from a list here.
        (vec!["project", "builder@desk"], "cli.needs_input"),
    ] {
        let mut world = World::new();
        let line: Vec<_> = ["room"].into_iter().chain(line).collect();
        assert_ne!(world.run(&line, careful(with_tasks())).await, 0);
        assert!(world.err.text().contains(code), "{}", world.err.text());
        assert_eq!(world.changes(), [], "{line:?}");
    }
}

#[tokio::test]
async fn an_agent_can_have_several_roles_or_none() {
    let mut world = World::new();
    let line = ["room", "role", "builder@desk", "reviewer", "worker"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let roles = &patch(&world).roles[0].roles;
    assert_eq!(roles, &[WorkRole::Worker, WorkRole::Reviewer]);
    assert!(world.out.text().contains("is worker and reviewer now"));

    let mut world = World::new();
    let line = ["room", "role", "builder@desk", "none"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert!(patch(&world).roles[0].roles.is_empty());
}

#[tokio::test]
async fn the_human_sees_what_a_change_does_and_says_yes_once() {
    let mut world = World::new();
    world.person(&["y"]);
    world.pins(&["1234"]);
    let line = ["policy", "set", "auto", "@all"];
    assert_eq!(world.run(&line, careful(with_pin())).await, 0);
    let shown = world.err.text();
    for part in [
        "Messages between the agents of the room: not set -> auto",
        "From then on, without asking you:",
        "builder@desk -> reviewer@laptop",
        "laptop has an old version",
        "agents with a policy of their own",
    ] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    assert_eq!(answers(&world), [(true, "one".into())]);
    // The PIN comes before the request, so a wrong one leaves nothing behind.
    let sent = world.changes();
    let unlocked = sent
        .iter()
        .position(|it| matches!(it, Request::Unlock { .. }));
    let ask = |it: &Request| matches!(it, Request::Change(ChangeAsk::Ask { .. }));
    assert!(unlocked < sent.iter().position(ask), "{sent:?}");
}

/// Reading the projects needs the PIN too, and it is one command.
#[tokio::test]
async fn the_pin_is_asked_for_once_in_a_command() {
    let mut others = careful(with_pin());
    let mut is_locked = true;
    let daemon = move |request: &Request| match request {
        Request::Unlock { .. } => {
            is_locked = false;
            Reply::Done
        }
        Request::Plane(_) if is_locked => refuse("control.locked"),
        other => others(other),
    };
    let mut world = World::new();
    world.person(&["y"]);
    world.pins(&["1234"]);
    let line = ["room", "project", "builder@desk", "SHOP"];
    assert_eq!(world.run(&line, daemon).await, 0, "{}", world.err.text());
    assert_eq!(answers(&world), [(true, "one".into())]);
}

#[tokio::test]
async fn a_no_and_a_missing_pin_send_nothing() {
    let mut world = World::new();
    world.person(&["n"]);
    let line = ["policy", "set", "auto", "@all"];
    world.run(&line, careful(with_pin())).await;
    assert!(asked(&world).is_empty() && answers(&world).is_empty());

    let mut world = World::new();
    world.person(&[]);
    assert_eq!(world.run(&line, careful(with_tasks())).await, 1);
    assert!(world.err.text().contains("change.needs_pin"));
    assert!(asked(&world).is_empty());
}

#[tokio::test]
async fn a_yes_counts_only_for_what_was_shown() {
    let mut world = World::new();
    world.person(&["y", "n"]);
    world.pins(&["1234"]);
    let mut others = careful(with_pin());
    let daemon = move |request: &Request| match request {
        Request::Change(ChangeAsk::Ask { change, .. }) => Reply::ChangeWaits {
            change: wanted(change.clone(), "another"),
        },
        other => others(other),
    };
    let line = ["policy", "set", "auto", "@all"];
    assert_ne!(world.run(&line, daemon).await, 0);
    assert!(
        world
            .err
            .text()
            .contains("Something changed since you looked")
    );
    assert_eq!(answers(&world), [(false, String::new())]);
}

/// All that loosens or decides something in a room, for the one who is not the
/// Human at a terminal: it waits, and nobody says yes.
#[tokio::test]
async fn without_the_human_changes_only_wait() {
    let lines: [&[&str]; 10] = [
        &["policy", "set", "auto", "@all"],
        &["policy", "set", "auto", "builder@desk", "--as", "builder"],
        &["policy", "clear", "@all"],
        &["policy", "include", "builder@desk"],
        &["room", "tasks", "off"],
        &["room", "project", "builder@desk", "SHOP"],
        &["room", "project", "builder@desk", "none"],
        &["room", "finisher", "reviewer"],
        &["room", "others", "begin"],
        &["room", "rename", "home", "house"],
    ];
    for line in lines {
        for how in ["claude", "json", "script"] {
            let mut world = World::new();
            if how != "script" {
                world.person(&[]);
                world.pins(&[]);
            }
            world.env.inside_claude = how == "claude";
            let mut line = line.to_vec();
            line.extend((how == "json").then_some("--json"));
            let code = world.run(&line, careful(with_tasks())).await;
            assert_eq!(code, 0, "{line:?} {how} {}", world.err.text());
            assert_eq!(asked(&world).len(), 1, "{line:?} {how}");
            assert_eq!(answers(&world), [], "{line:?} {how}");
            let arranged = |it: &Request| matches!(it, Request::Arrange(_));
            assert!(!world.changes().iter().any(arranged), "{line:?} {how}");
        }
    }
}

#[tokio::test]
async fn changes_have_what_was_typed() {
    let agent = || "builder@desk".parse().unwrap();
    let shop = |review: Option<&str>| Change::Work {
        agent: agent(),
        project: Some(ProjectRef {
            id: PlaneId("id of SHOP".into()),
            key: "SHOP".into(),
            review: review.map(|id| PlaneId(id.into())),
        }),
    };
    let finisher = Finisher::Human;
    let nothing = Change::Work {
        agent: agent(),
        project: None,
    };
    let project = ["project", "builder@desk"];
    let lines = [
        ([&project[..], &["shop"]].concat(), shop(Some("checking"))),
        (
            [&project[..], &["SHOP", "--review", "doing"]].concat(),
            shop(Some("doing")),
        ),
        (
            [&project[..], &["SHOP", "--review", "none"]].concat(),
            shop(None),
        ),
        ([&project[..], &["none"]].concat(), nothing),
        (vec!["finisher", "me"], Change::RoomFinisher { finisher }),
        (
            vec!["others", "ask"],
            Change::RoomLeadBegins { allowed: false },
        ),
        (vec!["tasks", "on"], Change::RoomTasks { on: true }),
    ];
    for (line, expected) in lines {
        let mut world = World::new();
        let whom = ["--as", "builder", "--why", "We need it"];
        let line: Vec<_> = ["room"].into_iter().chain(line).chain(whom).collect();
        assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
        let from = Sender::Agent(label("builder"));
        assert_eq!(asked(&world), [(from, expected, "We need it".into())]);
    }
}

#[tokio::test]
async fn a_project_that_is_only_to_read_is_refused() {
    let mut world = World::new();
    let line = ["room", "project", "builder@desk", "OFFICE"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 2);
    assert!(world.err.text().contains("only read OFFICE"));
    assert!(asked(&world).is_empty());
}

#[tokio::test]
async fn how_it_is_already_is_no_error() {
    for line in [
        ["room", "tasks", "on"].as_slice(),
        &["room", "role", "builder@desk", "worker"],
    ] {
        let mut world = World::new();
        world.person(&[]);
        let mut others = careful(with_tasks());
        let daemon = move |request: &Request| match request {
            Request::Change(_) | Request::Room(_) => refuse("change.nothing"),
            other => others(other),
        };
        assert_eq!(world.run(line, daemon).await, 0);
        assert!(world.out.text().contains("how it is already"));
    }
}

/// The key opens two projects, and agents can work in one of them.
#[tokio::test]
async fn the_project_is_chosen_from_those_that_the_key_opens() {
    let mut world = World::new();
    world.person(&["1", "y"]);
    world.pins(&["1234"]);
    let line = ["room", "project", "notes@desk"];
    assert_eq!(world.run(&line, careful(with_pin())).await, 0);
    let shown = world.err.text();
    assert!(shown.contains("1  SHOP"), "{shown}");
    assert!(!shown.contains("OFFICE"), "{shown}");
    assert!(
        shown.contains("Project of notes@desk: none -> SHOP"),
        "{shown}"
    );
    let [(_, Change::Work { project, .. }, _)] = &asked(&world)[..] else {
        panic!("{:?}", world.changes());
    };
    assert_eq!(project.as_ref().unwrap().key, "SHOP");
}

#[tokio::test]
async fn a_policy_is_for_everybody_an_agent_or_a_machine() {
    let mut world = World::new();
    let line = ["policy", "set", "auto", "@shop"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 2);
    assert!(
        world.err.text().contains("use @all"),
        "{}",
        world.err.text()
    );
    assert_eq!(world.changes(), []);
}

/// What was a command until 0.4 is as unknown as any other, and the hint helps.
#[tokio::test]
async fn teams_is_no_command() {
    let mut world = World::new();
    assert_eq!(world.alone(&["teams"]).await, 2);
    let text = world.err.text();
    assert!(text.contains("did you mean `room`?"), "{text}");
}
