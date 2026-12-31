//! The window asks for the murmur password once, and then does what waited for it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable as _;
use murmur_proto::Request;
use support::{
    look::{SIZE, hides, shows},
    stage::Stage,
};

const PASSWORD: &str = "correct horse battery";

fn with_password() -> Stage {
    let mut state = support::people::shared();
    state.login.password = Some(PASSWORD);
    Stage::new(Some(state), SIZE)
}

fn decided(stage: &Stage) -> usize {
    let decide = |request: &Request| matches!(request, Request::Decide { allow: true, .. });
    stage.seen().into_iter().filter(decide).count()
}

#[test]
fn what_waits_for_the_login_happens_after_it() {
    let mut stage = with_password();
    // The state is there before.
    shows(&stage, &["Waiting for you"]);
    stage
        .window
        .get_all_by_label("Allow")
        .next()
        .unwrap()
        .click();
    stage.settle();
    shows(&stage, &["Log in", "Murmur password"]);
    stage.write("a wrong password");
    stage.key(Key::Enter);
    shows(&stage, &["the password was not accepted"]);
    stage.write(PASSWORD);
    stage.key(Key::Enter);
    stage.settle();
    // Once in vain, and once after the login.
    assert_eq!(decided(&stage), 2);
    hides(&stage, &["Murmur password", PASSWORD]);
}

#[test]
fn without_the_password_nothing_happens() {
    let mut stage = with_password();
    stage
        .window
        .get_all_by_label("Allow")
        .next()
        .unwrap()
        .click();
    stage.settle();
    stage.click("Cancel");
    shows(&stage, &["was not answered", "Waiting for you"]);
    assert_eq!(decided(&stage), 1);
}

/// Removing a machine wants the password each time, and what was typed counts once.
#[test]
fn some_things_need_the_password_each_time() {
    let mut state = support::people::shared();
    (state.login.password, state.login.is_in) = (Some(PASSWORD), true);
    let mut stage = Stage::new(Some(state), (1120.0, 5000.0));
    let removed = |stage: &Stage| {
        let is_it = |request: &Request| matches!(request, Request::RemoveMachine { .. });
        stage.seen().into_iter().filter(is_it).count()
    };
    stage.machine("laptop");
    stage.act("More for laptop", "Remove from the room");
    stage.click("Remove machine");
    shows(
        &stage,
        &["Enter your murmur password", "This needs it each time"],
    );
    assert_eq!(removed(&stage), 1);
    stage.write(PASSWORD);
    stage.click("Continue");
    stage.settle();
    assert_eq!(removed(&stage), 2);
    hides(&stage, &["Murmur password"]);
}
