//! One yes for what the other machines may do on a machine.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::kittest::{By, Queryable};
use murmur_proto::{Area, ControlAsk, Request};
use support::{
    State, crowd, data,
    look::{enabled, hides, shows},
    stage::Stage,
};

const SIZE: (f32, f32) = (1120.0, 1_400.0);
const MENU: &str = "Allow other machines here";
const DONE: &str = "Your other machines can work on";

fn state(pin: Option<&str>) -> State {
    let mut state = data::busy();
    state.pin = pin.map(Into::into);
    state.status.pin_set = pin.is_some();
    state
}

fn opened(state: State, machine: &str) -> Stage {
    let mut stage = Stage::new(Some(state), SIZE);
    stage.machine(machine);
    stage.act(&format!("More for {machine}"), MENU);
    stage
}

/// The machine, the parts, whether every folder is open, and the password of each yes.
fn asked(stage: &Stage) -> Vec<(String, Vec<Area>, bool, Option<String>)> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Control(ControlAsk::Permit {
            machine,
            allowed: true,
            parts,
            folders,
            password,
        }) => {
            let any = folders.is_some_and(|folders| folders.any);
            Some((machine.to_string(), parts, any, password.map(|one| one.0)))
        }
        _ => None,
    })
    .collect()
}

/// What a part opens, which belongs to its box.
fn says(stage: &Stage, text: &str) -> bool {
    let said = By::new().predicate(|node| {
        let about = node.description();
        about.is_some_and(|about| about.contains(text))
    });
    stage.window.query_all(said).next().is_some()
}

/// The page below the sheet has some of the same words.
fn press(stage: &mut Stage, label: &str) {
    let last = stage.window.get_all_by_label(label).last();
    last.unwrap().click();
    stage.settle();
}

fn allow(stage: &mut Stage) {
    press(stage, "Allow");
}

fn password(stage: &mut Stage, text: &str) {
    stage.reach("Murmur password");
    stage.write(text);
}

#[test]
fn the_pin_comes_first_and_parts_can_be_left_out() {
    let mut stage = opened(state(Some("1234")), "desk");
    shows(&stage, &["Unlock"]);
    stage.write("1234");
    stage.key(Key::Enter);
    stage.wait_for("Allow your other machines to work on desk?");
    shows(&stage, &["Each use needs the PIN"]);
    assert!(says(&stage, "can open a terminal on desk"));
    stage.key(Key::Enter);
    assert!(asked(&stage).is_empty(), "Enter alone is never a yes");
    // The focus was on Cancel.
    hides(&stage, &["Allow your other machines"]);
    stage.act("More for desk", MENU);
    press(&mut stage, "Open a terminal");
    stage.click("In every folder");
    assert!(says(&stage, "Agents can start in every folder"));
    allow(&mut stage);
    stage.wait_for(DONE);
    let parts = vec![Area::Control, Area::Starts];
    assert_eq!(asked(&stage), [("desk".into(), parts, true, None)]);
}

#[test]
fn another_machine_wants_the_password_and_a_wrong_one_is_told() {
    let mut stage = opened(state(Some("1234")), "laptop");
    stage.write("1234");
    stage.key(Key::Enter);
    stage.wait_for("Another machine wants it");
    assert!(!enabled(&stage, "Allow"));
    password(&mut stage, "wrong");
    allow(&mut stage);
    stage.wait_for("that is not the password");
    password(&mut stage, "right");
    allow(&mut stage);
    stage.wait_for(DONE);
    hides(&stage, &["Allow your other machines"]);
    assert_eq!(asked(&stage).len(), 2);
}

#[test]
fn one_yes_is_enough_for_all_machines() {
    let mut stage = opened(state(Some("1234")), "desk");
    stage.write("1234");
    stage.key(Key::Enter);
    stage.wait_for("All of your machines");
    stage.click("All of your machines");
    password(&mut stage, "right");
    allow(&mut stage);
    stage.wait_for(DONE);
    let machines: Vec<_> = asked(&stage).into_iter().map(|one| one.0).collect();
    assert_eq!(machines, ["desk", "laptop", "build-box"]);
    hides(&stage, &["work on each other?"]);
}

#[test]
fn a_cancelled_pin_opens_nothing() {
    let mut stage = opened(state(Some("1234")), "desk");
    stage.key(Key::Escape);
    hides(
        &stage,
        &["Your own actions then work", "Allow your other machines"],
    );
    assert!(asked(&stage).is_empty());
}

#[test]
fn a_move_goes_out_by_itself_after_the_yes_it_needs() {
    let mut state = state(Some("1234"));
    crowd::rooms(&mut state.status, 5);
    let mut stage = Stage::new(Some(state), SIZE);
    stage.key(Key::M);
    let row = stage
        .window
        .get_all_by_label_contains("frontend@laptop")
        .last();
    row.unwrap().click();
    stage.settle();
    let row = stage.window.get_all_by_role_and_label(Role::Button, "shop");
    row.last().unwrap().click();
    stage.settle();
    shows(&stage, &["to shop?"]);
    stage.click("Move");
    stage.wait_for("Continue");
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| {
        state.refuse = Some(data::failure(
            "control.not_allowed",
            "laptop does not allow it",
            "nobody said yes there",
            "allow it",
        ));
    });
    stage.write("1234");
    stage.key(Key::Enter);
    stage.wait_for("Allow it");
    let moves = |stage: &Stage| {
        let is_move = |one: &Request| matches!(one, Request::Control(ControlAsk::Do { change, .. }) if crowd::is_move(change));
        stage.seen().iter().filter(|one| is_move(one)).count()
    };
    let before = moves(&stage);
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.refuse = None);
    stage.click("Allow it");
    stage.wait_for("Allow your other machines to work on laptop?");
    password(&mut stage, "right");
    allow(&mut stage);
    // Nobody presses Move again.
    stage.wait_for("is in shop now");
    let yes = Some("right".into());
    assert_eq!(
        asked(&stage),
        [("laptop".into(), vec![Area::Control], false, yes)]
    );
    assert_eq!(moves(&stage), before + 1);
    hides(&stage, &["Allow your other machines", "to shop?"]);
}
