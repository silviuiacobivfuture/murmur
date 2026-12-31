//! Rooms, names, and changes that need the Human's yes, as the window
//! shows and asks for them. The page is tested for the same in `managing.mjs`.
// The stand-in for the daemon needs a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use murmur_proto::{
    ApprovalOf, ArrangeAsk, Change, ChangeAsk, FirstPin, Request, RoomAsk, RoomPatch, Secret,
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
    support::settings::own_only(&mut state.status);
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
    shows(
        &stage,
        &["home", "office", "of ann, not yours", "No PIN", "Not ready"],
    );
    stage.reach("New room");
    shows(&stage, &["This is done on desk"]);
    assert!(!enabled(&stage, "Create"));
    fill(&mut stage, "Name of the room", "office");
    shows(&stage, &["Another room is already called office"]);
    stage.reach("Use office-2");
    fill(&mut stage, "New murmur password", "short");
    shows(&stage, &["At least 10 characters"]);
    assert!(!enabled(&stage, "Create"));
    fill(&mut stage, "New murmur password", "short enough");
    fill(&mut stage, "The same again", "short enough");
    stage.click("Create");
    let expected = Request::CreateRoom {
        room: "office-2".parse().unwrap(),
        machine: "desk".parse().unwrap(),
        password: Some(Secret("short enough".into())),
        another: true,
        pin: FirstPin::None,
    };
    assert!(stage.seen().contains(&expected), "{:?}", stage.seen());
}

#[test]
fn claudes_are_added_and_the_one_that_leads_comes_first() {
    let mut state = support::people::shared();
    managed::managed(&mut state.status);
    support::settings::own_only(&mut state.status);
    set_pin(&mut state, None);
    state.status.lead = None;
    state.status.settings.lacks = vec![murmur_proto::Lack::Lead];
    let mut stage = Stage::new(Some(state), SIZE);
    stage.room("home");
    shows(
        &stage,
        &["Not ready", "It needs a lead, which splits up the work"],
    );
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
    fill(&mut stage, "Murmur password there", "the password");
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
    stage.room("home");
    shows(&stage, &["Overview", "People and machines", "Storage"]);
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
    stage.room("home");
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
    stage.room("home");
    shows(&stage, &["Sell our coffee online", "Written by you"]);
    stage.pick("Approvals between the agents", "Auto");
    stage.wait_for("From then on, without asking you:");
    shows(&stage, &["Yes, change it", "agents of other Humans"]);
    stage.reach("Yes, change it");
    unlock(&mut stage, "1234");
    let change = Change::Approval {
        of: ApprovalOf::Room,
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
fn what_was_typed_in_a_claude_is_all_on_its_card_and_one_click_allows_it() {
    let mut state = support::people::shared();
    managed::managed(&mut state.status);
    support::settings::own_only(&mut state.status);
    // Messages wait as well, and have the same button above it.
    state.status.approvals.clear();
    let change = &mut state.status.changes[0];
    change.why.clear();
    let long = format!("send api@desk \"{}the end\"", "word ".repeat(300));
    change.change = Some(Change::Typed {
        machine: change.machine.clone(),
        command: long.clone(),
        request: "{}".into(),
    });
    let outcome = change.outcome.as_mut().unwrap();
    outcome.loosens = false;
    outcome.notes = vec!["It runs once.".into()];
    let mut stage = Stage::new(Some(state), SIZE);
    shows(&stage, &["Typed in ", &long, "It runs once."]);
    hides(&stage, &["asks for a change", "See what it does"]);
    stage.reach("Allow");
    let asked = changes(&stage);
    let [ChangeAsk::Answer { allow, seen, .. }] = &asked[..] else {
        panic!("{asked:?}")
    };
    assert_eq!((*allow, seen.as_str()), (true, managed::SEEN));
}

#[test]
fn a_setting_that_needs_a_pin_happens_once_one_is_set() {
    let mut stage = managing(None);
    stage.machine("desk");
    stage.pick("Receive policy for ", "Auto");
    shows(&stage, &["This needs a PIN first"]);
    let policies = |stage: &Stage| {
        let seen = stage.seen().into_iter();
        seen.filter(|one| matches!(one, Request::SetPolicy { .. }))
            .count()
    };
    assert_eq!(policies(&stage), 1);
    fill(&mut stage, "Murmur password", support::data::PASSWORD);
    fill(&mut stage, "New PIN", "1234");
    fill(&mut stage, "New PIN again", "1234");
    stage.reach("Set PIN and go on");
    stage.settle();
    assert_eq!(policies(&stage), 2);
    hides(&stage, &["This needs a PIN first"]);
}

#[test]
fn a_text_is_put_back_at_once() {
    let mut stage = managing(None);
    stage.room("home");
    stage.reach("Put back");
    let done = Some("It works.".to_owned());
    let expected = RoomPatch {
        done,
        ..RoomPatch::default()
    };
    let patches = stage.seen().into_iter().filter_map(|one| match one {
        Request::Room(RoomAsk::Change { patch, .. }) => Some(patch),
        _ => None,
    });
    assert_eq!(patches.collect::<Vec<_>>(), [expected]);
}

#[test]
fn a_template_says_what_it_replaces_and_is_used_after_a_yes() {
    let mut stage = managing(None);
    stage.room("home");
    stage.pick("Use a template", "build");
    shows(
        &stage,
        &[
            "Use the template build?",
            "This is replaced:",
            "agents, projects and messages",
        ],
    );
    stage.reach("Use it");
    let used = stage.seen().into_iter().any(|one| {
        matches!(one, Request::Room(RoomAsk::UseTemplate { template, .. }) if template.as_str() == "build")
    });
    assert!(used);
    stage.wait_for("Makes something new and tries it.");
    stage.reach("Delete the template coffee");
    stage.click("Delete");
    let deleted = |one: &Request| matches!(one, Request::Room(RoomAsk::DeleteTemplate { .. }));
    assert!(stage.seen().iter().any(deleted));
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
    stage.open_work("reviewer@desk");
    stage.act("More for reviewer@desk", "Rename");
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

/// What a room is for, what it works on, and all that waits, together.
fn with_tasks() -> State {
    let mut state = support::people::shared();
    assert!(board::play("tasks", &mut state.status));
    managed::managed(&mut state.status);
    support::settings::own_only(&mut state.status);
    state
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
