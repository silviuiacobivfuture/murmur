//! What a machine did by itself after an update, and the button for what waits there.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use murmur_proto::{
    ControlAsk, LocalAsk, Moved, MovedStep, Request, StepButton, StepState, UpdateStep,
};
use support::{State, data, stage::Stage};

const TALL: (f32, f32) = (1280.0, 4_000.0);

fn updated(steps: Vec<MovedStep>) -> State {
    let mut state = data::busy();
    let machine = &mut state.status.machines[0];
    machine.online = true;
    let facts = machine.facts.get_or_insert_default();
    facts.update = None;
    facts.moved = Some(Moved {
        version: "0.9.0".into(),
        before: Some("0.8.1".into()),
        steps,
    });
    state
}

fn step(step: UpdateStep, state: StepState, said: &str) -> MovedStep {
    MovedStep::new(step, state, said)
}

#[test]
fn a_part_that_failed_shows_in_the_list_and_has_a_button() {
    let plugin = step(UpdateStep::Plugin, StepState::Failed, "The plugin is old");
    let plugin = plugin.because("claude said no", "install Claude Code");
    let keys = step(UpdateStep::Keys, StepState::Done, "murmur has new keys");
    let mut stage = Stage::new(Some(updated(vec![keys, plugin])), TALL);
    stage.view("Machines");
    assert!(stage.shows("The plugin is old"));
    stage.machine("desk");
    assert!(stage.shows("Updated from 0.8.1 to 0.9.0") && stage.shows("murmur has new keys"));
    assert!(stage.shows("claude said no") && stage.shows("install Claude Code"));
    stage.reach("Try again: Claude Code plugin");
    let requests = stage.seen();
    let is_repair = |request: &Request| {
        matches!(request, Request::Control(ControlAsk::Do { change, .. })
            if **change == Request::Local(LocalAsk::Repair))
    };
    // Without the yes for this machine, it is asked for first.
    assert!(requests.iter().any(is_repair) || stage.shows("Change its settings"));
}

#[test]
fn old_claudes_are_started_again_one_by_one() {
    let mut claudes = step(UpdateStep::Claudes, StepState::Waits, "1 Claude is old");
    claudes.agents = vec!["api-refactor".parse().unwrap()];
    assert_eq!(claudes.button(), Some(StepButton::StartAgents));
    let mut stage = Stage::new(Some(updated(vec![claudes])), TALL);
    stage.machine("desk");
    stage.reach("Restart api-refactor");
    stage.click("Restart agent");
    let requests = stage.seen();
    let is_restart = |request: &Request| matches!(request, Request::RestartAgent { .. });
    assert!(requests.iter().any(is_restart), "{requests:?}");
}

#[test]
fn a_machine_that_was_just_installed_says_nothing() {
    let done = step(UpdateStep::Plugin, StepState::Done, "It has the new plugin");
    let mut state = updated(vec![done]);
    let facts = state.status.machines[0].facts.as_mut().unwrap();
    facts.moved.as_mut().unwrap().before = None;
    let mut stage = Stage::new(Some(state), TALL);
    stage.machine("desk");
    assert!(!stage.shows("After the update"));
}
