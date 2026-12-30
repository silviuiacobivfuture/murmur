//! Rooms, teams, names, and changes that need the Human's yes, as the window
//! shows and asks for them. The page is tested for the same in `managing.mjs`.
// The stand-in for the daemon needs a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use murmur_proto::{
    ApprovalOf, ArrangeAsk, Change, ChangeAsk, Request, Secret, TeamAsk, TeamPatch,
};
use support::{
    State, board,
    look::{SIZE, enabled, hides, last, shows},
    managed,
    stage::Stage,
};

fn managing(pin: Option<&str>) -> Stage {
    let mut state = support::people::shared();
    managed::managed(&mut state.status);
    set_pin(&mut state, pin);
    Stage::new(Some(state), SIZE)
}

fn set_pin(state: &mut State, pin: Option<&str>) {
    state.pin = pin.map(Into::into);
    state.status.pin_set = pin.is_some();
    for room in &mut state.status.rooms {
        room.pin_set = Some(pin.is_some());
    }
}

/// Types into the field with this name, in place of what is there.
fn fill(stage: &mut Stage, name: &str, text: &str) {
    stage.reach(name);
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write(text);
}

fn unlock(stage: &mut Stage, pin: &str) {
    shows(stage, &["Enter your PIN"]);
    stage.write(pin);
    stage.key(Key::Enter);
}

fn changes(stage: &Stage) -> Vec<ChangeAsk> {
    let asks = stage.seen().into_iter();
    asks.filter_map(|one| match one {
        Request::Change(ask) => Some(ask),
        _ => None,
    })
    .collect()
}

#[test]
fn a_room_is_created_after_everything_is_right() {
    let mut stage = managing(None);
    stage.view("Rooms");
    shows(&stage, &["home", "office", "of ann, not yours", "No PIN"]);
    stage.reach("New room");
    shows(&stage, &["This is done on desk"]);
    assert!(!enabled(&stage, "Create"));
    fill(&mut stage, "Name of the room", "office");
    shows(&stage, &["Another room is already called office"]);
    stage.reach("Use office-2");
    fill(&mut stage, "New password", "short");
    shows(&stage, &["At least 10 characters"]);
    assert!(!enabled(&stage, "Create"));
    fill(&mut stage, "New password", "short enough");
    fill(&mut stage, "The same again", "short enough");
    stage.click("Create");
    let expected = Request::CreateRoom {
        room: "office-2".parse().unwrap(),
        machine: "desk".parse().unwrap(),
        password: Secret("short enough".into()),
        another: true,
    };
    assert!(stage.seen().contains(&expected), "{:?}", stage.seen());
}

#[test]
fn claudes_are_added_and_the_one_that_leads_comes_first() {
    let mut state = support::people::shared();
    managed::managed(&mut state.status);
    set_pin(&mut state, None);
    state.status.lead = None;
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Rooms");
    stage.reach("Open home, yours");
    shows(&stage, &["Not ready: the room needs a lead."]);
    stage.reach("Add agents");
    stage.wait_for("Till");
    shows(&stage, &["leaves attic, which is then without a lead"]);
    assert!(!enabled(&stage, "Add"));
    stage.reach("Till, not taken");
    stage.reach("scout, not taken");
    shows(&stage, &["Till, taken", "scout, taken"]);
    assert!(!enabled(&stage, "Add 2 agents"));
    stage.reach("Let scout lead");
    stage.click("Add 2 agents");
    let added: Vec<_> = stage
        .seen()
        .into_iter()
        .filter_map(|one| match one {
            Request::EnableAgent {
                claude_session,
                switch,
                ..
            } => Some((claude_session, switch)),
            _ => None,
        })
        .collect();
    assert_eq!(added, [("s2".into(), true), ("s1".into(), false)]);
}

#[test]
fn a_found_room_is_joined_with_its_password() {
    let mut stage = managing(None);
    stage.view("Rooms");
    stage.reach("Join a room");
    stage.wait_for("workshop");
    shows(&stage, &["on attic", "I have an invitation"]);
    assert!(!enabled(&stage, "Join"));
    fill(&mut stage, "Password of the room", "the password");
    stage.click("Join");
    let joined = stage.seen().into_iter().find_map(|one| match one {
        Request::Join { through, room, .. } => Some((through.to_string(), room)),
        _ => None,
    });
    assert_eq!(joined, Some(("100.64.0.9:47800".into(), Some([9; 16]))));
}

#[test]
fn a_room_is_renamed_in_place_and_left_after_a_question() {
    let mut stage = managing(None);
    stage.view("Rooms");
    stage.reach("Open home, yours");
    shows(&stage, &["Who is in it", "Password and PIN", "Storage"]);
    stage.reach("Edit Name");
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("barn");
    stage.reach("Save");
    let name = "barn".parse().unwrap();
    assert_eq!(
        last(&stage),
        Some(Request::Arrange(ArrangeAsk::RenameRoom { name }))
    );
    stage.wait_for("barn");
    stage.reach("Leave this room");
    shows(
        &stage,
        &["What is deleted on desk", "the other machines keep"],
    );
    hides(&stage, &["Type barn"]);
    stage.reach("Leave the room");
    assert!(stage.seen().contains(&Request::Leave));
}

#[test]
fn leaving_alone_needs_the_name_because_everything_is_lost() {
    let mut state = support::people::shared();
    state.status.machines.truncate(1);
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Rooms");
    stage.reach("Open home, yours");
    stage.reach("Leave this room");
    shows(&stage, &["all of it is lost"]);
    assert!(!enabled(&stage, "Leave the room"));
    stage.reach("Type home");
    stage.write("home");
    assert!(enabled(&stage, "Leave the room"));
    stage.reach("Leave the room");
    assert!(stage.seen().contains(&Request::Leave));
}

#[test]
fn more_freedom_is_shown_first_and_the_yes_is_for_exactly_that() {
    let mut stage = managing(Some("1234"));
    stage.view("Teams");
    stage.reach("Open @");
    shows(&stage, &["Sell our coffee online", "Written by you"]);
    let team = stage
        .daemon
        .as_ref()
        .unwrap()
        .state
        .lock()
        .unwrap()
        .status
        .teams[0]
        .name
        .clone();
    stage.pick("Approvals between members of", "Auto");
    stage.wait_for("From then on, without asking you:");
    shows(&stage, &["Yes, change it", "everybody outside @"]);
    stage.reach("Yes, change it");
    unlock(&mut stage, "1234");
    let change = Change::Approval {
        of: ApprovalOf::Team(team),
        policy: Some(murmur_core::Policy::Auto),
    };
    let asked = changes(&stage);
    assert_eq!(asked[0], ChangeAsk::Preview { change });
    let yes = asked.iter().find_map(|ask| match ask {
        ChangeAsk::Answer { allow, seen, .. } => Some((*allow, seen.as_str())),
        _ => None,
    });
    assert_eq!(yes, Some((true, managed::SEEN)));
}

#[test]
fn without_a_pin_a_yes_offers_to_set_one_and_a_no_needs_none() {
    let mut stage = managing(None);
    shows(
        &stage,
        &["asks for a change", "We ask you about 40 messages"],
    );
    stage.reach("See what it does");
    shows(&stage, &["An agent could have written this reason"]);
    assert!(!enabled(&stage, "Yes, change it"));
    stage.reach("Set a PIN");
    shows(&stage, &["shows that you set it and not a program"]);
    stage.key(Key::Escape);
    stage.click("No");
    let asked = changes(&stage);
    assert!(matches!(
        asked[..],
        [ChangeAsk::Answer { allow: false, .. }]
    ));
    hides(&stage, &["asks for a change"]);
}

#[test]
fn a_setting_that_needs_a_pin_happens_once_one_is_set() {
    let mut stage = managing(None);
    stage.view("Settings");
    stage.pick("Receive policy for ", "Auto");
    shows(&stage, &["This needs a PIN first"]);
    let policies = |stage: &Stage| {
        let seen = stage.seen().into_iter();
        seen.filter(|one| matches!(one, Request::SetPolicy { .. }))
            .count()
    };
    assert_eq!(policies(&stage), 1);
    fill(&mut stage, "Room password", support::data::PASSWORD);
    fill(&mut stage, "New PIN", "1234");
    fill(&mut stage, "New PIN again", "1234");
    stage.reach("Set PIN and go on");
    stage.settle();
    assert_eq!(policies(&stage), 2);
    hides(&stage, &["This needs a PIN first"]);
}

#[test]
fn texts_and_roles_change_at_once() {
    let mut stage = managing(None);
    stage.view("Teams");
    stage.reach("Open @");
    let last_patch = |stage: &Stage| match last(stage) {
        Some(Request::Team(TeamAsk::Change { patch, .. })) => patch,
        other => panic!("{other:?}"),
    };
    stage.reach("Put back");
    let done = Some("It works.".to_owned());
    let expected = TeamPatch {
        done,
        ..TeamPatch::default()
    };
    assert_eq!(last_patch(&stage), expected);
}

#[test]
fn a_team_begins_with_a_template() {
    let mut stage = managing(None);
    stage.view("Teams");
    stage.reach("New team from build");
    shows(&stage, &["It wants 2 workers and 1 reviewer"]);
    stage.reach("Create team");
    let begun = stage.seen().into_iter().any(|one| {
        matches!(one, Request::Team(TeamAsk::FromTemplate { team, .. }) if team.as_str() == "build")
    });
    assert!(begun);
    shows(&stage, &["@build", "What it is for"]);
}

#[test]
fn a_conversation_comes_back_with_undo() {
    let mut stage = managing(None);
    stage.view("Messages");
    stage.reach("More for ");
    stage.click_on("Remove conversation");
    stage.wait_for("Removed the conversation with");
    stage.reach("Undo");
    let undone = stage.seen().into_iter().filter_map(|one| match one {
        Request::Arrange(ArrangeAsk::RemoveConversation { undo, .. }) => Some(undo),
        _ => None,
    });
    assert_eq!(undone.collect::<Vec<_>>(), [false, true]);
}

#[test]
fn an_agent_gets_only_a_name_that_is_free() {
    let mut stage = managing(None);
    stage.view("Agents");
    stage.reach("Rename reviewer");
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("lead");
    shows(&stage, &["Only the lead of a room can be called lead"]);
    assert!(!enabled(&stage, "Rename"));
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("texts");
    stage.click("Rename");
    assert!(matches!(
        last(&stage),
        Some(Request::Arrange(ArrangeAsk::RenameAgent { name: Some(name), .. })) if name.as_str() == "texts"
    ));
}

#[test]
fn why_a_message_waits_is_said_in_a_sentence() {
    let mut stage = managing(None);
    stage.reach("Why does it wait?");
    stage.wait_for("murmur then asks you");
    shows(&stage, &["Change that"]);
}

/// What a team is, what it works on, and all that waits, together.
fn with_tasks() -> State {
    let mut state = support::people::shared();
    assert!(board::play("tasks", &mut state.status));
    let tasks = state.status.teams[0].settings.clone().unwrap();
    managed::managed(&mut state.status);
    let settings = state.status.teams[0].settings.as_mut().unwrap();
    (settings.tasks, settings.projects) = (tasks.tasks, tasks.projects);
    state
}

#[test]
fn a_team_without_plane_leads_to_it() {
    let mut stage = managing(None);
    stage.view("Teams");
    stage.reach("Open @");
    stage.reach("Connect Plane");
    stage.wait_for("Give murmur an account of its own");
}

#[test]
fn a_team_has_its_rules_and_its_projects_on_one_page() {
    let mut stage = Stage::new(Some(with_tasks()), (1280.0, 2_400.0));
    stage.view("Teams");
    stage.reach("Open @shop");
    shows(
        &stage,
        &["No price changes without me", "Work on tasks", "SHOP"],
    );
    hides(&stage, &["Connect Plane"]);
}

/// They hold up the rest, which is in the order in which it came.
#[test]
fn different_versions_are_above_all_that_waits() {
    let mut state = with_tasks();
    assert!(board::play("versions", &mut state.status));
    let stage = Stage::new(Some(state), (1280.0, 4_800.0));
    let top = |text: &str| {
        let mut all = stage.window.get_all_by_label_contains(text);
        all.next().unwrap().rect().top()
    };
    let versions = top("Different versions");
    for other in ["asks for a change", "Is “Customers get"] {
        assert!(versions < top(other), "{other}");
    }
}
