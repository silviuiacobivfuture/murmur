//! When agents write and test, and the time of a task and of a project, in the window.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use murmur_proto::{PaceSet, Request, TaskAsk, WorkPhase};
use support::{
    board, data,
    look::{SIZE, shows},
    stage::Stage,
};

const PHONE: (f32, f32) = (390.0, 6_000.0);

fn checks(size: (f32, f32)) -> Stage {
    let mut state = data::busy();
    assert!(board::play("way", &mut state.status));
    let mut stage = Stage::new(Some(state), size);
    stage.view("Tasks");
    stage.click(if size.0 < 700.0 { "SHOP" } else { "Shop" });
    stage.wait_for("The way of a task");
    stage.settle();
    stage
}

fn sets(stage: &Stage) -> Vec<(Option<String>, PaceSet)> {
    let all = stage.seen().into_iter();
    let sets = all.filter_map(|request| match request {
        Request::Task(TaskAsk::Pace { project, set }) => set.map(|set| (project, set)),
        _ => None,
    });
    sets.collect()
}

#[test]
fn the_phase_is_changed_at_once_and_the_load_is_shown() {
    let mut stage = checks(SIZE);
    stage.wait_for("Phase: Write");
    stage.click("Checks");
    stage.wait_for("percent busy in the last minute");
    assert_eq!(sets(&stage), []);
    stage.reach("Phase Test. ");
    let set = PaceSet {
        phase: Some(WorkPhase::Test),
        ..PaceSet::default()
    };
    assert_eq!(sets(&stage), [(Some("SHOP".into()), set)]);
    stage.wait_for("Test, now");
    stage.reach("Phases");
    let off = PaceSet {
        on: Some(false),
        ..PaceSet::default()
    };
    assert_eq!(sets(&stage)[1..], [(Some("SHOP".into()), off)]);
}

#[test]
fn the_largest_loss_is_said_in_plain_words() {
    for size in [SIZE, PHONE] {
        let mut stage = checks(size);
        stage.wait_for("Where the time went");
        shows(&stage, &["The largest loss", "Tasks waited 5 h for you."]);
    }
}
