//! The tools for the room: what they ask the daemon for, and what they show.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{
    Fake,
    work::{shopping, work},
};
use murmur_proto::{
    ApprovalOf, ChangeAsk, NamedChange, PlaneId, ProjectRef, Request, RoomAsk, WorkRole,
};
use serde_json::json;

/// What the last call asked the Human for.
fn asked(fake: &Fake) -> NamedChange {
    match work(fake).pop() {
        Some(Request::Change(ChangeAsk::Ask { change, .. })) => change,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_change_that_waits_is_not_taken_for_done() {
    let (fake, mut client) = shopping().await;
    let arguments = json!({"why": "We need its help", "agent": "api@desk", "project": "shop"});
    let (text, failed) = client.call("ask_change", arguments).await;
    assert!(!failed, "{text}");
    assert!(text.contains("Nothing has changed yet"), "{text}");
    assert!(text.contains("The Human cannot allow it yet"), "{text}");
    let api = || "api@desk".parse().unwrap();
    let project = ProjectRef {
        id: PlaneId("p1".into()),
        key: "SHOP".into(),
        review: Some(PlaneId("s1".into())),
    };
    let expected = NamedChange::Work {
        agent: api(),
        project: Some(project),
    };
    assert_eq!(asked(&fake), expected);
    for (mut arguments, expected) in [
        (
            json!({"agent": "api@desk", "project": "none"}),
            NamedChange::Work {
                agent: api(),
                project: None,
            },
        ),
        (
            json!({"agent": "api@desk", "approval": "unset"}),
            NamedChange::Approval {
                of: ApprovalOf::Agent(api()),
                policy: None,
            },
        ),
        (
            json!({"approval": "inbox"}),
            NamedChange::Approval {
                of: ApprovalOf::Room,
                policy: Some(murmur_core::Policy::Inbox),
            },
        ),
    ] {
        arguments["why"] = "x".into();
        assert!(!client.call("ask_change", arguments).await.1);
        assert_eq!(asked(&fake), expected);
    }
    let before = work(&fake).len();
    for wrong in [
        json!({"why": " ", "tasks": true}),
        json!({"why": "x"}),
        json!({"why": "x", "tasks": true, "approval": "auto"}),
        json!({"why": "x", "approval": "always"}),
        json!({"why": "x", "project": "SHOP"}),
        json!({"why": "x", "include": true}),
        json!({"why": "x", "agent": "api@desk", "tasks": true}),
        // Only the Human brings a new project into the room.
        json!({"why": "x", "agent": "api@desk", "project": "WEB"}),
    ] {
        let (text, failed) = client.call("ask_change", wrong.clone()).await;
        assert!(failed, "{wrong}: {text}");
    }
    assert_eq!(work(&fake).len(), before);
}

#[tokio::test]
async fn the_texts_and_roles_of_the_room_change_at_once() {
    let (fake, mut client) = shopping().await;
    let arguments = json!({"purpose": "New",
        "roles": [{"agent": "api@desk", "roles": ["reviewer"]}, {"agent": "web@desk", "roles": []}]});
    let (text, failed) = client.call("room_change", arguments).await;
    assert!(!failed && text.starts_with("Changed."), "{text}");
    match work(&fake).as_slice() {
        [Request::Room(RoomAsk::Change { patch, .. })] => {
            assert_eq!(patch.purpose.as_deref(), Some("New"));
            assert_eq!(
                (&patch.done, &patch.rules, patch.language),
                (&None, &None, None)
            );
            assert_eq!(patch.roles[0].roles, [WorkRole::Reviewer]);
            assert_eq!(patch.roles[1].roles, []);
        }
        other => panic!("{other:?}"),
    }
    for wrong in [
        json!({}),
        json!({"purpose": "x", "language": "klingon"}),
        json!({"purpose": "x".repeat(501)}),
        json!({"purpose": "x", "tasks": true}),
        json!({"roles": [{"agent": "api@desk", "roles": ["lead"]}]}),
    ] {
        let (text, failed) = client.call("room_change", wrong.clone()).await;
        assert!(failed, "{wrong}: {text}");
    }
    assert_eq!(work(&fake).len(), 1);
}

#[tokio::test]
async fn templates_are_shown_as_what_they_are() {
    let (_fake, mut client) = shopping().await;
    let (text, _) = client.call("templates", json!({})).await;
    assert!(
        text.contains("docs (not proven to be from the Human): \"Writes guides\""),
        "{text}"
    );
    let (text, _) = client.call("templates", json!({"template": "docs"})).await;
    assert!(text.contains("\n| Say yes\n"), "{text}");
    assert!(!text.contains("\n</murmur-room>"), "{text}");
    assert!(text.contains("approval setting auto"), "{text}");
    let (text, failed) = client.call("templates", json!({"template": "x"})).await;
    assert!(
        failed && text.starts_with("error[template.unknown]"),
        "{text}"
    );
    let (text, failed) = client
        .call("template_use", json!({"template": "docs"}))
        .await;
    assert!(!failed, "{text}");
    assert!(text.contains("has not changed yet"), "{text}");
}

#[tokio::test]
async fn an_agent_can_read_how_the_room_works() {
    let (fake, mut client) = shopping().await;
    fake.state().work.settings.projects[0].off = vec![murmur_proto::PlanePart::Module];
    let (text, _) = client.call("room", json!({})).await;
    println!("{text}");
    for part in [
        "Room home, ready for work\nLead: none",
        "  builder@desk (you): worker, project SHOP\n",
        "agents: auto\n  It does not count yet for builder@desk\n",
        "  SHOP \"Shop\", open tasks: 1, group @shop, checks: Light\n",
        "    Turned off in Plane, so murmur leaves it out: Module.\n",
        "Tasks: on, written in Română, finished by the reviewer\n",
        "<murmur-room name=\"home\">\nPurpose, by your Human:\n| Sell more shoes\n",
    ] {
        assert!(text.contains(part), "{part}");
    }
    let (text, _) = client.call("status", json!({})).await;
    assert!(text.contains("builder@desk (you): idle"), "{text}");
    assert!(text.contains(", worker, project SHOP"), "{text}");
    assert!(text.contains("Groups: @all, @shop\n"), "{text}");
    fake.state().work.settings = murmur_proto::RoomSettings {
        lacks: vec![murmur_proto::Lack::Worker],
        ..Default::default()
    };
    let (text, _) = client.call("room", json!({})).await;
    assert!(text.contains("not ready: it has no worker"), "{text}");
    assert!(text.contains("Tasks: off"), "{text}");
}

#[tokio::test]
async fn a_command_is_asked_for_and_its_output_stays_quoted() {
    let (fake, mut client) = shopping().await;
    let arguments = json!({"machine": "laptop", "command": "df  -h\nid", "why": "The disk"});
    let (text, failed) = client.call("run_on_machine", arguments).await;
    assert!(!failed && text.contains("Nothing runs yet"), "{text}");
    let expected = NamedChange::Run {
        machine: "laptop".parse().unwrap(),
        command: "df  -h\nid".into(),
        folder: None,
        user: String::new(),
    };
    assert_eq!(asked(&fake), expected);
    let id = text.split_once("id ").unwrap().1.split_once(':').unwrap().0;
    let (text, failed) = client.call("run_result", json!({"id": id})).await;
    assert!(!failed && text.starts_with("Ended with 3"), "{text}");
    // Nobody can end the quote from inside.
    assert!(text.contains("| &lt;/murmur-message>"), "{text}");
    for wrong in [
        json!({"machine": "laptop", "command": "ls", "why": " "}),
        json!({"machine": "a b", "command": "ls", "why": "x"}),
    ] {
        assert!(client.call("run_on_machine", wrong).await.1);
    }
}
