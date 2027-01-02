//! The trusted nets, and the one a room belongs to.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::{Diagnostic, Label};
use murmur_engine::{Engine, EngineError};
use murmur_proto::NetId;

fn name(text: &str) -> Label {
    text.parse().unwrap()
}

fn net(server: &str) -> NetId {
    NetId {
        server: format!("https://{server}.example"),
        tailnet: "net.example".into(),
    }
}

/// Which machines may work on a net.
fn on(engine: &Engine, net: &str) -> Vec<String> {
    let nets = engine.nets();
    let net = nets.iter().find(|known| known.name.as_str() == net);
    let machines = &net.unwrap().machines;
    machines.iter().map(ToString::to_string).collect()
}

#[test]
fn a_room_without_a_net_connects_as_before() {
    let (a, b) = pair();
    assert_eq!((a.engine.nets(), a.engine.room_net()), (vec![], None));
    assert!(a.engine.may_connect(b.engine.id()));
}

#[test]
fn a_room_moves_with_all_its_machines() {
    let (mut a, mut b) = pair();
    let (home, work) = (name("home"), name("work"));
    a.engine.name_net(net("home"), home.clone(), 1_000).unwrap();
    a.engine.move_room(&home, 1_000).unwrap();
    b.engine.name_net(net("work"), work.clone(), 1_000).unwrap();
    assert_eq!(on(&b.engine, "work"), ["beta"], "only where it was added");
    sync(&mut a.engine, &mut b.engine);
    b.engine.move_room(&work, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    let (a, b) = (a.restart(), b.restart());
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.room_net(), Some(&net("work")));
        assert_eq!(on(engine, "work"), ["alpha", "beta"]);
        assert_eq!(on(engine, "home"), ["alpha", "beta"]);
    }
}

#[test]
fn a_machine_taken_off_a_net_stays_off_it() {
    let (mut a, mut b) = pair();
    let (home, work, beta) = (name("home"), name("work"), name("beta"));
    for net_name in [&home, &work] {
        let id = net(net_name.as_str());
        a.engine.name_net(id, net_name.clone(), 1_000).unwrap();
    }
    a.engine.move_room(&home, 1_000).unwrap();
    a.engine.allow_on_net(&work, &beta, true, 1_000).unwrap();
    a.engine.allow_on_net(&work, &beta, false, 1_000).unwrap();
    a.engine.move_room(&work, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(on(engine, "work"), ["alpha"]);
        assert!(!engine.may_connect(b.engine.id()));
        assert!(engine.may_connect(a.engine.id()));
    }
    // Forgetting a net forgets who could use it.
    a.engine.forget_net(&home, 1_000).unwrap();
    a.engine.name_net(net("home"), home, 1_000).unwrap();
    assert_eq!(on(&a.engine, "home"), ["alpha"]);
}

#[test]
fn changes_that_would_cut_the_room_off_are_refused() {
    let (mut a, _b) = pair();
    let (home, work) = (name("home"), name("work"));
    a.engine.name_net(net("home"), home.clone(), 1_000).unwrap();
    a.engine.move_room(&home, 1_000).unwrap();
    let in_use = Err(EngineError::NetInUse(home.clone()));
    assert_eq!(a.engine.forget_net(&home, 1_000), in_use);
    let own = a.engine.allow_on_net(&home, &name("alpha"), false, 1_000);
    assert_eq!(own, in_use);
    let unknown = Err(EngineError::UnknownNet(work.clone()));
    assert_eq!(a.engine.move_room(&work, 1_000), unknown);
    let taken = a.engine.name_net(net("other"), home.clone(), 1_000);
    assert_eq!(taken.unwrap_err().code(), "net.name_taken");
    // A new name keeps everything else.
    a.engine.name_net(net("home"), work, 1_000).unwrap();
    assert_eq!(on(&a.engine, "work"), ["alpha", "beta"]);
    let bad = NetId {
        server: "a\nb".into(),
        tailnet: String::new(),
    };
    assert!(a.engine.name_net(bad, name("bad"), 1_000).is_err());
}

#[test]
fn a_new_machine_is_registered_for_the_rooms_net() {
    let (mut a, _b) = pair();
    let home = name("home");
    a.engine.name_net(net("home"), home.clone(), 1_000).unwrap();
    a.engine.move_room(&home, 1_000).unwrap();
    let new = key(9).id();
    a.engine.admit(new, name("gamma"), 1_000).unwrap();
    assert_eq!(on(&a.engine, "home"), ["alpha", "beta", "gamma"]);
}

/// How the list of the Human and those of their rooms stay the same.
#[test]
fn a_net_is_copied_by_what_it_is() {
    let (mut a, b) = pair();
    let (home, work) = (name("home"), name("work"));
    a.engine.name_net(net("home"), home.clone(), 1_000).unwrap();
    a.engine.move_room(&home, 1_000).unwrap();
    a.engine
        .set_net(net("work"), Some(work.clone()), 2_000)
        .unwrap();
    a.engine
        .set_allowed(&net("work"), b.engine.id(), true, 2_000)
        .unwrap();
    assert_eq!(on(&a.engine, "work"), ["beta"]);
    let marks = a.engine.net_marks();
    let of = |id: &NetId| marks.iter().find(|mark| mark.net == *id).unwrap();
    assert_eq!(of(&net("work")).name, Some(work));
    assert!(of(&net("work")).at >= of(&net("home")).at);
    // Nothing new is written for what is so already.
    a.engine
        .set_net(net("work"), Some(name("work")), 9_000)
        .unwrap();
    assert_eq!(a.engine.net_marks(), marks);
    // A net that was forgotten is still known as that.
    a.engine.set_net(net("work"), None, 3_000).unwrap();
    let gone = a.engine.net_marks();
    assert!(gone.iter().any(|mark| mark.name.is_none()));
    assert!(a.engine.find_net(&name("work")).is_err());
}

#[test]
fn a_copy_never_cuts_the_room_or_this_machine_off() {
    let (mut a, b) = pair();
    let home = name("home");
    a.engine.name_net(net("home"), home.clone(), 1_000).unwrap();
    a.engine.move_room(&home, 1_000).unwrap();
    a.engine.set_net(net("home"), None, 2_000).unwrap();
    let own = a.engine.id();
    a.engine
        .set_allowed(&net("home"), own, false, 2_000)
        .unwrap();
    assert_eq!(a.engine.net_name(&net("home")), Some(home));
    assert!(a.engine.may_connect(own));
    // The Human can still take another machine off.
    a.engine
        .set_allowed(&net("home"), b.engine.id(), false, 2_000)
        .unwrap();
    assert!(!a.engine.may_connect(b.engine.id()));
}
