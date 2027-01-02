//! What two agents write to each other, and what an agent does, in the chat of each.
// The stand-in for the daemon is a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{Actor, Delivery, Event, Item};
use support::{
    State, cards,
    data::{self, Letter, MINUTE, letter},
    reading::with,
    stage::Stage,
    work::{Line, said, used},
};

const HERE: &str = "api-refactor@desk";
const THERE: &str = "frontend@laptop";
const TALL: (f32, f32) = (1120.0, 2_400.0);
const PHONE: (f32, f32) = (360.0, 2_400.0);

/// One that the agent at `here` wrote to the other, or got from it.
fn between(n: u64, minutes: u64, is_sent: bool, text: &str, state: Delivery) -> Item {
    let (from, on, to) = match is_sent {
        true => ("api-refactor", "desk", THERE),
        false => ("frontend", "laptop", HERE),
    };
    let written = Letter {
        from: Some(from),
        on,
        to,
        group: None,
        text,
        state,
    };
    letter(n, minutes * MINUTE, &written)
}

fn open(state: State, who: &str, size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(state), size);
    stage.ctrl(Key::N);
    stage.write(who);
    stage.key(Key::Enter);
    stage.settle();
    stage
}

fn room(lines: Vec<Line>, mut history: Vec<Item>) -> State {
    let mut state = with(lines);
    // The newest is the first.
    history.sort_by_key(|item| std::cmp::Reverse(item.timestamp));
    state.history = history;
    state
}

#[test]
fn a_message_between_agents_says_its_way_and_leads_to_the_other_chat() {
    let history = vec![
        between(
            701,
            9,
            true,
            "Which port does the page use?",
            Delivery::Delivered,
        ),
        between(
            702,
            8,
            false,
            "Port 8080, and only on this machine.",
            Delivery::Delivered,
        ),
    ];
    for size in [TALL, PHONE] {
        let mut stage = open(room(Vec::new(), history.clone()), HERE, size);
        assert!(stage.shows("To another agent"));
        assert!(stage.shows("From another agent"));
        assert!(stage.shows("Which port does the page use?"));
        assert!(stage.shows("Port 8080, and only on this machine."));
        stage.press_line("See it in the chat of");
        stage.settle();
        // There the same two stand the other way round.
        assert!(stage.shows("Which port does the page use?"));
        assert!(stage.shows("From another agent"));
    }
}

#[test]
fn a_long_exchange_is_one_line_that_never_hides_what_waits() {
    let text = |n: u64| format!("Word number {n}.");
    let mut history: Vec<_> = (1..=8)
        .map(|n| between(700 + n, 60 - n, n % 2 == 0, &text(n), Delivery::Delivered))
        .collect();
    let waiting = between(
        720,
        20,
        false,
        "May I change the port?",
        Delivery::AwaitingApproval,
    );
    history.push(waiting.clone());
    let mut state = room(Vec::new(), history);
    state.status.approvals = vec![waiting];
    let mut stage = open(state, HERE, TALL);
    assert!(stage.shows("6 earlier messages with"));
    assert!(!stage.shows("Word number 6."));
    assert!(stage.shows("Word number 7.") && stage.shows("Word number 8."));
    assert!(stage.shows("May I change the port?"));
    stage.press_line("6 earlier messages with");
    assert!(stage.shows("Word number 1."));
    stage.press_line("6 earlier messages with");
    assert!(!stage.shows("Word number 1."));
}

fn steps() -> Vec<Line> {
    let mut lines = Vec::new();
    for name in ["a", "b"] {
        let input = format!("file_path: src/{name}.rs");
        lines.extend(used(name, "Read", &input, "fine"));
    }
    let edit = "file_path: src/routes.rs\nnew_string:\none\ntwo\nold_string: one";
    lines.extend(used("edit", "Edit", edit, "Updated"));
    let mut bad = used("bad", "Bash", "command: cargo clippy", "bad");
    bad[1].failed = true;
    lines.extend(bad);
    lines.push(said(Actor::Agent, "", "I look at the tests now."));
    let [running, _] = used("last", "Bash", "command: cargo test", "");
    lines.push(running);
    lines
}

#[test]
fn the_steps_of_the_agent_stand_in_its_chat() {
    let history = vec![between(
        701,
        9,
        false,
        "Please test it.",
        Delivery::Delivered,
    )];
    let mut stage = open(room(steps(), history), HERE, TALL);
    assert!(stage.shows("Read 2 files, done"));
    assert!(stage.shows("Changed src/routes.rs, +1 −0, done"));
    assert!(stage.shows("Ran cargo clippy, Failed"));
    assert!(stage.shows("I look at the tests now."));
    assert!(!stage.shows("What changed"));
    stage.press_line("Changed src/routes.rs");
    assert!(stage.shows("What changed") && stage.shows("Input for Edit"));
    stage.press_line("Read 2 files");
    assert!(stage.shows("Read src/a.rs, done"));
}

#[test]
fn a_step_that_waits_for_the_human_says_so() {
    let mut state = room(
        steps(),
        vec![between(701, 9, false, "Go.", Delivery::Delivered)],
    );
    let mut asks = cards::permission(504, "cargo test", false);
    (asks.id.author, asks.machine) = (data::DESK, "desk".parse().unwrap());
    if let Event::Dialog(dialog) = &mut asks.event {
        dialog.from = data::label("api-refactor");
    }
    state.status.dialogs = vec![asks];
    let stage = open(state, HERE, TALL);
    assert!(stage.shows("Ran cargo test, waits for your yes"));
}

#[test]
fn what_cannot_be_seen_is_said_in_its_place() {
    let history = vec![between(701, 9, false, "Go.", Delivery::Delivered)];
    let mut state = room(steps(), history);
    let code = "work.outdated";
    state.work.refuse = Some(data::failure(code, "too old", "it is 0.5", "update it"));
    let mut stage = open(state, HERE, TALL);
    assert!(stage.shows("is too old for this"));
    stage.press_line("See what helps");
    assert!(stage.shows("Try again"));
}
