//! Trusted nets in the settings.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{NetChange, Request};
use support::{data, stage::Stage};

fn asked(stage: &Stage) -> Vec<NetChange> {
    let change = |request: Request| match request {
        Request::ChangeNets { change, .. } => Some(change),
        _ => None,
    };
    stage.seen().into_iter().filter_map(change).collect()
}

#[test]
fn a_change_needs_the_session_password() {
    let mut state = data::busy();
    state.status.net = Some("home".parse().unwrap());
    let mut stage = Stage::new(Some(state), (1120.0, 3000.0));
    stage.ctrl(Key::Num7);
    stage.settle();
    assert!(stage.shows("Active here") && stage.shows("Session"));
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
    assert!(!stage.shows("Session password"));
}
