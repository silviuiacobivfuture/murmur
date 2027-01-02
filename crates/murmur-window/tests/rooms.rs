//! Several rooms, and several Humans in one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::kittest::{By, NodeT as _, Queryable};
use murmur_proto::{Request, Sender};
use support::{
    data,
    look::{self, seen_in as seen},
    people::{HOME, OFFICE, invitation, shared},
    stage::Stage,
};

const LARGE: (f32, f32) = (1120.0, 740.0);
const TALL: (f32, f32) = (1120.0, 5000.0);

fn choose(stage: &mut Stage, menu: &str, name: &str) {
    // A small window puts the name of the room before it.
    stage.window.get_by_label_contains(menu).click();
    stage.settle();
    // The list in the settings has the names as well.
    let role = Role::MenuItemRadio;
    stage.window.get_by_role_and_label(role, name).click();
    stage.settle();
}

fn to_office(stage: &mut Stage) {
    choose(stage, "Choose a room, 1 waiting in others", "office");
    // Home names the owner of the others as well.
    stage.wait_for("Choose a room, 2 waiting in others");
    assert!(stage.shows("of ann, not yours"));
}

#[test]
fn what_is_done_after_switching_happens_in_the_other_room() {
    let mut stage = Stage::new(Some(shared()), LARGE);
    to_office(&mut stage);
    stage.ctrl(Key::Num6);
    assert!(stage.shows("Monthly reports") && !stage.shows("Code reviewer"));
    stage.view("Inbox");
    // Those of the other room are before it.
    for is_click in [false, true] {
        let all = stage.window.get_all_by_label("Allow");
        let last = all.last().unwrap();
        match is_click {
            true => last.click(),
            false => last.scroll_to_me(),
        }
        look::wait_until_steady(&mut stage);
    }
    stage.settle();
    let decided = |request: &Request| matches!(request, Request::Decide { allow: true, .. });
    assert!(seen(&stage, OFFICE).iter().any(decided));
    assert!(!seen(&stage, HOME).iter().any(decided));
}

#[test]
fn drafts_stay_with_their_room_and_are_not_lost_when_closing() {
    let mut stage = Stage::new(Some(shared()), LARGE);
    stage.ctrl(Key::Num2);
    stage.write("Half a thought for home");
    to_office(&mut stage);
    assert!(!stage.holds("Half a thought"));
    stage.window.key_press(Key::Escape);
    stage.window.step();
    assert!(!stage.wishes.lock().unwrap().close);
    stage.settle();
    assert!(stage.shows("1 message that is not sent yet"));
    stage.click("Cancel");
    choose(&mut stage, "Choose a room, 2 waiting in others", "home");
    stage.wait_until_connected();
    assert!(stage.holds("Half a thought for home"));
    stage.key(Key::Enter);
    stage.settle();
    let sent = |request: &Request| matches!(request, Request::Send { from: Sender::User, text, .. } if text.contains("Half"));
    assert!(seen(&stage, HOME).iter().any(sent));
}

#[test]
fn a_room_that_is_gone_gives_way_to_the_usual_one() {
    let mut stage = Stage::new(Some(shared()), LARGE);
    to_office(&mut stage);
    let state = stage.daemon.take().unwrap().state.clone();
    stage.wait_for("Not connected");
    {
        let mut state = state.lock().unwrap();
        state.elsewhere.clear();
        state.status.rooms.truncate(1);
    }
    stage.daemon = Some(support::Fake::share(stage.socket(), state));
    stage.wait_for("office is not on this machine any more");
    stage.wait_for("Code reviewer");
    assert!(!stage.shows("not yours"));
}

#[test]
fn a_small_window_says_whose_room_it_is() {
    let mut stage = Stage::new(Some(shared()), (460.0, 620.0));
    to_office(&mut stage);
    // Home has the choice of rooms, all other views only say the name.
    let named = |stage: &Stage| {
        let is_named = stage.shows("office. Choose a room") || stage.shows("In office");
        is_named && stage.shows("of ann, not yours")
    };
    assert!(named(&stage));
    for key in [Key::Num2, Key::Num1, Key::Num8] {
        stage.ctrl(key);
        assert!(named(&stage));
    }
}

#[test]
fn others_are_named_and_only_their_own_human_controls_their_machines() {
    let mut stage = Stage::new(Some(shared()), TALL);
    stage.ctrl(Key::Num6);
    assert!(stage.shows("frontend@laptop of bob"));
    stage.ctrl(Key::Num2);
    stage.click("Code reviewer, reviewer@desk");
    assert!(stage.shows("Hello, bob here") && stage.shows("bob"));
    stage.view("Machines");
    stage.reach("Open laptop, ");
    assert!(stage.shows("Only bob decides about policies"));
    assert!(stage.shows("Only bob sees how busy"));
    for gone in ["Receive policy for", "Open frontend", "Terminal", "Load"] {
        assert!(!stage.shows(gone), "{gone}");
    }
    stage.machine("desk");
    assert!(stage.shows("Receive policy for desk"));
    // The owner of a room chooses who leads, and nobody else.
    stage.room("home");
    assert!(stage.shows("Choose the lead"));
    to_office(&mut stage);
    stage.room("office");
    let change = By::new().predicate(|node| {
        node.role() != Role::Label && node.label().is_some_and(|label| label == "Change the lead")
    });
    let change = stage.window.get(change);
    assert!(change.accesskit_node().is_disabled());
    assert!(stage.shows("This room belongs to ann"));
    assert!(!stage.shows("Invite somebody"));
}

#[test]
fn inviting_asks_for_names_and_password_and_shows_the_code_once() {
    let mut state = shared();
    state.status.humans[0].name = None;
    let mut stage = Stage::new(Some(state), TALL);
    stage.room("home");
    stage.click("Invite somebody");
    assert!(stage.shows("Share a room only with people you trust"));
    stage.write("carol");
    stage.key(Key::Tab);
    stage.write("dan");
    stage.key(Key::Tab);
    stage.write("a guess");
    stage.key(Key::Enter);
    stage.settle();
    assert!(stage.shows("that is not the password [pair.rejected]"));
    stage.window.get_by_label("Murmur password").focus();
    stage.settle();
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.settle();
    assert!(stage.shows("Invitation for carol"));
    stage.click("Copy the invitation");
    let copied = stage.wishes.lock().unwrap().copied.clone();
    assert_eq!(copied, [invitation().code().0]);
    let invites = seen(&stage, HOME)
        .into_iter()
        .filter_map(|request| match request {
            Request::Invite { human, owner, .. } => Some((human, owner)),
            _ => None,
        });
    let expected = (Some("carol".parse().unwrap()), Some("dan".parse().unwrap()));
    assert_eq!(invites.collect::<Vec<_>>(), [expected.clone(), expected]);
    stage.key(Key::Escape);
    assert!(!stage.shows(&invitation().code().0));
}

#[test]
fn an_invitation_leads_into_the_room_it_is_for() {
    let mut state = shared();
    state.status.rooms.truncate(1);
    let mut stage = Stage::new(Some(state), TALL);
    stage.view("Rooms");
    stage.click("Join a room");
    stage.click("I have an invitation");
    stage.write("not a code");
    stage.key(Key::Enter);
    assert!(stage.shows("This is not a whole invitation"));
    // It only looked for rooms.
    let is_accepted = |request: &Request| matches!(request, Request::AcceptInvitation { .. });
    assert!(!seen(&stage, HOME).iter().any(is_accepted));
    stage.key(Key::Escape);
    stage.click("Join a room");
    stage.click("I have an invitation");
    stage.write(&invitation().code().0);
    stage.key(Key::Enter);
    stage.wait_for("of ann, not yours");
    assert!(stage.shows("This machine is in the room office now"));
    assert!(seen(&stage, HOME).iter().any(|request| matches!(request,
        Request::AcceptInvitation { machine, another: true, .. } if machine.as_str() == "desk")));
}

#[test]
fn a_guest_needs_a_pin_to_invite_a_machine() {
    let mut state = shared();
    state.elsewhere[0].1.pin = Some("4711".into());
    state.elsewhere[0].1.status.pin_set = true;
    let mut stage = Stage::new(Some(state), TALL);
    to_office(&mut stage);
    stage.room("office");
    stage.click("Invite another machine of yours");
    assert!(stage.shows("Unlock") && !stage.shows("Create invitation"));
    stage.write("4711");
    stage.key(Key::Enter);
    stage.settle();
    stage.click("Create invitation");
    assert!(stage.shows("Invitation for your other machine"));
    let asked = |request: &Request| matches!(request, Request::Invite { human: None, .. });
    assert!(seen(&stage, OFFICE).iter().any(asked));
}

#[test]
fn humans_and_invitations_can_be_taken_away() {
    let mut stage = Stage::new(Some(shared()), TALL);
    stage.room("home");
    stage.click("Cancel the invitation for carol");
    stage.click("Remove bob from the room");
    stage.click("Remove from room");
    let expected = [
        Request::CancelInvitation {
            human: Some("carol".parse().unwrap()),
        },
        Request::RemoveHuman {
            human: "bob".parse().unwrap(),
        },
    ];
    assert_eq!(seen(&stage, HOME), expected);
}

#[test]
fn the_window_opens_again_where_it_was_left() {
    let mut stage = Stage::new(Some(shared()), LARGE);
    to_office(&mut stage);
    stage.ctrl(Key::Num4);
    assert!(stage.shows("New versions"));
    stage.reopen();
    stage.wait_for("of ann, not yours");
    assert!(stage.shows("New versions"));
}

#[test]
fn a_room_that_ended_meanwhile_is_no_problem() {
    let mut stage = Stage::new(Some(shared()), LARGE);
    to_office(&mut stage);
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.state.lock().unwrap().elsewhere.clear();
    stage.reopen();
    stage.wait_for("Code reviewer");
    assert!(!stage.shows("is not on this machine any more"));
}

/// The daemon checks the murmur password.
#[test]
fn a_new_pin_is_typed_twice_and_only_then_set() {
    let mut stage = Stage::new(Some(data::busy()), TALL);
    let is_set = |request: &Request| matches!(request, Request::SetPin { .. });
    stage.room("home");
    stage.click("Set a PIN");
    assert!(stage.shows("shows that you set it and not a program"));
    stage.write(data::PASSWORD);
    stage.key(Key::Tab);
    stage.write("4711");
    stage.key(Key::Tab);
    stage.write("4712");
    stage.key(Key::Enter);
    assert!(stage.shows("The two new PINs differ"));
    assert!(!stage.seen().iter().any(is_set));
    stage.click("New PIN again");
    stage.ctrl(Key::A);
    stage.write("4711");
    stage.key(Key::Enter);
    let sent = stage.seen().into_iter().find(is_set);
    let Some(Request::SetPin { password, .. }) = sent else {
        panic!("not set");
    };
    assert_eq!(password.unwrap().0, data::PASSWORD);
    let daemon = stage.daemon.as_ref().unwrap().state.clone();
    assert_eq!(daemon.lock().unwrap().pin.as_deref(), Some("4711"));
}
