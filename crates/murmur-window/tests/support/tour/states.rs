//! What the daemon has on each screen: much, nothing, and what goes wrong.

use murmur_proto::{Lack, ShareLevel, StartStep};

use super::super::{
    State, board, cards, chat, data, guided, managed, own, people, routing, settings, shares,
    starts, talks, work,
};

fn play(state: &mut State, scenes: &[&str]) {
    for scene in scenes {
        let is_known = board::play(scene, &mut state.status)
            || starts::play(scene, &mut state.starting, &mut state.status);
        assert!(is_known, "{scene}");
    }
}

/// Two rooms with everything that a working one has.
pub fn full() -> State {
    let mut state = people::shared();
    play(&mut state, &["tasks", "versions", "afar", "subagents"]);
    managed::managed(&mut state.status);
    settings::own_only(&mut state.status);
    own::calm(&mut state.status);
    state.status.dialogs = vec![cards::question()];
    state.status.settings.lacks = vec![Lack::Lead];
    state.status.settings.agents[1].counts = false;
    state.status.net = Some(data::label("home"));
    state.defaults.password = Some("a long password".into());
    state.work = work::sample();
    state.rounds = 1;
    state
}

/// The way of work of a project, with goals and checks.
pub fn way() -> State {
    let mut state = data::busy();
    play(&mut state, &["way"]);
    state
}

/// An agent wants something changed.
pub fn changing() -> State {
    let mut state = people::shared();
    managed::managed(&mut state.status);
    settings::own_only(&mut state.status);
    state
}

/// Nobody has joined yet.
pub fn empty() -> State {
    data::empty()
}

pub fn no_room() -> State {
    let mut state = data::empty();
    state.status.room = None;
    state
}

/// A new room, in which something is left to do.
pub fn new_room() -> State {
    let mut state = data::busy();
    assert!(guided::play("agents", &mut state.status));
    state
}

/// As much as possible is wrong, and everything is called more than fits.
pub fn failing() -> State {
    let mut state = full();
    play(&mut state, &["plane-broken", "versions-failed", "stopped"]);
    state.status.pin_set = false;
    for room in &mut state.status.rooms {
        room.pin_set = Some(false);
    }
    let in_a_day = data::now() + 24 * 60 * data::MINUTE;
    own::worries(&mut state.status, in_a_day);
    let long = "A title that somebody made far too long, to see whether the layout holds";
    let machine = &mut state.status.machines[1];
    machine.name = data::label(&format!("{}-x", "long-machine-name".repeat(3)));
    for agent in &mut machine.agents {
        agent.title = long.into();
        agent.activity = "Doing many things at the same time. ".repeat(8);
        agent.folder = format!("/home/dev/{}", "a-long-folder/".repeat(8));
    }
    state.starting.missing = Some(starts::no_claude());
    state.refuse = Some(data::failure(
        "peer.unreachable",
        "build-box cannot be reached",
        "it has not answered for 200 minutes, and its last known address no longer responds",
        "check that it is running and connected to the tailnet, then run `murmur doctor`",
    ));
    state
}

/// An agent that should start, and did not.
pub fn starting() -> State {
    let mut state = full();
    let mut info = starts::info("s1", "shop", StartStep::Opened);
    info.failure = Some(starts::not_signed_in());
    starts::put(&mut state.status, "desk", info);
    state
}

/// With a PIN, which is asked for.
pub fn locked() -> State {
    let mut state = full();
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    state.work.refuse = Some(work::refusal("control.locked", "this needs your PIN"));
    state
}

pub fn talk() -> State {
    let mut state = chat::chat();
    state.history.extend(talks::talks());
    state
}

pub fn unanswered() -> State {
    let mut state = people::shared();
    state.routing.found = routing::helpless();
    state
}

/// Claude asks several questions, and waits for a yes.
pub fn asked() -> State {
    let mut state = full();
    let asked = vec![cards::questions(), cards::permission(9, "ls", false)];
    state.status.dialogs = asked;
    state
}

/// Another person gave full access to their agents.
pub fn borrowed() -> State {
    shares::guest(ShareLevel::Full)
}

pub fn only_viewed() -> State {
    shares::guest(ShareLevel::View)
}
