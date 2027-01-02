//! Whether new agents get a terminal window.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use murmur_proto::{DefaultsAsk, Request, StartWindows};
use support::{State, data, stage::Stage};

fn unlocked(mut state: State) -> State {
    state.pin = Some(support::starts::PIN.into());
    state.status.pin_set = true;
    state
}

fn stage(state: State) -> Stage {
    let mut stage = Stage::new(Some(unlocked(state)), (1280.0, 2_000.0));
    stage.view("Agents");
    stage
}

fn windows(stage: &Stage) -> Vec<(Option<bool>, bool)> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Defaults(DefaultsAsk::Windows { shown, everywhere }) => Some((shown, everywhere)),
        _ => None,
    })
    .collect()
}

#[test]
fn the_settings_say_if_new_agents_get_a_window() {
    let mut stage = stage(data::busy());
    stage.setting("Agents");
    assert!(stage.shows("On desk, a window opens. You can watch the agent and type to it."));
    stage.reach("Show a terminal window for new agents");
    stage.settle();
    assert_eq!(windows(&stage), [(Some(false), true)]);
}

#[test]
fn what_cannot_be_done_on_a_machine_stands_at_the_choice() {
    let mut state = data::busy();
    state.status.start_windows = StartWindows {
        all: false,
        own: Some(true),
        no_window: true,
        ..StartWindows::default()
    };
    let mut stage = stage(state);
    stage.setting("Agents");
    assert!(stage.shows("desk has a choice of its own. You change it on its page."));
    assert!(stage.shows("No window can open on desk now."));
}

#[test]
fn one_machine_can_differ() {
    let mut stage = Stage::new(Some(data::busy()), (1280.0, 4_000.0));
    stage.machine("desk");
    stage.wait_for("Show a terminal window for new agents");
    assert!(stage.shows("As all: on"));
}
