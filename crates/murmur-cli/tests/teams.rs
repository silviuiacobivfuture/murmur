//! What a team has, and changes to it that need the Human's yes.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::{Line, Policy, Verdict};
use murmur_proto::{
    ArrangeAsk, Change, ChangeAsk, Finisher, Language, PlaneId, Reply, Request, Sender, Status,
    TeamAsk, TeamRole,
};

/// The team change that was sent.
fn patch(world: &World) -> murmur_proto::TeamPatch<murmur_core::Address> {
    let changes = world.changes();
    let patch = changes.iter().find_map(|request| match request {
        Request::Team(TeamAsk::Change { patch, .. }) => Some(patch.clone()),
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

#[tokio::test]
async fn a_team_is_shown_in_full_and_in_a_list() {
    let mut world = World::new();
    assert_eq!(world.run(&["teams"], careful(with_tasks())).await, 0);
    let text = world.out.text();
    assert!(text.contains("Everything that customers see"), "{text}");
    assert!(text.contains("builder@desk (worker)"), "{text}");
    assert!(text.contains("Tasks: on, in SHOP"), "{text}");

    let mut world = World::new();
    let line = ["teams", "show", "@core"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let text = world.out.text();
    for part in [
        "Written by you",
        "reviewer@laptop (reviewer)",
        "Who finishes tasks: a reviewer",
        "Language of tasks: English",
        "“Checking” means Review",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }

    let mut world = World::new();
    let line = ["teams", "show", "core", "--json"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let team = &world.json()["team"];
    assert_eq!(team["settings"]["projects"][0]["key"], "SHOP");
}

#[tokio::test]
async fn texts_are_written_put_back_and_removed() {
    let mut world = World::new();
    let line = ["teams", "set", "core", "purpose", "Something new"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(patch(&world).purpose.as_deref(), Some("Something new"));

    let mut world = World::new();
    let line = ["teams", "set", "core", "purpose", "--back"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(patch(&world).purpose.as_deref(), Some("The old purpose"));

    let mut world = World::new();
    std::fs::write(world.folder.path().join("rules.md"), "One\nTwo\n").unwrap();
    let line = ["teams", "set", "core", "rules", "--file", "rules.md"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(patch(&world).rules.as_deref(), Some("One\nTwo"));

    let mut world = World::new();
    world.stdin("When the tests pass\n");
    let line = ["teams", "set", "core", "done"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(patch(&world).done.as_deref(), Some("When the tests pass"));

    let mut world = World::new();
    let line = ["teams", "set", "core", "language", "ro"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(patch(&world).language, Some(Language::Romanian));
}

#[tokio::test]
async fn what_cannot_be_is_refused_before_anything_is_sent() {
    let long = "x".repeat(501);
    for (line, code) in [
        (vec!["set", "core", "rules", "--back"], "cli.usage"),
        (vec!["set", "core", "language", "xx"], "cli.usage"),
        (vec!["set", "core", "purpose", &long], "team.text_too_long"),
        // It would create a team with this name otherwise.
        (vec!["set", "cor", "purpose", "New"], "team.unknown"),
        (vec!["tasks", "cor", "on"], "team.unknown"),
        (
            vec!["role", "core", "builder@desk", "none", "worker"],
            "cli.usage",
        ),
        (vec!["project", "core", "remove", "OTHER"], "cli.usage"),
    ] {
        let mut world = World::new();
        let line: Vec<_> = ["teams"].into_iter().chain(line).collect();
        assert_ne!(world.run(&line, careful(with_tasks())).await, 0);
        assert!(world.err.text().contains(code), "{}", world.err.text());
        assert_eq!(world.changes(), [], "{line:?}");
    }
}

#[tokio::test]
async fn an_agent_can_have_several_roles_or_none() {
    let mut world = World::new();
    let line = [
        "teams",
        "role",
        "core",
        "builder@desk",
        "reviewer",
        "worker",
    ];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let roles = &patch(&world).roles[0].roles;
    assert_eq!(roles, &[TeamRole::Worker, TeamRole::Reviewer]);
    assert!(world.out.text().contains("is worker and reviewer now"));

    let mut world = World::new();
    let line = ["teams", "role", "core", "builder@desk", "none"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    assert!(patch(&world).roles[0].roles.is_empty());
}

#[tokio::test]
async fn the_human_sees_what_a_change_does_and_says_yes_once() {
    let mut world = World::new();
    world.person(&["y"]);
    world.pins(&["1234"]);
    let line = ["policy", "set", "auto", "@core"];
    assert_eq!(world.run(&line, careful(with_pin())).await, 0);
    let shown = world.err.text();
    for part in [
        "Approvals in @core: not set -> auto",
        "From then on, without asking you:",
        "builder@desk -> reviewer@laptop",
        "laptop has an old version",
        "everybody outside @core",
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

#[tokio::test]
async fn a_no_and_a_missing_pin_send_nothing() {
    let mut world = World::new();
    world.person(&["n"]);
    let line = ["policy", "set", "auto", "@core"];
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
    let line = ["policy", "set", "auto", "@core"];
    assert_ne!(world.run(&line, daemon).await, 0);
    assert!(
        world
            .err
            .text()
            .contains("Something changed since you looked")
    );
    assert_eq!(answers(&world), [(false, String::new())]);
}

/// All that loosens or decides something in a team, for the one who is not the
/// Human at a terminal: it waits, and nobody says yes.
#[tokio::test]
async fn without_the_human_changes_only_wait() {
    let lines: [&[&str]; 9] = [
        &["policy", "set", "auto", "@core"],
        &["policy", "set", "auto", "builder@desk", "--in", "core"],
        &["policy", "clear", "@core"],
        &["teams", "rename", "core", "heart"],
        &["teams", "tasks", "core", "off"],
        &["teams", "project", "core", "add", "SHOP"],
        &["teams", "finisher", "core", "reviewer"],
        &["teams", "others", "core", "begin"],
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
    let team = label("core");
    let shop = |on, review: Option<&str>| Change::Project {
        team: label("core"),
        project: PlaneId("id of SHOP".into()),
        key: "SHOP".into(),
        on,
        review: review.map(|id| PlaneId(id.into())),
    };
    let lines: [(&[&str], _); 6] = [
        (
            &["project", "core", "add", "shop"],
            shop(true, Some("checking")),
        ),
        (
            &["project", "core", "add", "SHOP", "--review", "doing"],
            shop(true, Some("doing")),
        ),
        (
            &["project", "core", "add", "SHOP", "--review", "none"],
            shop(true, None),
        ),
        (&["project", "core", "remove", "SHOP"], shop(false, None)),
        (
            &["finisher", "core", "me"],
            Change::Finisher {
                team: team.clone(),
                finisher: Finisher::Human,
            },
        ),
        (
            &["others", "core", "ask"],
            Change::LeadBegins {
                team,
                allowed: false,
            },
        ),
    ];
    for (line, expected) in lines {
        let mut world = World::new();
        let whom = ["--as", "builder", "--why", "We need it"];
        let line: Vec<_> = ["teams"].iter().chain(line).chain(&whom).copied().collect();
        assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
        let from = Sender::Agent(label("builder"));
        assert_eq!(asked(&world), [(from, expected, "We need it".into())]);
    }
}

#[tokio::test]
async fn a_project_that_is_only_to_read_is_refused() {
    let mut world = World::new();
    let line = ["teams", "project", "core", "add", "OFFICE"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 2);
    assert!(world.err.text().contains("only read OFFICE"));
    assert!(asked(&world).is_empty());
}

#[tokio::test]
async fn how_it_is_already_is_no_error() {
    let mut world = World::new();
    world.person(&[]);
    let mut others = careful(with_tasks());
    let daemon = move |request: &Request| match request {
        Request::Change(_) => refuse("change.nothing"),
        other => others(other),
    };
    assert_eq!(
        world.run(&["teams", "tasks", "core", "on"], daemon).await,
        0
    );
    assert!(world.out.text().contains("how it is already"));
}

#[tokio::test]
async fn the_human_renames_rooms_and_agents() {
    let mut world = World::new();
    world.person(&[]);
    let line = ["room", "rename", "home", "house"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let name = label("house");
    let expected = Request::Arrange(ArrangeAsk::RenameRoom { name });
    assert!(world.changes().contains(&expected), "{:?}", world.changes());
    let select = Request::Select {
        room: "home".into(),
    };
    assert!(world.changes().contains(&select));

    for (typed, name) in [("smith", Some(label("smith"))), ("--claude", None)] {
        let mut world = World::new();
        let line = ["agents", "rename", "builder@desk", typed];
        assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
        let agent = "builder@desk".parse().unwrap();
        let expected = Request::Arrange(ArrangeAsk::RenameAgent { agent, name });
        assert_eq!(world.changes(), [expected]);
    }

    let mut world = World::new();
    let line = ["agents", "rename", "builder@desk", "notes"];
    assert_ne!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(world.changes(), []);
}

#[tokio::test]
async fn policies_of_teams_are_listed_and_explained() {
    let mut state = with_tasks();
    let settings = state.teams[0].settings.as_mut().unwrap();
    settings.approval = Some(Policy::Auto);
    settings.members[1].approval = Some(Policy::Block);
    let mut world = World::new();
    assert_eq!(world.run(&["policy"], careful(state.clone())).await, 0);
    let text = world.out.text();
    assert!(text.contains("@core, among its members: auto"), "{text}");
    assert!(text.contains("reviewer@laptop in @core: block"), "{text}");

    let mut world = World::new();
    world
        .run(&["policy", "--json"], careful(state.clone()))
        .await;
    assert_eq!(world.json()["teams"][0]["policy"], "auto");

    let mut others = careful(state);
    let mut world = World::new();
    let daemon = move |request: &Request| match request {
        Request::Team(TeamAsk::Why { .. }) => Reply::Why(Verdict {
            policy: Policy::Auto,
            because: Line::Team {
                team: label("core"),
            },
        }),
        other => others(other),
    };
    let line = ["policy", "why", "reviewer@laptop", "--from", "builder@desk"];
    assert_eq!(world.run(&line, daemon).await, 0);
    assert!(world.out.text().contains("both are in @core"));
}
