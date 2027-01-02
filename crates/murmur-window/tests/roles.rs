//! A lead that is away, and the settings of the main machine and new leads.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role as Kind};
use egui_kittest::kittest::Queryable;
use murmur_proto::{LeadChange, LeadGone, LeadLack, Leading, Request, Role, RoomAsk, Sender};
use support::{
    cards,
    look::{SIZE, choose, hides, last, listed, shows},
    stage::Stage,
};

#[test]
fn each_way_on_without_an_lead_is_offered_where_it_is_possible() {
    let mut stage = listed(cards::away(true, Some(cards::not_logged_in())));
    shows(
        &stage,
        &[
            "The lead is away",
            "docs@desk · for 7 min",
            "The last start did not work",
            "Claude Code is not logged in [start.not_logged_in]",
            "desk does not allow it yet. Allow it once in the room, under “The lead”.",
            "build-box is offline.",
            "Before it runs a command, it asks you here.",
        ],
    );
    let agent = "docs@desk".parse().unwrap();
    stage.click("Start it again");
    assert_eq!(last(&stage), Some(Request::RestartAgent { agent }));
    choose(&mut stage, "Choose another agent as lead", "Code reviewer");
    let agent = "reviewer@desk".parse().unwrap();
    assert_eq!(last(&stage), Some(Request::SetLead { agent }));
    choose(&mut stage, "Folder: An empty one", "design-tokens");
    stage.click("Start on laptop");
    let machine = "laptop".parse().unwrap();
    let folder = Some("/home/dev/projects/design-tokens".into());
    assert_eq!(last(&stage), Some(Request::StartLead { machine, folder }));
    shows(&stage, &["A new lead is starting on laptop"]);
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
    assert_eq!(last(&stage), Some(Request::WaitForLead));
    shows(&stage, &["Nothing waits for you"]);
    stage.room("home");
    let last = stage.window.get_by_label("You are waiting for the lead");
    last.scroll_to_me();
    stage.settle();
    shows(&stage, &["Choose another agent as lead"]);
    hides(&stage, &["Wait for it"]);
}

#[test]
fn only_the_owner_of_a_room_chooses_another_lead() {
    let mut state = support::people::shared();
    let office = &mut state.elsewhere[0].1.status;
    office.roles = cards::away(true, None).status.roles;
    office.approvals.clear();
    let mut stage = Stage::new(Some(state), SIZE);
    stage.click("Choose a room, 1 waiting in others");
    let option = stage
        .window
        .get_by_role_and_label(Kind::MenuItemRadio, "office");
    option.click();
    stage.wait_for("not yours");
    stage.ctrl(Key::Num1);
    shows(&stage, &["The lead is away", "who alone decides about it"]);
    hides(
        &stage,
        &["Wait for it", "Start it again", "Start a new one"],
    );
}

#[test]
fn the_settings_ask_for_a_move_and_change_the_order() {
    let mut stage = listed(cards::quiet());
    stage.room("home");
    shows(
        &stage,
        &[
            "If desk is away",
            "chosen by murmur",
            "May start Claude on desk",
            "laptop allows it.",
        ],
    );
    stage.reach("Move build-box up");
    let order = vec!["build-box".parse().unwrap(), "laptop".parse().unwrap()];
    assert_eq!(last(&stage), Some(Request::SetMainOrder { order }));
    stage.reach("Yes");
    assert_eq!(last(&stage), Some(Request::AllowStart { allowed: true }));
    stage.pick("Move the main machine to another one", "laptop");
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

#[test]
fn what_is_missing_and_why_another_one_leads_is_said() {
    let mut state = cards::away(false, None);
    if let Leading::Away { missing, .. } = &mut state.status.roles.leading {
        *missing = Some(LeadLack::NoPin.words());
    }
    let stage = listed(state);
    shows(&stage, &["murmur found nobody to lead", "murmur pin set"]);

    let mut state = cards::quiet();
    let lead = "docs@desk".parse().unwrap();
    let before = "api@laptop".parse().unwrap();
    let change = LeadChange::new(5, &lead, before, LeadGone::MachineAway, false);
    state.status.lead = Some(lead);
    state.status.roles.lead_change = Some(change);
    let mut stage = listed(state);
    stage.room("home");
    shows(
        &stage,
        &["laptop cannot be reached", "Notes for the next lead"],
    );
    stage.reach("Show the notes");
    let ask = RoomAsk::LeadNotes {
        from: Sender::User,
        text: None,
    };
    assert_eq!(last(&stage), Some(Request::Room(ask)));
}
