//! The one list of nets of the Human, which each of their rooms has as well.

use std::time::Duration;

use murmur_proto::*;

use super::{
    nets::{change, name, request, start, two},
    own::{login, together},
};
use crate::common::*;

pub async fn list(machine: &Machine) -> NetList {
    match login(machine, LoginAsk::Nets).await {
        LoginReply::Nets(list) => list,
        other => panic!("unexpected {other:?}"),
    }
}

/// Each machine looks at its nets when somebody asks it, and tells the others.
pub async fn until(machines: &[&Machine], what: &str, is_so: impl Fn(&NetList) -> bool) -> NetList {
    let started = std::time::Instant::now();
    loop {
        for other in &machines[1..] {
            list(other).await;
        }
        let found = list(machines[0]).await;
        if is_so(&found) {
            return found;
        }
        assert!(started.elapsed() < PATIENCE, "never {what}: {found:#?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub fn state(list: &NetList, net: &str, machine: &str) -> Option<NetCondition> {
    let line = list.nets.iter().find(|line| line.name.as_str() == net)?;
    let mut machines = line.machines.iter();
    let found = machines.find(|one| one.name.as_str() == machine)?;
    Some(found.state)
}

fn names(list: &NetList) -> Vec<&str> {
    list.nets.iter().map(|net| net.name.as_str()).collect()
}

fn put(machine: &Machine, file: &str, text: &str) {
    std::fs::write(machine.folder.path().join(file), text).unwrap();
}

async fn room_list(machine: &Machine, room: &str) -> Vec<String> {
    let mut client = machine.client().await;
    let select = Request::Select { room: room.into() };
    client.request(&select).await.unwrap();
    match client.request(&Request::Nets).await.unwrap() {
        Reply::Nets(nets) => nets
            .trusted
            .iter()
            .map(|net| net.name.to_string())
            .collect(),
        other => panic!("unexpected {other:?}"),
    }
}

async fn another_room(machine: &Machine, room: &str, own: &str) {
    let request = Request::CreateRoom {
        room: name(room),
        machine: name(own),
        password: None,
        another: true,
        pin: FirstPin::None,
    };
    machine.ask(request).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn all_rooms_and_machines_share_one_list() {
    let (a, b) = two().await;
    together(&[&a, &b]).await;
    let both = until(&[&b, &a], "both nets", |list| {
        names(list) == ["home", "work"]
    })
    .await;
    assert_eq!(state(&both, "home", "beta"), Some(NetCondition::Active));
    assert_eq!(state(&both, "work", "beta"), Some(NetCondition::SignedIn));
    assert!(both.new.is_empty(), "{:?}", both.new);
    let rooms: Vec<_> = both.nets[0].rooms.iter().map(|room| &room.name).collect();
    assert_eq!(rooms, [&name("home")]);
    // A new room has the list too, and a change in one reaches the other one.
    another_room(&b, "studio", "beta").await;
    until(&[&b], "both rooms", |list| list.nets[0].rooms.len() == 2).await;
    let rename = NetChange::Rename {
        net: name("work"),
        name: name("office"),
    };
    change(&b, rename).await;
    for room in ["home", "studio"] {
        assert_eq!(room_list(&b, room).await, ["home", "office"], "{room}");
    }
    until(&[&a, &b], "the new name", |list| {
        names(list) == ["home", "office"]
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_net_that_was_removed_does_not_come_back() {
    let (a, b) = two().await;
    together(&[&a, &b]).await;
    until(&[&b, &a], "both nets", |list| list.nets.len() == 2).await;
    let used = a
        .code(request(NetChange::Remove { net: name("home") }))
        .await;
    assert_eq!(used, "net.in_use");
    change(&a, NetChange::Remove { net: name("work") }).await;
    for machines in [[&a, &b], [&b, &a]] {
        let left = until(&machines, "only one", |list| names(list) == ["home"]).await;
        // Both are still signed in to it, so it can be added again.
        assert_eq!(left.new.len(), 1);
    }
    another_room(&a, "studio", "alpha").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(names(&list(&a).await), ["home"]);
}

/// Another room of the same Human can be on it, on another machine.
#[tokio::test(flavor = "multi_thread")]
async fn a_net_is_in_use_also_by_a_room_that_is_not_here() {
    let (a, b) = two().await;
    together(&[&a, &b]).await;
    until(&[&b, &a], "both nets", |list| list.nets.len() == 2).await;
    another_room(&b, "studio", "beta").await;
    let mut client = b.client().await;
    let select = Request::Select {
        room: "studio".into(),
    };
    client.request(&select).await.unwrap();
    let moved = request(NetChange::Move { net: name("work") });
    client.request(&moved).await.unwrap();
    let is_used = |list: &NetList| {
        let work = list.nets.iter().find(|net| net.name == name("work"));
        work.is_some_and(|net| net.rooms.iter().any(|room| !room.is_here))
    };
    until(&[&a, &b], "the other room", is_used).await;
    let code = a
        .code(request(NetChange::Remove { net: name("work") }))
        .await;
    assert_eq!(code, "net.in_use");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_net_that_is_found_is_added_once_or_ignored() {
    let addresses = Addresses::default();
    let (a, b) = (start(&addresses).await, start(&addresses).await);
    put(&a, "without-work", "");
    a.create("alpha").await;
    b.join("beta", PASSWORD).await.unwrap();
    together(&[&a, &b]).await;
    let found = until(&[&a, &b], "a new net", |list| !list.new.is_empty()).await;
    assert_eq!(found.new[0].machines, [name("beta")]);
    assert_eq!(found.new[0].net.server, None, "it was never active");
    // Nobody made this one up.
    let invented = NetId {
        server: "https://evil.example".into(),
        tailnet: "work.example".into(),
    };
    let add = |net: NetId| NetChange::AddFound {
        net,
        name: name("work"),
    };
    assert_eq!(a.code(request(add(invented))).await, "net.not_seen");
    let ignored = login(
        &a,
        LoginAsk::IgnoreNet {
            net: found.new[0].net.clone(),
        },
    );
    let LoginReply::Nets(ignored) = ignored.await else {
        panic!("no list");
    };
    assert!(ignored.new[0].is_ignored);
    until(&[&b, &a], "ignored there too", |list| {
        list.new.iter().all(|one| one.is_ignored)
    })
    .await;
    // Once it was active, murmur knows the server.
    put(&b, "active", "work");
    list(&b).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    list(&b).await;
    put(&b, "active", "home");
    let known = |list: &NetList| list.new.iter().any(|one| one.net.server.is_some());
    let found = until(&[&a, &b], "its server", known).await;
    let net = found.new[0].net.id().unwrap();
    let wrong = Request::ChangeNets {
        change: add(net.clone()),
        password: Secret("not the password".into()),
    };
    assert_eq!(a.code(wrong).await, "pair.rejected");
    change(&a, add(net)).await;
    // What a screen gets may be three seconds old.
    let all = until(&[&a, &b], "no new one, and beta is back", |list| {
        list.new.is_empty() && state(list, "work", "beta") == Some(NetCondition::SignedIn)
    })
    .await;
    assert_eq!(
        state(&all, "work", "alpha"),
        Some(NetCondition::NotSignedIn)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_is_off_shows_when_it_was_seen() {
    let (a, mut b) = two().await;
    together(&[&a, &b]).await;
    until(&[&a, &b], "both", |list| {
        state(list, "work", "beta") == Some(NetCondition::SignedIn)
    })
    .await;
    b.stop().await;
    let gone = until(&[&a], "it is away", |list| {
        !list.nets[0].machines.iter().all(|one| one.online)
    })
    .await;
    let beta = gone.nets[1].machines.iter().find(|one| !one.is_this);
    let beta = beta.unwrap();
    assert!(beta.seen.is_some() && !beta.online);
    assert_eq!(beta.state, NetCondition::SignedIn, "the last that it said");
}
