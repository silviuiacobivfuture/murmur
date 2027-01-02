//! The search over everything, in this room and in the others, with what was decided.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers, accesskit::Role};
use egui_kittest::kittest::{NodeT, Queryable};
use murmur_proto::{FindAsk, PastKind, Request};
use support::{
    State, board, data,
    look::{SIZE, choose, hides, shows},
    people,
    stage::Stage,
};

fn state() -> State {
    let mut state = data::busy();
    assert!(board::play("way", &mut state.status));
    state
}

/// What was looked for.
fn finds(stage: &Stage) -> Vec<FindAsk> {
    let all = stage
        .seen()
        .into_iter()
        .filter_map(|request| match request {
            Request::Find(ask) => Some(ask),
            _ => None,
        });
    all.collect()
}

#[test]
fn words_are_looked_for_from_the_palette_and_lead_to_the_message() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.ctrl(Key::K);
    stage.write("settings page");
    stage.click_on("Look for “settings page”");
    stage.wait_for("Messages and texts (");
    let asked = finds(&stage);
    let words = |ask: &FindAsk| matches!(ask, FindAsk::Words { text, before: None, .. } if text == "settings page");
    assert!(asked.len() == 1 && words(&asked[0]), "{asked:?}");
    stage.click_on("The changelog for 0.9.2");
    hides(&stage, &["Messages and texts ("]);
    shows(&stage, &["Release builds"]);
}

#[test]
fn nothing_found_says_so_and_one_letter_asks_for_nothing() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.press(Modifiers::ALT, Key::F);
    stage.write("z");
    stage.wait_for("Type at least two letters");
    std::thread::sleep(std::time::Duration::from_millis(300));
    stage.settle();
    assert_eq!(finds(&stage), []);
    stage.write("zzz");
    stage.wait_for("Nothing was found");
}

#[test]
fn all_rooms_are_looked_at_and_one_press_opens_the_other() {
    let state = || {
        let mut state = people::shared();
        assert!(board::play("way", &mut state.status));
        // The same was said there.
        state.elsewhere[0].1.history = state.history.clone();
        state
    };
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.press(Modifiers::ALT, Key::F);
    stage.click("All rooms");
    shows(&stage, &["This looks in all of your rooms"]);
    stage.reach("Words in messages");
    stage.write("settings page");
    stage.wait_for("In your other rooms");
    let status = &state().status;
    let other = status.rooms.iter().find(|room| !room.is_shown);
    let other = other.expect("another room").name.to_string();
    stage.press_line(&format!("{other}, "));
    // The words go along, and are looked for there.
    stage.wait_for("Messages and texts (");
    assert!(stage.holds("settings page"));
}

#[test]
fn what_was_decided_is_listed_and_filtered() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.ctrl(Key::K);
    stage.write("what was decided");
    stage.key(Key::Enter);
    stage.wait_for("allowed a message from");
    choose(&mut stage, "Show: All", "Tasks");
    stage.wait_for("Show: Tasks");
    let kinds = finds(&stage).into_iter().map(|ask| match ask {
        FindAsk::Past { kind, .. } => kind,
        other => panic!("{other:?}"),
    });
    assert_eq!(kinds.collect::<Vec<_>>(), [None, Some(PastKind::Task)]);
}

#[test]
fn who_did_what_opens_from_the_tasks_and_shows_one_agent() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.view("Tasks");
    stage.click("Who did what");
    stage.wait_for("Show: Tasks");
    stage.wait_for("to review");
    let machine = {
        let daemon = stage.daemon.as_ref().unwrap();
        let state = daemon.state.lock().unwrap();
        let machine = &state.status.machines[0];
        format!("{}@{}", machine.agents[0].name, machine.name)
    };
    choose(&mut stage, "By: Everybody", &machine);
    stage.wait_for(&format!("By: {machine}"));
    let asked = finds(&stage).into_iter().map(|ask| match ask {
        FindAsk::Past { kind, agent, .. } => (kind, agent.map(|agent| agent.to_string())),
        other => panic!("{other:?}"),
    });
    let tasks = Some(PastKind::Task);
    assert_eq!(
        asked.collect::<Vec<_>>(),
        [(tasks, None), (tasks, Some(machine))]
    );
}

#[test]
fn the_checks_are_reached_from_the_settings_and_from_the_room() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.setting("Tasks");
    stage.reach("Change the checks of WEB");
    shows(&stage, &["How much murmur checks", "Light, chosen"]);
    let tabs = stage.window.query_all_by_role(Role::Button);
    assert!(tabs.count() > 0);
}

#[test]
fn help_leads_to_the_guide_for_the_open_view() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.view("Tasks");
    stage.key(Key::F1);
    shows(
        &stage,
        &["Tasks, goals and checks, about this view", "Plane"],
    );
    let first = stage.window.query_all_by_label_contains("about this view");
    for one in first {
        assert!(!one.accesskit_node().is_disabled());
    }
}
