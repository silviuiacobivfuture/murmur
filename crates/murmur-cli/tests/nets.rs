#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{World, daemon, status};
use murmur_core::Label;
use murmur_proto::{FoundNet, NetChange, NetId, NetInfo, Nets, Reply, Request, Secret};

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
            session: Some(name("work")),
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
    for part in ["home", "active here", "work", "session", "desk, laptop"] {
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
        assert!(told.contains("session.password_needs_terminal"), "{told}");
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
