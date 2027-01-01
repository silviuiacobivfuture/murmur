//! The password and PIN that new rooms begin with: in the settings, and where a
//! room is created.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{DefaultsAsk, FirstPin, LoginInfo, Request, Secret};
use support::{
    State, data,
    look::{SIZE, enabled, hides, shows},
    people::shared,
    stage::Stage,
};

const LONG: &str = "a long password";

fn with_defaults() -> State {
    let mut state = shared();
    // Until 0.6.
    state.defaults.password = Some(LONG.into());
    (state.login.password, state.login.is_in) = (Some(LONG), true);
    state.status.login = Some(LoginInfo {
        has_password: true,
        logged_in: true,
        ..LoginInfo::default()
    });
    state.defaults.pin = Some("4711".into());
    state
}

fn asked(stage: &Stage) -> Vec<DefaultsAsk> {
    let asks = stage.seen().into_iter().filter_map(|one| match one {
        Request::Defaults(ask) => Some(ask),
        _ => None,
    });
    asks.filter(|ask| *ask != DefaultsAsk::Show).collect()
}

fn created(stage: &Stage) -> (Option<Secret>, FirstPin) {
    let found = stage.seen().into_iter().find_map(|one| match one {
        Request::CreateRoom { password, pin, .. } => Some((password, pin)),
        _ => None,
    });
    found.expect("no room was created")
}

#[test]
fn a_default_is_typed_twice_and_never_shown() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.setting("Agents");
    shows(&stage, &["Changing them changes no room that is there."]);
    hides(&stage, &["Set the default password"]);
    stage.reach("Set the default PIN");
    stage.write(LONG);
    stage.key(Key::Tab);
    stage.write("another one");
    shows(&stage, &["The two PINs differ"]);
    assert!(!enabled(&stage, "Set"));
    stage.ctrl(Key::A);
    stage.write(LONG);
    hides(&stage, &[LONG]);
    assert!(!stage.holds(LONG));
    stage.key(Key::Enter);
    stage.wait_for("The default PIN is set");
    let new = Some(Secret(LONG.into()));
    let current = None;
    assert_eq!(asked(&stage), [DefaultsAsk::Pin { new, current }]);
    stage.reach("Change the default PIN");
}

#[test]
fn removing_one_needs_the_one_until_now_and_says_if_it_is_wrong() {
    let mut stage = Stage::new(Some(with_defaults()), SIZE);
    stage.setting("Agents");
    shows(&stage, &["Remove the default password"]);
    hides(&stage, &["Change the default password"]);
    stage.reach("Remove the default PIN");
    stage.write("1234");
    stage.key(Key::Enter);
    stage.wait_for("that is not the one until now");
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("The default PIN is removed");
    let daemon = stage.daemon.as_ref().unwrap();
    assert_eq!(daemon.state.lock().unwrap().defaults.pin, None);
}

#[test]
fn a_new_room_takes_the_defaults_where_they_are_set() {
    let mut stage = Stage::new(Some(with_defaults()), SIZE);
    stage.view("Rooms");
    stage.reach("New room");
    stage.wait_for("It proves that it is you who decides, and not an agent.");
    hides(&stage, &["The same again", "New murmur password"]);
    stage.write("barn");
    stage.click("Create");
    assert_eq!(created(&stage), (None, FirstPin::Default));
}

#[test]
fn the_first_room_asks_for_a_password_and_may_have_a_pin() {
    let mut stage = Stage::new(Some(shared()), SIZE);
    stage.view("Rooms");
    stage.reach("New room");
    shows(
        &stage,
        &[
            "No default PIN is set. You can set one in the settings.",
            "Without one, nothing can pass without asking you.",
        ],
    );
    stage.write("barn");
    for name in ["New murmur password", "The same again"] {
        stage.reach(name);
        stage.write(LONG);
    }
    let mut new = centers(&stage, "New");
    let pin = new.pop().unwrap();
    stage.window.hover_at(pin);
    press(&mut stage, pin);
    for name in ["New PIN", "New PIN again"] {
        stage.reach(name);
        stage.write("4711");
    }
    assert!(enabled(&stage, "Create"));
    stage.click("Create");
    let expected = (
        Some(Secret(LONG.into())),
        FirstPin::New(Secret("4711".into())),
    );
    assert_eq!(created(&stage), expected);
}

/// Where the widgets with this name are, from the top.
fn centers(stage: &Stage, name: &str) -> Vec<eframe::egui::Pos2> {
    use egui_kittest::kittest::Queryable;
    let all = stage.window.get_all_by_label(name);
    let mut places: Vec<_> = all.map(|one| one.rect().center()).collect();
    places.sort_by(|one, other| one.y.total_cmp(&other.y));
    places
}

fn press(stage: &mut Stage, at: eframe::egui::Pos2) {
    for pressed in [true, false] {
        stage.window.event(eframe::egui::Event::PointerButton {
            pos: at,
            button: eframe::egui::PointerButton::Primary,
            pressed,
            modifiers: eframe::egui::Modifiers::NONE,
        });
        stage.window.step();
    }
    stage.settle();
}
