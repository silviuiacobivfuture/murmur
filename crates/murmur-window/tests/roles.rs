//! An orchestrator that is away, and the settings of the main machine and home.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role as Kind};
use egui_kittest::kittest::Queryable;
use murmur_proto::{Request, Role};
use support::{
    cards,
    look::{SIZE, choose, hides, last, listed, shows, stage},
    stage::Stage,
};

#[test]
fn each_way_on_without_an_orchestrator_is_offered_where_it_is_possible() {
    let mut stage = listed(cards::away(true, Some(cards::not_logged_in())));
    shows(
        &stage,
        &[
            "The orchestrator is away",
            "docs@desk · for 7 min",
            "The last start did not work",
            "Claude Code is not logged in [start.not_logged_in]",
            "desk does not allow it yet. Allow it once in the settings of this window.",
            "build-box is offline.",
            "Before it runs a command, it asks you here.",
        ],
    );
    let agent = "docs@desk".parse().unwrap();
    stage.click("Start it again");
    assert_eq!(last(&stage), Some(Request::RestartAgent { agent }));
    choose(
        &mut stage,
        "Choose another agent as orchestrator",
        "Code reviewer",
    );
    let agent = "reviewer@desk".parse().unwrap();
    assert_eq!(last(&stage), Some(Request::SetOrchestrator { agent }));
    choose(&mut stage, "Folder: An empty one", "design-tokens");
    stage.click("Start on laptop");
    let machine = "laptop".parse().unwrap();
    let folder = Some("/home/dev/projects/design-tokens".into());
    assert_eq!(
        last(&stage),
        Some(Request::StartOrchestrator { machine, folder })
    );
    shows(&stage, &["A new orchestrator is starting on laptop"]);
}

#[test]
fn starting_must_be_allowed_once_and_waiting_ends_the_question() {
    let mut state = cards::away(false, None);
    cards::forbid(&mut state.status);
    let mut stage = listed(state);
    shows(&stage, &["You have to allow that once."]);
    hides(&stage, &["Start on", "Start it again"]);
    stage.click("Allow it on desk");
    assert_eq!(last(&stage), Some(Request::AllowStart { allowed: true }));
    shows(&stage, &["Start on desk"]);
    stage.click("Wait for it");
    assert_eq!(last(&stage), Some(Request::WaitForOrchestrator));
    shows(&stage, &["Nothing needs your approval"]);
    stage.ctrl(Key::Num7);
    let last = stage
        .window
        .get_by_label("You are waiting for the orchestrator");
    last.scroll_to_me();
    stage.settle();
    shows(&stage, &["Choose another agent as orchestrator"]);
    hides(&stage, &["Wait for it"]);
}

#[test]
fn only_the_owner_of_a_session_chooses_another_orchestrator() {
    let mut state = support::people::shared();
    let office = &mut state.elsewhere[0].1.status;
    office.roles = cards::away(true, None).status.roles;
    office.approvals.clear();
    let mut stage = Stage::new(Some(state), SIZE);
    stage.click("Choose a session, 1 waiting in others");
    let option = stage
        .window
        .get_by_role_and_label(Kind::MenuItemRadio, "office");
    option.click();
    stage.wait_for("not yours");
    stage.ctrl(Key::Num6);
    shows(
        &stage,
        &["The orchestrator is away", "who alone decides about it"],
    );
    hides(
        &stage,
        &["Wait for it", "Start it again", "Start a new one"],
    );
}

#[test]
fn the_settings_ask_for_a_move_and_change_the_order() {
    let mut stage = stage(cards::quiet(), Key::Num7);
    stage.window.get_by_label("Set a PIN").scroll_to_me();
    stage.settle();
    shows(
        &stage,
        &[
            "Main machine and home",
            "If desk is away",
            "chosen by murmur",
            "May start Claude on desk",
            "laptop allows it.",
        ],
    );
    stage.click("Move build-box up");
    let order = vec!["build-box".parse().unwrap(), "laptop".parse().unwrap()];
    assert_eq!(last(&stage), Some(Request::SetMainOrder { order }));
    stage.click("Yes");
    assert_eq!(last(&stage), Some(Request::AllowStart { allowed: true }));
    choose(&mut stage, "Move main machine to another machine", "laptop");
    let to = "laptop".parse().unwrap();
    let role = Role::Main;
    assert_eq!(last(&stage), Some(Request::AskRole { role, to }));
    shows(
        &stage,
        &[
            "Asked. Now accept it above",
            "Make laptop the main machine?",
        ],
    );
    stage.click("Answer the request");
    shows(&stage, &["A machine takes over"]);
}
