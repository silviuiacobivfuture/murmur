#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{World, daemon, status};
use murmur_core::Label;
use murmur_proto::{
    Failure, FoundNet, LoginAsk, LoginReply, MoveFate, MoveMachine, MovePreview, MoveState,
    MoveStep, NetChange, NetCondition, NetId, NetInfo, NetLine, NetList, NetMachine, Nets,
    NetsRoom, NewNet, Reply, Request, RoomMove, Secret, SignedIn,
};

const PASSWORD: &str = "correct horse battery";

fn name(text: &str) -> Label {
    text.parse().unwrap()
}

fn net(text: &str) -> NetInfo {
    NetInfo {
        name: name(text),
        id: NetId {
            server: format!("https://{text}.example"),
            tailnet: format!("{text}.net"),
        },
        machines: vec![name("desk"), name("laptop")],
    }
}

fn nets(request: &Request) -> Reply {
    match request {
        Request::Nets => Reply::Nets(Nets {
            trusted: vec![net("home"), net("work")],
            room: Some(name("work")),
            active: Some(net("home").id),
            found: vec![FoundNet {
                tailnet: "other.net".into(),
                nickname: "club".into(),
                is_active: false,
                trusted: None,
            }],
        }),
        Request::ChangeNets { .. } => Reply::Done,
        other => daemon(status(), vec![])(other),
    }
}

fn asked(world: &World) -> Vec<Request> {
    let requests = world.requests.lock().unwrap();
    let is_change = |r: &&Request| matches!(r, Request::ChangeNets { .. });
    requests.iter().filter(is_change).cloned().collect()
}

#[tokio::test]
async fn nets_are_listed_with_what_was_found() {
    let mut world = World::new();
    assert_eq!(world.run(&["net"], nets).await, 0, "{}", world.err.text());
    let shown = world.out.text();
    for part in ["home", "active here", "work", "room", "desk, laptop"] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    assert!(shown.contains("not trusted: club (other.net)"), "{shown}");
}

#[tokio::test]
async fn every_change_takes_the_password_from_a_person() {
    let cases: [(&[&str], NetChange); 7] = [
        (&["add", "club"], NetChange::Add { name: name("club") }),
        (
            &["rename", "home", "flat"],
            NetChange::Rename {
                net: name("home"),
                name: name("flat"),
            },
        ),
        (&["remove", "home"], NetChange::Remove { net: name("home") }),
        (
            &["allow", "home", "desk"],
            NetChange::Allow {
                net: name("home"),
                machine: name("desk"),
                allowed: true,
            },
        ),
        (
            &["deny", "home", "desk"],
            NetChange::Allow {
                net: name("home"),
                machine: name("desk"),
                allowed: false,
            },
        ),
        (
            &["move", "home", "--yes"],
            NetChange::Move { net: name("home") },
        ),
        (
            &["use", "work", "--yes"],
            NetChange::Use { net: name("work") },
        ),
    ];
    for (words, change) in cases {
        let line = [&["net"], words].concat();
        let mut world = World::new();
        world.pins(&[PASSWORD]);
        assert_eq!(world.run(&line, nets).await, 0, "{}", world.err.text());
        let password = Secret(PASSWORD.into());
        assert_eq!(asked(&world), [Request::ChangeNets { change, password }]);
        assert!(!(world.err.text() + &world.out.text()).contains(PASSWORD));

        // Piped in, or typed where an agent could.
        let mut world = World::new();
        world.stdin(&format!("{PASSWORD}\n"));
        assert_eq!(world.run(&line, nets).await, 2);
        let mut world = World::new();
        world.pins(&[]);
        world.env.inside_claude = true;
        assert_eq!(world.run(&line, nets).await, 2);
        let told = world.err.text();
        assert!(told.contains("room.password_needs_terminal"), "{told}");
        assert_eq!(asked(&world), []);
    }
}

#[tokio::test]
async fn switching_and_moving_are_confirmed() {
    for command in ["use", "move"] {
        let mut world = World::new();
        assert_ne!(world.run(&["net", command, "home"], nets).await, 0);
        assert_eq!(asked(&world), []);
    }
}

fn machine(text: &str, state: NetCondition) -> NetMachine {
    NetMachine {
        name: name(text),
        is_this: text == "desk",
        online: true,
        state,
        seen: None,
        is_off: false,
    }
}

fn step(text: &str, state: MoveState) -> MoveStep {
    MoveStep {
        name: name(text),
        is_this: text == "desk",
        state,
    }
}

fn list() -> NetList {
    let line = |text: &str, state| NetLine {
        name: name(text),
        id: net(text).id,
        rooms: Vec::new(),
        machines: vec![
            machine("desk", state),
            machine("laptop", NetCondition::NotTold),
        ],
    };
    NetList {
        nets: vec![
            NetLine {
                rooms: vec![NetsRoom {
                    id: "07".into(),
                    name: name("shop"),
                    is_here: true,
                }],
                ..line("home", NetCondition::Active)
            },
            line("work", NetCondition::SignedIn),
        ],
        new: vec![
            NewNet {
                net: net("club").id.into(),
                machines: vec![name("laptop")],
                is_ignored: false,
            },
            NewNet {
                net: SignedIn {
                    tailnet: "flat.net".into(),
                    server: None,
                },
                machines: vec![name("laptop")],
                is_ignored: false,
            },
        ],
        moving: Some(RoomMove {
            room: name("shop"),
            to: name("work"),
            at: 5,
            machines: vec![
                step("desk", MoveState::There),
                step("laptop", MoveState::WentBack),
            ],
            is_over: true,
            back: Some(name("home")),
        }),
        ..NetList::default()
    }
}

fn preview(blocked: Option<Failure>) -> MovePreview {
    let one = |text: &str, fate| MoveMachine {
        name: name(text),
        is_this: text == "desk",
        human: None,
        agents: vec![name("api")],
        fate,
        loses: Vec::new(),
        seen: None,
    };
    MovePreview {
        room: name("shop"),
        id: "07".into(),
        from: Some(name("home")),
        to: name("work"),
        machines: vec![
            MoveMachine {
                loses: vec![name("studio")],
                ..one("desk", MoveFate::Moves)
            },
            one("laptop", MoveFate::NotSignedIn),
        ],
        blocked,
        mark: "abc".into(),
    }
}

/// A daemon that has the one list.
fn whole(request: &Request) -> Reply {
    match request {
        Request::Login(LoginAsk::Nets | LoginAsk::IgnoreNet { .. }) => {
            Reply::Login(LoginReply::Nets(list()))
        }
        Request::Login(LoginAsk::NetPreview { .. }) => {
            Reply::Login(LoginReply::NetPreview(preview(None)))
        }
        other => nets(other),
    }
}

#[tokio::test]
async fn the_list_shows_each_machine_on_each_net() {
    let mut world = World::new();
    assert_eq!(world.run(&["net"], whole).await, 0, "{}", world.err.text());
    let shown = world.out.text();
    for part in [
        "Rooms: shop",
        "desk (this machine)",
        "active now",
        "signed in",
        "unknown",
        "--operator=$USER",
        "New net found on laptop: club.net",
        "murmur net ignore flat.net",
        "did not come in time, and went back",
        "murmur net back",
    ] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    let mut world = World::new();
    assert_eq!(world.run(&["net", "--json"], whole).await, 0);
    let json = world.json();
    assert_eq!(json["room"], "work", "as it always was");
    assert_eq!(json["all"]["nets"][0]["name"], "home");
}

#[tokio::test]
async fn a_new_net_is_added_or_ignored() {
    let mut world = World::new();
    world.pins(&[PASSWORD]);
    let line = ["net", "add", "club", "--found", "club.net"];
    assert_eq!(world.run(&line, whole).await, 0, "{}", world.err.text());
    let change = NetChange::AddFound {
        net: net("club").id,
        name: name("club"),
    };
    let password = Secret(PASSWORD.into());
    assert_eq!(asked(&world), [Request::ChangeNets { change, password }]);

    // Its server is not known yet, or nobody found it.
    for (network, says) in [("flat.net", "tailscale switch"), ("x.net", "murmur net")] {
        let mut world = World::new();
        let line = ["net", "add", "flat", "--found", network];
        assert_eq!(world.run(&line, whole).await, 2);
        assert!(world.err.text().contains(says), "{}", world.err.text());
        assert_eq!(asked(&world), []);
    }
    let mut world = World::new();
    assert_eq!(world.run(&["net", "ignore", "flat.net"], whole).await, 0);
    assert_eq!(world.changes().len(), 1, "{:?}", world.changes());
    let mut world = World::new();
    assert_eq!(world.run(&["net", "ignore", "x.net"], whole).await, 2);
    assert_eq!(world.changes(), []);
}

#[tokio::test]
async fn a_move_shows_what_it_does_before_the_yes() {
    let mut world = World::new();
    assert_ne!(world.run(&["net", "move", "work"], whole).await, 0);
    let shown = world.err.text();
    for part in [
        "api",
        "studio",
        "moves",
        "not signed in to that net",
        "tailscale login",
    ] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    assert_eq!(asked(&world), [], "nobody said yes");

    let mut world = World::new();
    world.pins(&[PASSWORD]);
    let line = ["net", "move", "work", "--stay", "laptop", "--yes"];
    assert_eq!(world.run(&line, whole).await, 0, "{}", world.err.text());
    let change = NetChange::MoveRoom {
        room: "07".into(),
        net: name("work"),
        stay: vec![name("laptop")],
        mark: "abc".into(),
    };
    let password = Secret(PASSWORD.into());
    assert_eq!(asked(&world), [Request::ChangeNets { change, password }]);
    let shown = world.out.text();
    assert!(shown.contains("The room shop moved to work"), "{shown}");
    assert!(shown.contains("murmur net use work"), "{shown}");
}

#[tokio::test]
async fn a_move_that_cannot_begin_here_asks_for_no_password() {
    let failure = Failure {
        code: "net.start_elsewhere".into(),
        message: "this machine cannot come".into(),
        why: "w".into(),
        fix: "f".into(),
    };
    let blocked = move |request: &Request| match request {
        Request::Login(LoginAsk::NetPreview { .. }) => {
            Reply::Login(LoginReply::NetPreview(preview(Some(failure.clone()))))
        }
        other => whole(other),
    };
    let mut world = World::new();
    let line = ["net", "move", "work", "--yes"];
    assert_eq!(world.run(&line, blocked).await, 1);
    assert!(world.err.text().contains("net.start_elsewhere"));
    assert_eq!(asked(&world), []);
}

#[tokio::test]
async fn a_move_is_taken_back() {
    let mut world = World::new();
    world.pins(&[PASSWORD]);
    assert_eq!(world.run(&["net", "back", "--yes"], whole).await, 0);
    let change = NetChange::MoveBack;
    let password = Secret(PASSWORD.into());
    assert_eq!(asked(&world), [Request::ChangeNets { change, password }]);
    // Where there is no password for all rooms, nothing moved this way.
    let mut world = World::new();
    assert_eq!(world.run(&["net", "back", "--yes"], nets).await, 2);
    assert!(world.err.text().contains("murmur password"));
}
