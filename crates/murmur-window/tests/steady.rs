//! What does not move: a page while its first values arrive, and the keys after a dialog.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Rect};
use egui_kittest::kittest::{NodeT, Queryable};
use support::{data, stage::Stage, tour};

/// High enough for the whole page.
const HIGH: f32 = 7_000.0;

fn place(stage: &Stage, name: &str) -> Rect {
    let mut all = stage.window.query_all_by_label_contains(name);
    all.next().unwrap_or_else(|| panic!("{name}")).rect()
}

fn frames(stage: &mut Stage, count: usize) {
    for _ in 0..count {
        stage.window.step();
    }
}

/// The daemon answers nothing while its state is taken.
#[test]
fn the_first_values_of_a_machine_move_nothing() {
    for width in [360.0, 760.0, 1280.0] {
        let mut state = data::busy();
        for machine in &mut state.status.machines {
            machine.online = true;
        }
        let mut stage = Stage::new(Some(state), (width, HIGH));
        stage.view("Rooms");
        stage.wait_for("Machine desk");
        let state = stage.daemon.as_ref().unwrap().state.clone();
        let held = state.lock().unwrap();
        stage.window.get_by_label("Machine desk").click();
        frames(&mut stage, 20);
        let parts = ["Open API refactor", "Largest programs", "Move an agent of"];
        let before = parts.map(|one| place(&stage, one).top());
        drop(held);
        stage.wait_for("Check and repair");
        stage.settle();
        let after = parts.map(|one| place(&stage, one).top());
        for ((part, before), after) in parts.iter().zip(before).zip(after) {
            assert!(
                (before - after).abs() < 1.0,
                "{part} moved from {before} to {after} at {width}"
            );
        }
    }
}

#[test]
fn no_row_of_the_machines_moves_when_their_values_arrive() {
    let mut stage = Stage::new(Some(data::busy()), (1280.0, 800.0));
    let state = stage.daemon.as_ref().unwrap().state.clone();
    let held = state.lock().unwrap();
    let mut links = stage.window.get_all_by_label("Machines");
    links.next().unwrap().click();
    drop(links);
    frames(&mut stage, 20);
    let parts = ["Open desk, ", "Open laptop, ", "Open build-box, "];
    let before = parts.map(|one| place(&stage, one));
    drop(held);
    stage.wait_for("CPU");
    stage.settle();
    assert_eq!(before, parts.map(|one| place(&stage, one)));
}

/// Each button that opens a dialog has the focus again once that is closed.
#[test]
fn a_dialog_gives_the_focus_back() {
    let all = [
        ("Access", "Open the page on a phone"),
        ("Agents", "Set the default PIN"),
        ("Rooms", "New room"),
        ("Inbox", "New message"),
    ];
    for (view, name) in all {
        let mut stage = Stage::new(Some(tour::full()), (1280.0, 800.0));
        match view {
            "Access" | "Agents" => stage.setting(view),
            _ => stage.view(view),
        }
        let has_focus = |stage: &Stage| {
            let mut all = stage.window.get_all_by_label(name);
            all.any(|node| node.accesskit_node().is_focused())
        };
        stage.window.get_all_by_label(name).next().unwrap().focus();
        stage.settle();
        stage.key(Key::Enter);
        assert!(!has_focus(&stage), "{name} opens nothing");
        stage.key(Key::Escape);
        assert!(has_focus(&stage), "{name} in {view}");
    }
}
