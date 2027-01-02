//! Every room of the Human is there to move an agent to, also one that this machine does
//! not serve yet.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::kittest::Queryable;
use murmur_proto::{ArrangeAsk, LoginAsk, Request, Secret};
use support::{
    State, data,
    look::{hides, last, listed, shows},
    managed,
    stage::Stage,
};

fn plain() -> State {
    let mut state = data::busy();
    managed::managed(&mut state.status);
    state.status.approvals.clear();
    state.status.changes.clear();
    state
}

fn press(stage: &mut Stage, name: &str) {
    let rows = stage.window.get_all_by_role_and_label(Role::Button, name);
    rows.last().unwrap().click();
    stage.settle();
}

fn choose_agent(stage: &mut Stage, agent: &str) {
    stage.view("Rooms");
    stage.key(Key::M);
    let row = stage.window.get_all_by_label_contains(agent).last();
    row.unwrap().click();
    stage.settle();
    stage.wait_for("garden");
}

fn enter(id: u8) -> Request {
    Request::Login(LoginAsk::Enter {
        rooms: vec![[id; 16]],
        password: Secret(data::PASSWORD.into()),
    })
}

#[test]
fn the_machine_gets_into_a_room_first_and_the_agent_follows() {
    let mut stage = listed(plain());
    choose_agent(&mut stage, "Code reviewer, reviewer@desk");
    shows(
        &stage,
        &[
            "On laptop, tablet",
            "On laptop, tablet, off now",
            "New room",
        ],
    );
    // Somebody invited the Human to this one, which is answered under Rooms.
    hides(&stage, &["client", "Looking for your other rooms"]);

    press(&mut stage, "garden");
    shows(&stage, &["desk does not serve garden yet."]);
    stage.write(data::PASSWORD);
    stage.click("Move");
    stage.wait_for("No machine of garden is on.");
    assert_eq!(last(&stage), Some(enter(4)));

    stage.click("Another room");
    press(&mut stage, "shop");
    stage.write(data::PASSWORD);
    stage.click("Move");
    stage.wait_for("Code reviewer is in shop now");
    let seen = stage.seen();
    assert!(seen.contains(&enter(2)));
    let follows = Request::Arrange(ArrangeAsk::MoveAgent {
        agent: "reviewer".parse().unwrap(),
        to: "02".repeat(16),
    });
    assert_eq!(last(&stage), Some(follows));
}

#[test]
fn a_wrong_password_moves_nothing_and_another_machine_says_what_to_do() {
    let mut stage = listed(plain());
    choose_agent(&mut stage, "Code reviewer, reviewer@desk");
    press(&mut stage, "shop");
    stage.write("not this one");
    stage.click("Move");
    stage.wait_for("that is not the password");
    shows(&stage, &["Try again"]);
    let is_move = |one: &Request| matches!(one, Request::Arrange(ArrangeAsk::MoveAgent { .. }));
    assert!(!stage.seen().iter().any(is_move));
    stage.key(Key::Escape);

    choose_agent(&mut stage, "frontend@laptop");
    shows(
        &stage,
        &["laptop does not serve this room yet. Log in there and choose it"],
    );
}
