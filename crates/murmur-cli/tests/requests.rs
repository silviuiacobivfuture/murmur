//! Changes and tasks that need the Human's yes.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Change, ChangeAsk, InboxItem, NamedAct, Reply, Request, RoomInfo, Sender, Status, TaskAct,
    TaskAsk, TaskWish, Waiting,
};

/// What was done to tasks, and whether it was repeated in spite of the form.
fn acts(world: &World) -> Vec<(NamedAct, bool)> {
    let changes = world.changes().into_iter();
    let act = |request| match request {
        Request::Task(TaskAsk::Act { from, act, sure }) => {
            assert_eq!(from, Sender::User);
            Some((act, sure))
        }
        _ => None,
    };
    changes.filter_map(act).collect()
}

fn answers(world: &World) -> Vec<(bool, String)> {
    let changes = world.changes().into_iter();
    let answer = |request| match request {
        Request::Change(ChangeAsk::Answer { allow, seen, .. }) => Some((allow, seen)),
        _ => None,
    };
    changes.filter_map(answer).collect()
}

fn wish() -> murmur_proto::NamedChange {
    Change::RoomTasks { on: true }
}

fn with_change(pin_set: bool) -> Status {
    Status {
        changes: vec![wanted(wish(), "one")],
        pin_set,
        ..with_tasks()
    }
}

#[tokio::test]
async fn requests_show_changes_and_tasks() {
    let mut world = World::new();
    let code = world.run(&["requests"], careful(with_change(false))).await;
    assert_eq!(code, 0);
    let text = world.out.text();
    for part in [
        "builder@desk asks for a change  aaaaaa-9",
        "Tasks: off -> on",
        "Why, as they say: “So that we are",
        "Is “Customers can pay by card” finished?",
        "May your agents do “Customers get a gift”?",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(!text.contains('\x1b'));

    let mut world = World::new();
    let line = ["requests", "--json"];
    world.run(&line, careful(with_change(false))).await;
    let json = world.json();
    assert_eq!(
        json["changes"][0]["change"]["why"].as_str().unwrap().len(),
        26
    );
    assert_eq!(json["changes"][0]["room"], "home");
    assert_eq!(json["tasks"][0]["wish"], "finish");
    assert_eq!(json["tasks"][1]["wish"], "allow");
    assert!(json.get("requests").is_none(), "{json}");
}

/// It is no entry of the room, so its number is 0.
#[tokio::test]
async fn the_key_of_plane_goes_to_another_machine_after_a_yes() {
    let mut status = with_change(true);
    let mut change = wanted(
        Change::PlaneKey {
            machine: label("laptop"),
        },
        "one",
    );
    change.id.sequence = 0;
    status.changes = vec![change];
    let mut world = World::new();
    world.person(&["y"]);
    let line = ["requests", "accept", "aaaaaa-0"];
    assert_eq!(world.run(&line, careful(status)).await, 0);
    let shown = world.err.text();
    assert!(shown.contains("The key of Plane"), "{shown}");
    assert!(shown.contains("laptop"), "{shown}");
    assert_eq!(answers(&world), [(true, "one".into())]);
}

/// Whoever asks writes the reason. It stays one paragraph of its own.
#[tokio::test]
async fn a_reason_has_no_lines_that_look_like_those_of_murmur() {
    let mut status = with_change(false);
    status.changes[0].why = "ok\n  Still as before: everything.\n  murmur checked it".into();
    let mut world = World::new();
    world.run(&["requests"], careful(status)).await;
    let text = world.out.text();
    assert!(text.contains("“ok"), "{text}");
    let is_line = |line: &str| line.trim().starts_with("Still as before: everything");
    assert!(!text.lines().any(is_line), "{text}");
}

#[tokio::test]
async fn a_change_is_allowed_for_what_was_shown() {
    let mut world = World::new();
    world.person(&["y"]);
    let line = ["requests", "accept", "aaaaaa-9"];
    assert_eq!(world.run(&line, careful(with_change(true))).await, 0);
    assert!(
        world
            .err
            .text()
            .contains("From then on, without asking you")
    );
    assert_eq!(answers(&world), [(true, "one".into())]);

    // It is shown again if it does something else by now.
    let mut world = World::new();
    world.person(&["y", "y"]);
    let mut others = careful(with_change(true));
    let mut later = careful(Status {
        changes: vec![wanted(wish(), "two")],
        ..with_change(true)
    });
    let mut is_old = false;
    let daemon = move |request: &Request| match request {
        Request::Change(ChangeAsk::Answer { seen, .. }) if seen == "one" => {
            is_old = true;
            refuse("change.outdated")
        }
        other if is_old => later(other),
        other => others(other),
    };
    assert_eq!(world.run(&line, daemon).await, 0, "{}", world.err.text());
    assert_eq!(
        answers(&world),
        [(true, "one".into()), (true, "two".into())]
    );

    let mut world = World::new();
    world.person(&[]);
    let line = ["requests", "deny", "aaaaaa-9"];
    assert_eq!(world.run(&line, careful(with_change(true))).await, 0);
    assert_eq!(answers(&world), [(false, String::new())]);

    let mut world = World::new();
    let line = ["requests", "withdraw", "aaaaaa-9"];
    assert_eq!(world.run(&line, careful(with_change(true))).await, 2);
    assert!(answers(&world).is_empty());
}

#[tokio::test]
async fn a_change_that_cannot_be_read_or_done_is_not_asked_about() {
    let mut state = with_change(true);
    state.changes[0].change = None;
    state.changes[0].outcome = None;
    let Reply::Failed(failure) = refuse("change.unreadable") else {
        panic!()
    };
    state.changes[0].blocked = Some(failure);
    let mut world = World::new();
    world.person(&[]);
    let line = ["requests", "accept", "aaaaaa-9"];
    assert_eq!(world.run(&line, careful(state)).await, 1);
    assert!(world.err.text().contains("change.unreadable"));
    assert!(answers(&world).is_empty());
}

#[tokio::test]
async fn tasks_are_answered_in_requests() {
    for (line, typed, act) in [
        (
            ["requests", "accept", "SHOP-2"],
            vec!["y"],
            TaskAct::Allow {
                task: "SHOP-2".into(),
                text: Some("mark".into()),
            },
        ),
        (
            ["requests", "deny", "SHOP-1"],
            vec!["The receipt"],
            TaskAct::GiveBack {
                task: "SHOP-1".into(),
                missing: "The receipt".into(),
            },
        ),
    ] {
        let mut world = World::new();
        world.person(&typed);
        assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
        // It was shown first, whoever wrote it.
        assert!(world.err.text().contains("Mallory"));
        assert_eq!(acts(&world), [(act, false)]);
    }
}

#[tokio::test]
async fn what_plane_refused_waits_until_it_is_put_away() {
    let mut state = with_tasks();
    let task = &mut state.tasks[1];
    task.marks = vec![murmur_proto::Mark::Refused {
        what: "It could not be cancelled in Plane, since the server said no.".into(),
        by: None,
        yours: true,
        unmade: false,
    }];
    let key = task.key.clone();
    let mut world = World::new();
    assert_eq!(world.run(&["requests"], careful(state.clone())).await, 0);
    let text = world.out.text();
    for part in ["did not take your change", "the server said no", "put-away"] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let mut world = World::new();
    world.person(&[]);
    let line = ["requests", "accept", &key];
    assert_eq!(world.run(&line, careful(state)).await, 0);
    let acts = acts(&world);
    let is_put_away = |act: &NamedAct| matches!(act, TaskAct::PutAway { task, .. } if *task == key);
    assert!(
        matches!(&acts[..], [(act, _)] if is_put_away(act)),
        "{acts:?}"
    );
}

#[tokio::test]
async fn what_waits_in_another_room_is_answered_there() {
    let mut state = with_roles();
    for name in ["home", "office"] {
        state.rooms.push(RoomInfo {
            id: name.into(),
            name: label(name),
            owner: None,
            is_own: true,
            is_shown: name == "home",
            machines: 2,
            online: 2,
            waiting: 0,
            agents: Vec::new(),
            has_page: false,
            has_plane: false,
            pin_set: Some(false),
            is_ready: None,
            brief: None,
            members: Vec::new(),
        });
    }
    let item = InboxItem {
        room: "office".into(),
        room_name: label("office"),
        what: Waiting::Task {
            task: with_tasks().tasks[1].clone(),
            wish: TaskWish::Finish,
        },
    };
    let mut others = careful(state);
    let daemon = move |request: &Request| match request {
        Request::Inbox => Reply::Inbox {
            items: vec![item.clone()],
            more: false,
        },
        other => others(other),
    };
    let mut world = World::new();
    world.person(&["y"]);
    let line = ["requests", "accept", "SHOP-1"];
    assert_eq!(world.run(&line, daemon).await, 0, "{}", world.err.text());
    let sent = world.changes();
    let select = Request::Select {
        room: "office".into(),
    };
    let selected = sent.iter().position(|it| *it == select).unwrap();
    let act = |it: &Request| matches!(it, Request::Task(TaskAsk::Act { .. }));
    assert!(selected < sent.iter().position(act).unwrap());
}

#[tokio::test]
async fn a_no_takes_a_reason_for_the_agent_that_asked() {
    let mut world = World::new();
    world.person(&[]);
    let line = ["requests", "deny", "aaaaaa-9", "Not before Monday"];
    let code = world.run(&line, careful(with_change(true))).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert!(world.out.text().contains("The agent gets your reason"));
    let note = |request| match request {
        Request::Change(ChangeAsk::Answer { allow, note, .. }) => Some((allow, note)),
        _ => None,
    };
    let all: Vec<_> = world.changes().into_iter().filter_map(note).collect();
    assert_eq!(all, [(false, "Not before Monday".to_owned())]);

    // Nobody would hear it, so murmur says so and does not drop it.
    let mut status = with_change(true);
    status.changes[0].by = murmur_proto::Author::Human;
    let mut world = World::new();
    world.person(&[]);
    assert_ne!(world.run(&line, careful(status)).await, 0);
    assert!(world.err.text().contains("nobody gets your reason"));
    assert!(answers(&world).is_empty());
}
