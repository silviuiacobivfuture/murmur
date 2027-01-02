//! The list of what a new room still needs. It comes from the state of the room, and
//! each button leads to what is there for it anyway.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_core::Policy;
use murmur_proto::{ArrangeAsk, ChangeAsk, Guide, GuideMark, NamedChange, Request, Step};
use support::{
    State, data, guided,
    look::{SIZE, hides, shows, wait_until_steady},
    stage::Stage,
};

const TALL: (f32, f32) = (1_000.0, 3_000.0);

fn state(stage: &str) -> State {
    let mut state = data::empty();
    assert!(guided::play(stage, &mut state.status));
    state
}

fn opened(stage: &str) -> Stage {
    let mut stage = Stage::new(Some(state(stage)), TALL);
    stage.view("Settings");
    stage.click("Open the list");
    stage
}

fn change(stage: &Stage, change: impl FnOnce(&mut State)) {
    stage.daemon.as_ref().unwrap().change(change);
}

fn last(stage: &Stage) -> (bool, Vec<Step>) {
    let seen = stage.seen();
    let asked = seen.into_iter().rev().find_map(|request| match request {
        Request::Arrange(ArrangeAsk::SetGuide { hidden, skipped }) => Some((hidden, skipped)),
        _ => None,
    });
    asked.expect("nothing was asked")
}

#[test]
fn home_leads_from_step_to_step_as_the_room_changes() {
    let mut stage = Stage::new(Some(state("empty")), TALL);
    stage.wait_for("Set up your room");
    shows(&stage, &["1 of 6 done", "Only desk is in the room."]);
    hides(
        &stage,
        &[
            "Nothing waits for you",
            "is not ready",
            "No agent has joined yet",
        ],
    );
    for (name, done) in [
        ("machines", "2 of 6 done"),
        ("agents", "3 of 6 done"),
        ("talk", "5 of 6 done"),
    ] {
        change(&stage, |state| {
            assert!(guided::play(name, &mut state.status))
        });
        stage.wait_for(done);
    }
    // At most one quiet line once the room works.
    change(&stage, |state| {
        assert!(guided::play("works", &mut state.status))
    });
    stage.wait_for("Nothing waits for you");
    hides(&stage, &["Set up your room"]);
}

#[test]
fn skipping_goes_on_and_can_be_taken_back() {
    let mut stage = Stage::new(Some(state("empty")), TALL);
    stage.wait_for("Set up your room");
    stage.click("Skip: Your other machines");
    stage.wait_for("No agent is in the room.");
    assert_eq!(last(&stage), (false, vec![Step::Machines]));
    stage.click("Show all steps");
    stage.click("Do not skip: Your other machines");
    wait_until_steady(&mut stage);
    assert_eq!(last(&stage), (false, vec![]));
}

#[test]
fn it_can_be_hidden_and_is_found_again() {
    let mut stage = Stage::new(Some(state("empty")), TALL);
    stage.wait_for("Set up your room");
    stage.click("Hide");
    stage.wait_for("Nothing waits for you");
    // What the room lacks is said again, as the list no longer says it.
    shows(&stage, &["is not ready"]);
    stage.view("Settings");
    stage.click("Open the list");
    stage.click("Show this list in the Inbox");
    wait_until_steady(&mut stage);
    assert_eq!(last(&stage), (false, vec![]));
    stage.key(Key::Escape);
    stage.view("Inbox");
    shows(&stage, &["Set up your room"]);
}

#[test]
fn the_whole_list_has_every_word() {
    for name in guided::STAGES {
        let guide = Guide::of(&state(name).status).unwrap();
        let stage = opened(name);
        for step in &guide.steps {
            shows(&stage, &[step.title, &step.state]);
            if step.mark != GuideMark::Done {
                shows(&stage, &[step.why]);
            }
            for line in &step.lines {
                shows(&stage, &[&line.text]);
            }
            if let Some(action) = step.action {
                shows(&stage, &[action]);
            }
        }
    }
}

#[test]
fn its_buttons_open_what_is_there_for_it() {
    let mut stage = Stage::new(Some(state("machines")), TALL);
    stage.wait_for("Set up your room");
    stage.click("Add a running Claude");
    stage.wait_for("Add agents to the room");

    let mut stage = opened("empty");
    stage.click("Copy for Linux or macOS");
    let copied = stage.wishes.lock().unwrap().copied.clone();
    assert!(format!("{copied:?}").contains("install.sh"), "{copied:?}");
    stage.click("Use Auto");
    wait_until_steady(&mut stage);
    let asked = stage.seen().into_iter().any(|request| {
        matches!(
            request,
            Request::Change(ChangeAsk::Preview {
                change: NamedChange::Approval {
                    policy: Some(Policy::Auto),
                    ..
                }
            })
        )
    });
    assert!(asked, "{:?}", stage.seen());
}

#[test]
fn an_older_murmur_shows_no_list() {
    let mut state = state("empty");
    state.status.guide = None;
    let mut stage = Stage::new(Some(state), SIZE);
    stage.wait_for("Nothing waits for you");
    hides(&stage, &["Set up your room"]);
}
