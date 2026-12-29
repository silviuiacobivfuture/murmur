//! Tasks, and what the Human does with them.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Change, Mark, NamedAct, Reply, Request, Sender, Status, TaskAct, TaskAsk, TaskState,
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

fn wish() -> murmur_proto::NamedChange {
    Change::Tasks {
        team: label("core"),
        on: true,
    }
}

fn with_change(pin_set: bool) -> Status {
    Status {
        changes: vec![wanted(wish(), "one")],
        pin_set,
        ..with_tasks()
    }
}

#[tokio::test]
async fn what_needs_the_human_comes_first() {
    let mut world = World::new();
    assert_eq!(world.run(&["tasks"], careful(with_tasks())).await, 0);
    let text = world.out.text();
    let at = |part: &str| {
        text.find(part)
            .unwrap_or_else(|| panic!("{part} in {text}"))
    };
    assert!(at("Needs you (2)") < at("SHOP-1"));
    assert!(at("SHOP-2") < at("In work (1)"));
    assert!(at("In work (1)") < at("SHOP-3"));
    assert!(text.contains("Written by somebody else"));

    let mut world = World::new();
    let line = ["tasks", "list", "--state", "review", "--json"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let json = world.json();
    assert_eq!(json["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(json["tasks"][0]["key"], "SHOP-1");

    let mut world = World::new();
    let line = ["tasks", "list", "--team", "core", "--state", "done"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let ask = Request::Task(TaskAsk::List {
        team: Some(label("core")),
        closed: true,
    });
    assert_eq!(world.changes(), [ask]);
    assert!(world.out.text().contains("No such tasks"));
}

#[tokio::test]
async fn without_plane_or_a_team_the_next_step_is_named() {
    for (state, next) in [
        (with_roles(), "murmur plane connect"),
        (
            Status {
                plane: with_tasks().plane,
                ..with_roles()
            },
            "murmur teams tasks <team> on",
        ),
    ] {
        let mut world = World::new();
        assert_eq!(world.run(&["tasks"], careful(state)).await, 0);
        assert!(world.out.text().contains(next), "{}", world.out.text());
        assert_eq!(world.changes(), []);
    }
}

#[tokio::test]
async fn one_task_is_shown_without_what_could_trick() {
    let mut world = World::new();
    let line = ["tasks", "show", "shop-2"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let text = world.out.text();
    assert!(!text.contains('\x1b'));
    for part in [
        "Customers get a gift",
        "Plane says that Mallory wrote it. That is not proven.",
        "Somebody in Plane -> To do",
        "You -> Given to builder@desk: Take care",
        "Cards work",
        "`murmur tasks allow SHOP-2`",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let mut world = World::new();
    let line = ["tasks", "show", "SHOP-2", "--json"];
    world.run(&line, careful(with_tasks())).await;
    assert_eq!(world.json()["task"]["key"], "SHOP-2");
}

#[tokio::test]
async fn each_act_of_the_human_is_sent() {
    let task = || "SHOP-3".to_owned();
    let words = || "Because".to_owned();
    let builder = "builder@desk".parse().unwrap();
    let reviewer = "reviewer@laptop".parse().unwrap();
    let lines: [(&[&str], &[&str], NamedAct); 12] = [
        (
            &["put-away", "SHOP-3"],
            &[],
            TaskAct::PutAway {
                task: task(),
                acts: vec![],
            },
        ),
        (
            &["allow", "SHOP-3"],
            &["y"],
            TaskAct::Allow {
                task: task(),
                text: Some("mark".into()),
            },
        ),
        (
            &["finish", "shop-3"],
            &["y"],
            TaskAct::Accept { task: task() },
        ),
        (
            &["give-back", "SHOP-3"],
            &["Because"],
            TaskAct::GiveBack {
                task: task(),
                missing: words(),
            },
        ),
        (
            &["give", "SHOP-3"],
            &["1", "Because"],
            TaskAct::Give {
                task: task(),
                to: builder,
                note: words(),
            },
        ),
        (
            &["reviewer", "SHOP-3", "reviewer@laptop"],
            &[],
            TaskAct::Review {
                task: task(),
                by: reviewer,
            },
        ),
        (
            &["to-review", "SHOP-3", "Because", "--checked", "Because"],
            &[],
            TaskAct::Finish {
                task: task(),
                result: words(),
                checked: words(),
            },
        ),
        (
            &["move", "SHOP-3", "later", "Because"],
            &[],
            TaskAct::Move {
                task: task(),
                to: TaskState::Later,
                why: words(),
            },
        ),
        (
            &["wait", "SHOP-3", "Because"],
            &[],
            TaskAct::Wait {
                task: task(),
                what: words(),
            },
        ),
        (
            &["take-back", "SHOP-3", "Because"],
            &[],
            TaskAct::Stop {
                task: task(),
                why: words(),
            },
        ),
        (
            &["unclear", "SHOP-3"],
            &["Because"],
            TaskAct::Unclear {
                task: task(),
                what: words(),
            },
        ),
        (
            &["cancel", "SHOP-3", "Because"],
            &["y"],
            TaskAct::Cancel {
                task: task(),
                why: words(),
            },
        ),
    ];
    for (line, typed, act) in lines {
        let mut world = World::new();
        world.person(typed);
        let line: Vec<_> = ["tasks"].iter().chain(line).copied().collect();
        let code = world.run(&line, careful(with_tasks())).await;
        assert_eq!(code, 0, "{line:?} {}", world.err.text());
        assert_eq!(acts(&world), [(act, false)], "{line:?}");
    }
}

#[tokio::test]
async fn a_new_task_is_asked_for_and_repeated_only_if_wanted() {
    let mut others = careful(with_tasks());
    let daemon = move |request: &Request| match request {
        Request::Task(TaskAsk::Act { sure: false, .. }) => refuse("task.alike"),
        other => others(other),
    };
    let mut world = World::new();
    let title = "Customers can pay by card";
    world.person(&["short", title, "They ask for it", "A card works", "", "y"]);
    assert_eq!(world.run(&["tasks", "new"], daemon).await, 0);
    let acts = acts(&world);
    assert_eq!(
        acts.iter().map(|(_, sure)| *sure).collect::<Vec<_>>(),
        [false, true]
    );
    let TaskAct::New { team, draft, .. } = &acts[1].0 else {
        panic!("{acts:?}");
    };
    assert_eq!(*team, label("core"));
    assert_eq!(draft.title, title);
    assert_eq!(draft.done_when, "A card works");
}

/// Plane can still refuse it, so it must not sound as if it was done there.
#[tokio::test]
async fn what_plane_has_not_taken_yet_is_said() {
    for is_sent in [true, false] {
        let mut others = careful(with_tasks());
        let daemon = move |request: &Request| {
            let mut reply = others(request);
            if let Reply::Task(task) = &mut reply {
                task.info.sent = is_sent;
            }
            reply
        };
        let mut world = World::new();
        world.person(&["y"]);
        let line = ["tasks", "cancel", "SHOP-3", "Because"];
        assert_eq!(world.run(&line, daemon).await, 0);
        let text = world.out.text() + &world.err.text();
        assert_eq!(
            text.contains("Plane has not taken it yet"),
            !is_sent,
            "{text}"
        );
    }
}

/// Everything that only the Human decides, for whoever is not at a terminal.
#[tokio::test]
async fn nothing_is_decided_without_the_human() {
    let lines: [&[&str]; 20] = [
        &["tasks", "allow", "SHOP-2"],
        &["tasks", "finish", "SHOP-1"],
        &["tasks", "accept", "SHOP-1"],
        &["tasks", "give-back", "SHOP-1", "More"],
        &["tasks", "cancel", "SHOP-1", "Why"],
        &["tasks", "give", "SHOP-3", "builder@desk"],
        &["tasks", "reviewer", "SHOP-3", "reviewer@laptop"],
        &[
            "tasks",
            "to-review",
            "SHOP-3",
            "It works",
            "--checked",
            "I did",
        ],
        &["tasks", "move", "SHOP-3", "later", "Why"],
        &["tasks", "wait", "SHOP-3", "Why"],
        &["tasks", "take-back", "SHOP-3", "Why"],
        &["tasks", "unclear", "SHOP-3", "Why"],
        &[
            "tasks",
            "new",
            "Customers can pay",
            "--why",
            "a",
            "--done",
            "b",
        ],
        &[
            "tasks",
            "edit",
            "SHOP-3",
            "Customers can pay",
            "--why",
            "a",
            "--done",
            "b",
        ],
        &["requests", "accept", "SHOP-1"],
        &["requests", "deny", "SHOP-2", "Why"],
        &["requests", "accept", "aaaaaa-9"],
        &["requests", "deny", "aaaaaa-9"],
        &["plane", "connect", "https://plane.example.com/shop"],
        &["plane", "disconnect"],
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
            let code = world.run(&line, careful(with_change(false))).await;
            assert_eq!(code, 1, "{line:?} {how}");
            let said = world.out.text() + &world.err.text();
            assert!(said.contains("change.by_hand"), "{line:?} {how} {said}");
            assert_eq!(world.changes(), [], "{line:?} {how}");
        }
    }
}

/// Two things need the Human, and to put away the one says nothing about the other.
#[tokio::test]
async fn what_plane_refused_hides_no_text_that_waits_for_a_yes() {
    let refused = Mark::Refused {
        what: "It could not be cancelled in Plane, since it said no.".into(),
        by: None,
        yours: true,
        unmade: false,
    };
    let mut state = with_tasks();
    state.tasks.retain(|task| task.key == "SHOP-2");
    state.tasks[0].marks = vec![Mark::Foreign, Mark::Rewritten, refused];
    let mut world = World::new();
    let line = ["tasks", "show", "SHOP-2"];
    assert_eq!(world.run(&line, careful(state)).await, 0);
    let text = world.out.text();
    let place = |part: &str| {
        text.find(part)
            .unwrap_or_else(|| panic!("{part} in {text}"))
    };
    assert!(place("Refused by Plane.") < place("Changed after your yes."));
    assert!(
        place("`murmur tasks put-away SHOP-2`") < place("in the same way allow"),
        "{text}"
    );
    assert!(!text.contains("Written by somebody else"), "{text}");
}
