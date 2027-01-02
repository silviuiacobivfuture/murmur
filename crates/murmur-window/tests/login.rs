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
    shows(&stage, &["Between agents"]);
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
    shows(&stage, &["was not answered", "Between agents"]);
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

/// The page of a machine is read, not pressed. So the error itself leads to the login.
#[test]
fn an_error_about_the_login_has_its_button() {
    let mut state = support::data::busy();
    for machine in &mut state.status.machines {
        machine.online = true;
    }
    state.login.password = Some(PASSWORD);
    let mut stage = Stage::new(Some(state), (1280.0, 4_000.0));
    stage.view("Machines");
    stage.reach("Open laptop");
    stage.wait_for("you are not logged in here");
    shows(&stage, &["It is not the PIN of a room"]);
    hides(&stage, &["Try again"]);
    stage.click("Log in");
    stage.write(PASSWORD);
    stage.key(Key::Enter);
    stage.settle();
    hides(&stage, &["you are not logged in here", "Murmur password"]);
}

/// Each machine refuses its values, but one button helps for all of them.
#[test]
fn the_list_of_machines_says_it_once_and_shows_the_values_after_it() {
    let mut stage = with_password();
    stage.click("Machines");
    stage.wait_for("Log in with your murmur password to see how busy your machines are.");
    hides(&stage, &["No values"]);
    stage.click("Log in");
    stage.write(PASSWORD);
    stage.key(Key::Enter);
    stage.settle();
    hides(&stage, &["Log in with your murmur password"]);
    stage.wait_for("CPU");
}
