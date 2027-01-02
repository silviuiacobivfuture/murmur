//! Trusted nets in the settings.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{LoginAsk, NetChange, NetId, Request, SignedIn};
use support::{
    data,
    look::{enabled, hides, shows},
    own,
    stage::Stage,
};

fn asked(stage: &Stage) -> Vec<NetChange> {
    let change = |request: Request| match request {
        Request::ChangeNets { change, .. } => Some(change),
        _ => None,
    };
    stage.seen().into_iter().filter_map(change).collect()
}

#[test]
fn a_change_needs_the_room_password() {
    let mut state = data::busy();
    state.status.net = Some("home".parse().unwrap());
    let mut stage = Stage::new(Some(state), (1120.0, 5000.0));
    stage.room("home");
    assert!(stage.shows("Active here") && stage.shows("Room"));
    let net = "home".parse().unwrap();
    stage.click("Switch this machine to home");
    stage.write("a guess");
    stage.key(Key::Enter);
    stage.settle();
    assert!(stage.shows("that is not the password [pair.rejected]"));
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.settle();
    assert_eq!(asked(&stage), vec![NetChange::Use { net }; 2]);
    assert!(stage.shows("This machine is on home now"));
    assert!(!stage.shows("Murmur password"));
}

/// With one password for all rooms, as the settings show it.
fn with_list() -> Stage {
    let mut state = support::people::shared();
    own::calm(&mut state.status);
    Stage::new(Some(state), (1120.0, 5000.0))
}

fn settings() -> Stage {
    let mut stage = with_list();
    stage.setting("Access");
    stage.settle();
    stage
}

fn logins(stage: &Stage) -> Vec<LoginAsk> {
    let ask = |request: Request| match request {
        Request::Login(ask @ (LoginAsk::NetPreview { .. } | LoginAsk::IgnoreNet { .. })) => {
            Some(ask)
        }
        _ => None,
    };
    stage.seen().into_iter().filter_map(ask).collect()
}

#[test]
fn the_list_shows_each_machine_on_each_net() {
    let stage = settings();
    shows(
        &stage,
        &[
            "desk (this machine)",
            "active now",
            "signed in",
            "Rooms: home",
            "No room is on it.",
            "New net found on laptop",
            "murmur does not know its server yet",
        ],
    );
    assert!(!enabled(&stage, "Remove the net home"), "a room is on it");
    assert!(!enabled(&stage, "Add the net flat.net"));
}

#[test]
fn a_new_net_is_added_with_a_name_or_ignored() {
    let mut stage = settings();
    stage.click("Ignore the net flat.net");
    let net = SignedIn {
        tailnet: "flat.net".into(),
        server: None,
    };
    assert_eq!(logins(&stage), [LoginAsk::IgnoreNet { net }]);
    stage.click("Add the net club.net");
    stage.write("club");
    stage.reach("Murmur password");
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.settle();
    let added = NetChange::AddFound {
        net: NetId {
            server: "https://club.example".into(),
            tailnet: "club.net".into(),
        },
        name: "club".parse().unwrap(),
    };
    assert_eq!(asked(&stage), [added]);
}

#[test]
fn a_room_moves_only_after_the_human_saw_what_it_does() {
    let mut stage = settings();
    support::look::choose(&mut stage, "Move a room to work", "home");
    stage.settle();
    shows(
        &stage,
        &[
            "Move home to work?",
            "The room is on home now.",
            "Agents: api",
            "It cannot reach these rooms then: shop",
            "cannot be asked: it is off, or on another net",
            "1 machine does not come.",
        ],
    );
    assert!(!enabled(&stage, "Move room"), "the password is missing");
    stage.click("Leave out laptop");
    stage.settle();
    shows(&stage, &["stays, because you left it out"]);
    stage.reach("Murmur password");
    stage.write("a guess");
    stage.key(Key::Enter);
    stage.settle();
    shows(&stage, &["that is not the password [pair.rejected]"]);
    stage.reach("Murmur password");
    stage.write(data::PASSWORD);
    stage.click("Move room");
    stage.settle();
    let moved = asked(&stage);
    assert_eq!(moved.len(), 2);
    assert!(
        matches!(&moved[1], NetChange::MoveRoom { stay, mark, .. }
            if stay.len() == 1 && mark == "m1"),
        "the yes is for what was shown: {moved:?}"
    );
}

#[test]
fn escape_leaves_everything_as_it_is() {
    let mut stage = settings();
    support::look::choose(&mut stage, "Move a room to work", "home");
    stage.key(Key::Escape);
    stage.settle();
    hides(&stage, &["Move home to work?"]);
    assert_eq!(asked(&stage), []);
}
