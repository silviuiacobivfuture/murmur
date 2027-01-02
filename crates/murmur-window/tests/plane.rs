//! Connecting Plane, its accounts, and the projects of a room, as the Human uses them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role as Kind};
use egui_kittest::kittest::{NodeT, Queryable};
use murmur_proto::{AccountId, Change, ChangeAsk, Failure, PlaneAsk, Request};
use support::{
    State, board, data,
    look::{SIZE, choose, enabled, hides, last, shows},
    stage::Stage,
};

const TALL: (f32, f32) = (1280.0, 3_000.0);

fn state(scenes: &[&str]) -> State {
    let mut state = data::busy();
    // Nothing else waits.
    state.history.clear();
    state.status.approvals.clear();
    state.status.questions.clear();
    state.status.dialogs.clear();
    for scene in scenes {
        assert!(board::play(scene, &mut state.status), "{scene}");
    }
    state
}

fn stage(scenes: &[&str]) -> Stage {
    Stage::new(Some(state(scenes)), SIZE)
}

/// The dots in the field, or nothing.
fn typed_key(stage: &Stage) -> String {
    let field = stage.window.get_by_role(Kind::TextInput);
    field.accesskit_node().value().unwrap_or_default()
}

fn to_the_key(stage: &mut Stage) {
    stage.open_plane();
    stage.wait_for("An account only for murmur");
    stage.key(Key::Enter);
    stage.write("plane.example.com/shop/projects/");
    stage.key(Key::Enter);
    shows(stage, &["Invite it to Plane"]);
    stage.click("Open the members");
    stage.click("Go on");
    shows(stage, &["It is kept encrypted on all your machines"]);
}

#[test]
fn plane_is_connected_and_the_key_is_gone_afterwards() {
    let mut stage = stage(&[]);
    to_the_key(&mut stage);
    let opened = stage.wishes.lock().unwrap().opened.clone();
    assert_eq!(opened, ["https://plane.example.com/shop/settings/members"]);
    stage.write(board::OWN_KEY);
    hides(&stage, &[board::OWN_KEY]);
    assert!(!stage.holds(board::OWN_KEY), "it is a secret");
    stage.key(Key::Enter);
    stage.wait_for("This is your own account");
    assert!(!enabled(&stage, "Connect"));
    stage.click("I know that, and want to use it");
    choose(&mut stage, "Who are you there: Choose", "Ann");
    stage.click("Connect");
    stage.wait_for("Last answer");
    let Some(Request::Plane(PlaneAsk::Connect { key, you, .. })) = last(&stage) else {
        panic!("{:?}", last(&stage));
    };
    assert_eq!(
        (key.0.as_str(), you.unwrap().name.as_str()),
        (board::OWN_KEY, "Ann")
    );
    // Neither shown nor kept for another try.
    stage.wait_for("Your accounts");
    stage.reach("New key: shop");
    shows(&stage, &["A new key for shop"]);
    assert_eq!(typed_key(&stage), "");
}

#[test]
fn a_wrong_key_says_what_to_do_and_leaving_forgets_it() {
    let mut stage = stage(&[]);
    to_the_key(&mut stage);
    stage.write("plane_api_wrong");
    stage.key(Key::Enter);
    stage.wait_for("Plane does not accept this key");
    shows(&stage, &["make a new key in Plane"]);
    stage.view("Agents");
    stage.open_plane();
    stage.wait_for("Paste the key here");
    hides(&stage, &["Plane does not accept this key"]);
    assert_eq!(typed_key(&stage), "");
    // Nor does undoing bring it back.
    stage.press(eframe::egui::Modifiers::COMMAND, Key::Z);
    assert_eq!(typed_key(&stage), "");
}

#[test]
fn a_locked_window_asks_for_the_pin_before_the_key_goes_out() {
    let mut state = state(&[]);
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = Stage::new(Some(state), SIZE);
    to_the_key(&mut stage);
    stage.write(board::KEY);
    stage.key(Key::Enter);
    let checks = |stage: &Stage| {
        let all = stage.seen();
        let is_check = |one: &&Request| matches!(one, Request::Plane(PlaneAsk::Check { .. }));
        all.iter().filter(is_check).count()
    };
    assert_eq!(checks(&stage), 0);
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("The key is that of");
    assert_eq!(checks(&stage), 1);
}

#[test]
fn disconnecting_says_what_stays() {
    let mut stage = stage(&["tasks"]);
    stage.open_plane();
    shows(&stage, &["The key is on", "Projects of this room"]);
    stage.reach("Look what the key opens");
    stage.wait_for("The key also opens projects that this room does not use");
    stage.reach("Disconnect: shop");
    shows(
        &stage,
        &[
            "The key is deleted on all your machines",
            "all tasks stay in Plane",
        ],
    );
    let mut all = stage.window.get_all_by_label("Disconnect");
    all.next_back().unwrap().click();
    drop(all);
    stage.wait_for("Plane is disconnected");
    let account = Some(AccountId("a1".into()));
    let ask = PlaneAsk::Disconnect { account };
    assert_eq!(last(&stage), Some(Request::Plane(ask)));
}

/// The last button with this name, which is the one of a question.
fn say(stage: &mut Stage, yes: &str) {
    let mut all = stage.window.get_all_by_label(yes);
    all.next_back().unwrap().click();
    drop(all);
    stage.settle();
}

#[test]
fn a_room_uses_another_account_after_a_question() {
    let mut stage = Stage::new(Some(state(&["tasks"])), TALL);
    stage.open_plane();
    stage.wait_for("plane.example.com/team, as murmur");
    shows(&stage, &["In this room", "No room on this machine uses it"]);
    stage.reach("Use in this room: team");
    shows(
        &stage,
        &["Use team in this room?", "Its agents lose their projects"],
    );
    say(&mut stage, "Use it");
    stage.wait_for("Use in this room: shop");
    let account = Some(AccountId("a2".into()));
    let ask = PlaneAsk::Use { account };
    assert_eq!(last(&stage), Some(Request::Plane(ask)));
}

#[test]
fn an_account_is_renamed_and_gets_a_new_key() {
    let mut stage = Stage::new(Some(state(&["tasks"])), TALL);
    stage.open_plane();
    stage.wait_for("Your accounts");
    stage.reach("Rename: shop");
    stage.ctrl(Key::A);
    stage.write("No Name");
    stage.key(Key::Enter);
    shows(&stage, &["Use small letters, digits and"]);
    stage.ctrl(Key::A);
    stage.write("work");
    stage.key(Key::Enter);
    stage.wait_for("Rename: work");
    stage.reach("New key: work");
    stage.write(board::KEY);
    stage.key(Key::Enter);
    stage.wait_for("The key is that of");
    say(&mut stage, "Connect");
    stage.wait_for("work has the new key, on all your machines");
    let Some(Request::Plane(PlaneAsk::Connect {
        account,
        own_account,
        ..
    })) = last(&stage)
    else {
        panic!("{:?}", last(&stage));
    };
    assert_eq!(account, Some(AccountId("a1".into())));
    assert!(own_account, "that was asked when it was connected");
}

#[test]
fn the_projects_of_a_room_are_chosen() {
    let mut stage = Stage::new(Some(state(&["tasks"])), TALL);
    stage.open_plane();
    stage.wait_for("Projects of this room");
    stage.reach("Choose the projects");
    stage.wait_for("only to read, agents cannot work there");
    // Those that agents work in stay.
    shows(&stage, &["an agent works in it"]);
    stage.reach("Save");
    let asked = stage.seen().into_iter().find_map(|one| match one {
        Request::Change(ChangeAsk::Ask {
            change: Change::Projects { projects },
            ..
        }) => Some(projects),
        _ => None,
    });
    let projects = asked.expect("nothing was asked");
    let keys: Vec<_> = projects.iter().map(|one| one.key.as_str()).collect();
    assert_eq!(keys, ["SHOP", "WEB"]);
}

/// The Human hears what is missing, and can do it from there.
#[test]
fn a_key_that_is_not_here_yet_can_be_typed() {
    let mut state = state(&["tasks"]);
    let plane = state.status.plane.as_mut().unwrap();
    plane.connection = None;
    plane.problem = Some(Failure {
        code: "plane.key_away".into(),
        message: "no machine that is on has the key".into(),
        why: "laptop has it, and is off".into(),
        fix: "start laptop, or type the key here once".into(),
    });
    let mut stage = Stage::new(Some(state), TALL);
    stage.open_plane();
    shows(&stage, &["The key is not here yet", "start laptop"]);
    stage.reach("Type the key here");
    stage.wait_for("Paste the key here");
}
