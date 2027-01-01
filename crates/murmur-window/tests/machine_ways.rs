//! What the page of a machine leads to: moving an agent, Claude sessions that murmur does
//! not know yet, an invitation, and the key of Plane. Each is done by that machine.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::kittest::Queryable;
use murmur_proto::{ControlAsk, PlaneAsk, Request};
use support::{State, board, data, people::invitation, stage::Stage};

const TALL: (f32, f32) = (1280.0, 4_000.0);

/// Unlocked, since another machine wants to see the PIN.
fn stage(mut state: State) -> Stage {
    for machine in &mut state.status.machines {
        machine.online = true;
    }
    state.pin = Some("1234".into());
    state.status.pin_set = true;
    let mut stage = Stage::new(Some(state), TALL);
    stage.view("Machines");
    stage.reach("Unlock");
    stage.write("1234");
    stage.key(Key::Enter);
    stage.wait_for("Disk almost full");
    stage
}

/// What a machine was asked to do, by its name.
fn done(stage: &Stage) -> Vec<(String, Request)> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Control(ControlAsk::Do {
            machine, change, ..
        }) => Some((machine.to_string(), *change)),
        _ => None,
    })
    .collect()
}

/// Opens the page of a machine and lets it be changed from here.
fn allowed(stage: &mut Stage, name: &str) {
    stage.machine(name);
    stage.wait_for("What your other machines may do here");
    stage.reach("Allow: Change its settings");
    stage.reach("Murmur password");
    stage.write("right");
    let allow = stage.window.get_all_by_label("Allow").last().unwrap();
    allow.click();
    stage.wait_for("Forbid: Change its settings");
}

#[test]
fn an_agent_moves_with_the_sheet_that_is_there_for_it() {
    let mut stage = stage(data::busy());
    stage.machine("laptop");
    stage.reach("Move an agent of this machine to another room");
    stage
        .window
        .get_by_role_and_label(Role::MenuItemRadio, "Design tokens")
        .click();
    stage.wait_for("Move Design tokens to which room?");
    assert!(done(&stage).is_empty());
}

#[test]
fn only_the_sessions_of_that_machine_are_offered() {
    let mut stage = stage(data::busy());
    allowed(&mut stage, "laptop");
    stage.reach("Add Claude sessions");
    stage.wait_for("Price list");
    assert!(stage.shows("These are the Claude sessions of laptop."));
    stage.reach("Price list, not taken");
    stage.click("Add 1 agent");
    stage.wait_for("Added Price list");
    let all = done(&stage);
    assert!(all.iter().all(|(machine, _)| machine == "laptop"));
    assert!(matches!(
        all.last(),
        Some((_, Request::EnableAgent { claude_session, .. })) if claude_session == "there-laptop"
    ));
}

#[test]
fn a_machine_enters_the_room_of_an_invitation() {
    let mut stage = stage(data::busy());
    stage.machine("laptop");
    stage.wait_for("What your other machines may do here");
    stage.reach("Accept an invitation");
    stage.wait_for("Allow your other machines to work on laptop?");
    stage.key(Key::Escape);
    allowed(&mut stage, "laptop");
    stage.reach("Accept an invitation");
    stage.wait_for("Accept an invitation on laptop");
    stage.write("murmur-cut");
    stage.key(Key::Enter);
    assert!(stage.shows("This is not a whole invitation") && done(&stage).is_empty());
    stage.ctrl(Key::A);
    stage.write(&invitation().code().0);
    stage.key(Key::Enter);
    stage.wait_for("Joined the room on laptop");
    stage.wait_for("office");
    let Some((
        machine,
        Request::AcceptInvitation {
            code,
            machine: name,
            own,
            ..
        },
    )) = done(&stage).pop()
    else {
        panic!("{:?}", done(&stage));
    };
    assert_eq!(
        (machine.as_str(), name.as_str(), own),
        ("laptop", "laptop", false)
    );
    assert_eq!(code.0, invitation().code().0);
}

#[test]
fn an_invitation_to_the_shared_room_is_made_from_there() {
    let mut stage = stage(data::busy());
    stage.machine("laptop");
    stage.wait_for("What your other machines may do here");
    stage.reach("More for the room main");
    let invite = stage.window.get_all_by_label_contains("Invite somebody");
    invite.last().unwrap().click();
    stage.wait_for("Invite somebody to this room");
}

#[test]
fn the_key_of_plane_goes_to_that_machine_alone() {
    let mut state = data::busy();
    assert!(board::play("tasks", &mut state.status));
    state.status.plane.as_mut().unwrap().keepers = vec!["desk".into()];
    let mut stage = stage(state);
    allowed(&mut stage, "laptop");
    stage.reach("Set: Key of Plane");
    stage.wait_for("Key of Plane on laptop");
    assert!(stage.shows("This machine does not keep it."));
    stage.write("plane_api_wrong");
    stage.key(Key::Enter);
    stage.wait_for("Plane does not accept this key");
    stage.ctrl(Key::A);
    stage.write(board::KEY);
    assert!(!stage.holds(board::KEY) && !stage.shows(board::KEY));
    stage.key(Key::Enter);
    stage.wait_for("The key is that of");
    stage
        .window
        .get_by_role_and_label(Role::Button, "Connect")
        .click();
    stage.wait_for("laptop has the key of Plane");
    stage.wait_for("Replace: Key of Plane");
    let own = stage.seen().into_iter();
    let own = own.filter(|one| matches!(one, Request::Plane(_)));
    assert_eq!(own.count(), 0, "this machine never got it");
    let Some((machine, Request::Plane(PlaneAsk::Connect { key, .. }))) = done(&stage).pop() else {
        panic!("{:?}", done(&stage));
    };
    assert_eq!((machine.as_str(), key.0.as_str()), ("laptop", board::KEY));
}

#[test]
fn without_tasks_nothing_asks_for_a_key() {
    let mut state = data::busy();
    state.status.plane = None;
    state.status.settings.tasks = false;
    let mut stage = stage(state);
    stage.machine("laptop");
    stage.wait_for("What your other machines may do here");
    assert!(!stage.shows("Key of Plane"));
}
