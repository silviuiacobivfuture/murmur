#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};

use common::{World, daemon, empty, healthy, label, ran, refuse, serve, status, tailscale};
use murmur_client::Listener;
use murmur_proto::{FirstPin, FoundRoom, Reply, Request, Secret};

fn found(id: u8, name: &str, machine: &str, port: u16) -> FoundRoom {
    FoundRoom {
        id: [id; 16],
        name: label(name),
        machine: label(machine),
        address: format!("100.64.0.{id}:{port}").parse().unwrap(),
    }
}

/// A daemon that enrolls when asked to, and may refuse some attempts first.
fn enrolling(
    rooms: Vec<FoundRoom>,
    mut refusals: Vec<&'static str>,
) -> impl FnMut(&Request) -> Reply + Send {
    let mut enrolled = false;
    move |request| match request {
        Request::Status if enrolled => Reply::Status(status()),
        Request::Status => Reply::Status(empty()),
        Request::FindRooms => Reply::Rooms {
            rooms: rooms.clone(),
            silent: vec![],
        },
        Request::CreateRoom { .. } | Request::Join { .. } => match refusals.pop() {
            Some(code) => refuse(code),
            None => {
                enrolled = true;
                Reply::Done
            }
        },
        _ => Reply::Done,
    }
}

#[tokio::test]
async fn a_first_machine_creates_a_room() {
    let mut world = World::new();
    // A new room, its name, and the password twice. No PIN.
    world.person(&[
        "3",
        "Bad Name",
        "",
        "correct horse",
        "correct horse",
        "n",
        "n",
    ]);
    let code = world.run(&["setup"], enrolling(vec![], vec![])).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert_eq!(
        world.changes(),
        [Request::CreateRoom {
            room: label("home"),
            machine: label("hazel"),
            password: Some(Secret("correct horse".into())),
            another: false,
            pin: FirstPin::None,
        }]
    );
    let shown = world.out.text() + &world.err.text();
    assert!(
        shown.contains("gets the name hazel")
            && shown.contains("Recommended: no")
            && shown.contains("name.character")
    );
    assert!(shown.contains("in room home") && shown.contains("/murmur"));
    assert!(!shown.contains("correct horse"), "the password was shown");
    let prompts = world.prompts.lock().unwrap().join("|");
    // What murmur can find out, it does not ask.
    for asked in ["Machine name", "network"] {
        assert!(!prompts.contains(asked), "{prompts}");
    }
    for (place, title) in murmur_proto::Step::FIRST.iter().enumerate() {
        let heading = format!("Step {} of 3  {}", place + 1, title.title());
        assert!(shown.contains(&heading), "{heading}: {shown}");
    }
    assert!(!shown.contains("of 4") && !shown.contains("of 5"));
    assert_eq!(world.met(), ["on_net", "in_room"]);
}

/// The first machine serves the page by itself, which the Human should know.
#[tokio::test]
async fn a_failed_search_does_not_lead_into_a_second_room() {
    let mut world = World::new();
    world.person(&["4"]);
    let mut others = enrolling(vec![], vec![]);
    let reply = move |request: &Request| match request {
        Request::FindRooms => refuse("tailnet.unreadable"),
        _ => others(request),
    };
    let code = world.run(&["setup"], reply).await;
    assert_eq!(code, 4, "{}", world.err.text());
    assert!(world.changes().is_empty());
    let prompts = world.prompts.lock().unwrap().join("|");
    assert!(prompts.contains("What would you like? [1-4]"));
}

/// Somebody nearly made a second room because Enter was enough for it.
#[tokio::test]
async fn without_a_room_nothing_is_created_unless_it_is_chosen() {
    let mut world = World::new();
    world.person(&["", "1", "4"]);
    let code = world.run(&["setup"], enrolling(vec![], vec![])).await;
    assert_eq!(code, 4, "{}", world.err.text());
    assert!(world.changes().is_empty());
    let shown = world.err.text();
    for text in [
        "Look again",
        "Join by address",
        "Create a new room",
        "Stop, and fix",
    ] {
        assert_eq!(shown.matches(text).count(), 2, "{text}: {shown}");
    }
    assert!(shown.contains("`murmur doctor`"), "{shown}");
}

#[tokio::test]
async fn a_room_that_is_not_found_can_be_joined_by_address() {
    let mut world = World::new();
    world.env.port = 47_800;
    world.person(&["2", "somewhere", "100.64.0.7", "right one", "n"]);
    let code = world.run(&["setup"], enrolling(vec![], vec![])).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert!(world.err.text().contains("no machine of yours"));
    assert!(matches!(world.changes().as_slice(),
        [Request::Join { through, .. }] if through.to_string() == "100.64.0.7:47800"));
}

#[tokio::test]
async fn a_second_machine_joins_and_can_retype_the_password() {
    let mut world = World::new();
    world.person(&["9", "1", "wrong", "right one", "n"]);
    let rooms = vec![found(1, "home", "laptop", 1), found(1, "home", "tower", 2)];
    let reply = enrolling(rooms, vec!["pair.rejected"]);
    assert_eq!(
        world.run(&["setup"], reply).await,
        0,
        "{}",
        world.err.text()
    );
    let joins = world.changes();
    assert_eq!(joins.len(), 2);
    let Request::Join {
        through,
        machine,
        password,
        ..
    } = &joins[1]
    else {
        panic!("{joins:?}")
    };
    assert_eq!(through.port(), 1);
    assert_eq!(
        (machine.as_str(), password.0.as_str()),
        ("hazel", "right one")
    );
    assert!(world.err.text().contains("home (on laptop, tower)"));
}

#[tokio::test]
async fn an_unreachable_machine_is_replaced_by_another_with_the_room() {
    let mut world = World::new();
    world.stdin("right one\nnot this\n");
    let rooms = vec![found(1, "home", "laptop", 1), found(1, "home", "tower", 2)];
    let reply = enrolling(rooms, vec!["net.unreachable"]);
    let line = ["join", "home", "--password-stdin", "--machine", "desk"];
    assert_eq!(world.run(&line, reply).await, 0, "{}", world.err.text());
    let Request::Join {
        through, password, ..
    } = &world.changes()[1]
    else {
        panic!()
    };
    assert_eq!((through.port(), password.0.as_str()), (2, "right one"));
}

#[tokio::test]
async fn rooms_with_the_same_name_are_never_confused() {
    let mut world = World::new();
    world.stdin("right one\n");
    let rooms = vec![
        found(1, "home", "laptop", 1),
        found(2, "home", "stranger", 2),
    ];
    let line = ["join", "home", "--password-stdin"];
    let code = world.run(&line, enrolling(rooms.clone(), vec![])).await;
    assert_eq!(code, 1);
    assert!(world.err.text().contains("room.ambiguous"));
    assert_eq!(world.changes(), []);

    let line = ["join", "home", "--password-stdin", "--through", "laptop"];
    assert_eq!(world.run(&line, enrolling(rooms, vec![])).await, 0);
}

#[tokio::test]
async fn interrupting_changes_nothing_and_rerunning_is_safe() {
    let mut world = World::new();
    world.person(&["3", "home", "^C"]);
    assert_eq!(world.run(&["setup"], enrolling(vec![], vec![])).await, 130);
    assert_eq!(world.changes(), []);
    assert_eq!(world.met(), ["on_net", "stopped"]);

    let mut world = World::new();
    assert_eq!(world.run(&["setup"], daemon(status(), vec![])).await, 0);
    assert!(world.out.text().contains("desk in room home"));
    let other = ["setup", "--create", "work"];
    assert_eq!(world.run(&other, daemon(status(), vec![])).await, 1);
    assert_eq!(world.changes(), []);
}

#[tokio::test]
async fn without_a_terminal_missing_values_name_their_flags() {
    let mut world = World::new();
    let reply = enrolling(vec![], vec![]);
    assert_eq!(world.run(&["setup"], reply).await, 2);
    assert!(
        world
            .err
            .text()
            .contains("--create <name> or --join <name>")
    );
    let line = ["setup", "--create", "home"];
    assert_eq!(world.run(&line, enrolling(vec![], vec![])).await, 2);
    assert!(world.err.text().contains("--password-stdin"));
    assert_eq!(world.changes(), []);
}

#[tokio::test]
async fn passwords_are_never_accepted_or_repeated_as_arguments() {
    let mut world = World::new();
    for line in [
        &["join", "home", "--password", "hunter2"][..],
        &["join", "home", "--password=hunter2"],
        &["setup", "--password", "hunter2"],
        &["room", "password", "--password-stdin=hunter2"],
        &["--json", "room", "password", "hunter2"],
        &["join", "home", "hunter2"],
        &["pin", "set", "hunter2"],
    ] {
        assert_eq!(world.alone(line).await, 2, "{line:?}");
    }
    let shown = world.err.text() + &world.out.text();
    assert!(!shown.contains("hunter2"), "{shown}");
}

/// Runs setup where the daemon only answers once its service is started.
async fn start(world: &mut World, reply: impl FnMut(&Request) -> Reply + Send + 'static) -> u8 {
    let socket = world.env.socket.clone();
    let requests = Arc::clone(&world.requests);
    let started = Arc::new(Mutex::new(false));
    let flag = Arc::clone(&started);
    world.system(move |line| {
        *flag.lock().unwrap() |= line.contains("enable --now");
        healthy(line)
    });
    tokio::spawn(async move {
        while !*started.lock().unwrap() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let listener = Listener::bind(&socket).await.unwrap();
        serve(listener, requests, reply).await;
    });
    world.alone(&["setup"]).await
}

#[tokio::test]
async fn setup_starts_the_daemon_after_asking() {
    let mut world = World::new();
    world.person(&["y", "3", "", "long password", "long password", "n", "n"]);
    let code = start(&mut world, enrolling(vec![], vec![])).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert_eq!(world.changes().len(), 1);
    assert!(world.env.service.folder.join("murmur.service").exists());
}

/// Somebody who runs setup again because murmur stopped keeps the room.
#[tokio::test]
async fn setup_of_a_stopped_murmur_only_starts_it() {
    let mut world = World::new();
    world.person(&["y"]);
    let code = start(&mut world, daemon(status(), vec![])).await;
    let shown = world.err.text();
    assert_eq!(code, 0, "{shown}");
    assert!(world.changes().is_empty());
    assert!(shown.contains("Step 3 of 3"), "{shown}");
    assert!(shown.contains("This machine is desk in the room home."));
}

#[tokio::test]
async fn a_missing_requirement_stops_setup_before_any_change() {
    let mut world = World::new();
    world.person(&[]);
    world.env.tailnet = murmur_tailnet::Client::with_program("no-such-tailscale");
    assert_eq!(world.alone(&["setup", "--yes"]).await, 1);
    let shown = world.err.text();
    assert!(shown.contains("sudo pacman -S tailscale"), "{shown}");
    assert!(shown.contains("setup.requirements"));
    let commands = world.commands.lock().unwrap().join("\n");
    assert!(!commands.contains("enable") && !commands.contains("pacman"));
    assert!(!world.env.service.folder.exists());

    // It continues once the requirement is met.
    world.env.ask = None;
    world.env.tailnet =
        murmur_tailnet::Client::with_program(tailscale(world.folder.path(), common::CONNECTED));
    world.stdin("long password\n");
    let line = ["setup", "--create", "home", "--password-stdin"];
    assert_eq!(world.run(&line, enrolling(vec![], vec![])).await, 0);
}

/// A daemon of the version from before would not know the steps.
#[tokio::test]
async fn an_older_murmur_is_started_again_only_after_a_yes() {
    for (answer, is_restarted) in [("y", true), ("n", false)] {
        let mut world = World::new();
        world.person(&[answer]);
        let mut old = status();
        old.version = "0.1.0".into();
        let code = world.run(&["setup"], daemon(old, vec![])).await;
        assert_eq!(code, 0, "{}", world.err.text());
        let log = world.commands.lock().unwrap().join("\n");
        assert_eq!(log.contains("restart"), is_restarted, "{log}");
        assert_eq!(world.met(), ["old_version"]);
        let shown = world.err.text();
        assert!(shown.contains("An older version of murmur runs"), "{shown}");
    }
}

/// Somebody stopped after the room was there. Setup does not begin from the start.
#[tokio::test]
async fn setup_goes_on_at_the_step_where_it_was_stopped() {
    let mut world = World::new();
    world.person(&[]);
    let mut now = status();
    now.guide = Some(murmur_proto::GuideFacts::default());
    let code = world.run(&["setup"], daemon(now, vec![])).await;
    let shown = world.err.text();
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("Step 3 of 3"), "{shown}");
    assert!(!shown.contains("Step 1") && !shown.contains("Step 2"));
}

#[tokio::test]
async fn optional_items_do_not_stop_setup() {
    let mut world = World::new();
    world.system(|line| match line {
        l if l.starts_with("claude") || l.starts_with("i3") || l.starts_with("systemctl") => {
            Err(std::io::ErrorKind::NotFound.into())
        }
        l if l.starts_with("busctl") => ran(true, "org.other 1 x\n"),
        other => healthy(other),
    });
    world.stdin("long password\n");
    let line = ["setup", "--create", "home", "--password-stdin"];
    let code = world.run(&line, enrolling(vec![], vec![])).await;
    let shown = world.err.text();
    assert_eq!(code, 0, "{shown}");
    for text in ["no agents", "sudo pacman -S dunst"] {
        assert!(shown.contains(text), "{text}: {shown}");
    }
}

#[tokio::test]
async fn failed_requirements_are_one_json_document() {
    let mut world = World::new();
    world.env.tailnet = murmur_tailnet::Client::with_program("no-such-tailscale");
    assert_eq!(world.alone(&["setup", "--json", "--yes"]).await, 1);
    let json = world.json();
    assert_eq!(json["error"]["code"], "setup.requirements");
    let checks = json["checks"].as_array().unwrap();
    assert!(checks.iter().any(|c| c["code"] == "tailnet.not_installed"));
}

#[tokio::test]
async fn the_suggested_name_avoids_names_in_the_room() {
    // Known before joining, from the machines that offered the room.
    let mut world = World::new();
    world.stdin("right one\n");
    let rooms = vec![found(1, "home", "hazel", 1)];
    let line = ["join", "--password-stdin"];
    assert_eq!(world.run(&line, enrolling(rooms, vec![])).await, 0);
    assert!(matches!(&world.changes()[0],
        Request::Join { machine, .. } if machine.as_str() == "hazel-2"));

    // Known only from the refusal: the password is not asked again.
    let mut world = World::new();
    world.person(&["", "right one", ""]);
    let rooms = vec![found(1, "home", "laptop", 1)];
    let reply = enrolling(rooms, vec!["machine.name_taken"]);
    assert_eq!(world.run(&["join"], reply).await, 0, "{}", world.err.text());
    assert!(matches!(&world.changes()[1],
        Request::Join { machine, .. } if machine.as_str() == "hazel-2"));

    // Without a tailnet the hostname is used.
    let mut world = World::new();
    world.env.tailnet = murmur_tailnet::Client::with_program("no-such-tailscale");
    world.stdin("right one\n");
    let line = ["join", "--password-stdin", "--through", "100.64.0.9:47800"];
    assert_eq!(world.run(&line, enrolling(vec![], vec![])).await, 0);
    // It asked for the group of the machines first, which this one is too old for.
    assert!(matches!(&world.changes()[1],
        Request::Join { machine, .. } if machine.as_str() == "desk"));
}

#[tokio::test]
async fn an_address_without_a_port_uses_the_usual_one() {
    let mut world = World::new();
    world.env.port = 47_800;
    world.stdin("right one\n");
    let line = ["join", "--password-stdin", "--through", "100.64.0.9"];
    assert_eq!(world.run(&line, enrolling(vec![], vec![])).await, 0);
    assert!(matches!(&world.changes()[1],
        Request::Join { through, .. } if through.to_string() == "100.64.0.9:47800"));
}
