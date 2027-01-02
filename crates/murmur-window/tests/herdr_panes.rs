//! What the panes of the layout herdr show and do: work, messages, cards, and
//! what an agent asks. How they are arranged is in `herdr.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use murmur_proto::{DialogReply, Request, Role, WorkAsk};
use support::{
    Fake, State, cards, data,
    herdr::{LARGE, many, open, opened, state},
    inbox,
    look::wait_until_steady,
    reading::asked,
    stage::Stage,
    work,
};

fn sends(stage: &Stage) -> Vec<(String, String)> {
    let all = stage.seen().into_iter();
    all.filter_map(|request| match request {
        Request::Send { to, text, .. } => Some((to.to_string(), text)),
        _ => None,
    })
    .collect()
}

/// Nothing waits, and one agent asks to run something.
fn asking() -> State {
    let mut state = cards::with(vec![cards::permission(503, "rm -r build", false)]);
    state.work = work::sample();
    state
}

#[test]
fn typing_writes_to_the_agent_and_runs_nothing() {
    let mut stage = opened(state());
    assert!(stage.shows("31 codes"), "the end of its work");
    stage.write("rm -rf / && ls");
    stage.press(Modifiers::SHIFT, Key::Enter);
    stage.write("second line");
    assert!(sends(&stage).is_empty());
    stage.key(Key::Enter);
    let text = "rm -rf / && ls\nsecond line".to_owned();
    assert_eq!(sends(&stage), [("reviewer@desk".to_owned(), text)]);
    assert!(!stage.holds("second line"));

    // A draft belongs to the agent, in every layout.
    stage.write("For later");
    assert!(stage.shows("Let agents work together on this without asking me"));
    stage.after(Key::V);
    stage.key(Key::Enter);
    stage.write("For frontend");
    stage.after(Key::H);
    assert!(stage.holds("For later") && stage.holds("For frontend"));
    stage.after(Key::E);
    assert_eq!(stage.panes(), ["Work: Code reviewer, has the focus"]);
    assert!(stage.holds("For later"));
    assert_eq!(sends(&stage).len(), 1);
}

#[test]
fn escape_leaves_the_field_first_and_then_closes_the_window() {
    let mut stage = opened(state());
    let is_closed = |stage: &Stage| stage.wishes.lock().unwrap().close;
    stage.write("a");
    stage.key(Key::Backspace);
    stage.key(Key::Escape);
    assert!(!is_closed(&stage));
    // Now the keys move the work, and nothing is typed.
    stage.key(Key::Home);
    assert!(!stage.shows("31 codes"));
    stage.write("b");
    assert!(!stage.holds("b"));
    stage.key(Key::End);
    assert!(stage.shows("31 codes"));
    stage.after(Key::Questionmark);
    assert!(stage.shows("keybinds"));
    stage.key(Key::Escape);
    assert!(!stage.shows("keybinds") && !is_closed(&stage));
    stage.key(Key::Escape);
    stage.key(Key::Escape);
    assert!(is_closed(&stage));
}

#[test]
fn copy_mode_scrolls_with_the_keys() {
    let mut stage = opened(state());
    stage.after(Key::OpenBracket);
    assert!(stage.shows("COPY"));
    for (modifiers, up, down) in [
        (Modifiers::NONE, Key::K, Key::J),
        (Modifiers::NONE, Key::PageUp, Key::PageDown),
        (Modifiers::CTRL, Key::U, Key::D),
    ] {
        for _ in 0..12 {
            stage.press(modifiers, up);
        }
        assert!(!stage.shows("31 codes"), "{up:?}");
        for _ in 0..12 {
            stage.press(modifiers, down);
        }
        assert!(stage.shows("31 codes"), "{down:?}");
    }
    stage.key(Key::G);
    assert!(!stage.shows("31 codes"));
    stage.press(Modifiers::SHIFT, Key::G);
    assert!(stage.shows("31 codes"));
    stage.key(Key::Q);
    assert!(!stage.shows("COPY"));
}

#[test]
fn what_an_agent_asks_is_in_its_pane_and_no_key_allows_it() {
    let mut stage = opened(asking());
    assert_eq!(stage.panes(), ["Frontend: settings page, has the focus"]);
    assert!(
        stage.shows("rm -r build")
            && stage.shows("Frontend: settings page on laptop waits for you")
    );
    stage.key(Key::Escape);
    for key in [Key::D, Key::Y, Key::Num1] {
        stage.key(key);
        stage.after(key);
    }
    let is_answer = |r: &Request| matches!(r, Request::AnswerDialog { .. });
    assert!(!stage.seen().iter().any(is_answer));

    // Right after something moved, a press is meant for what was there.
    stage.press(Modifiers::CTRL, Key::B);
    stage.window.key_press_modifiers(Modifiers::NONE, Key::V);
    stage.window.step();
    stage.window.step();
    stage.click("Allow once");
    assert!(!stage.seen().iter().any(is_answer), "too early");
    wait_until_steady(&mut stage);
    // In two panes of one agent the cards are only in the first.
    stage.click("Frontend: settings page, frontend@laptop, blocked");
    assert_eq!(stage.panes().len(), 2);
    assert_eq!(stage.count("rm -r build"), 1);
    wait_until_steady(&mut stage);
    stage.click("Allow once");
    let allowed = DialogReply::Allow(true);
    // Other requests may follow, such as for more of the work.
    let seen = stage.seen().into_iter();
    let answers: Vec<_> = seen.filter(is_answer).collect();
    assert!(
        matches!(&answers[..], [Request::AnswerDialog { reply, .. }] if *reply == allowed),
        "{answers:?}"
    );
    stage.settle();
    assert!(!stage.shows("Frontend: settings page waits for you") || stage.shows("Allowed"));
}

#[test]
fn what_belongs_to_no_pane_has_a_bar_and_a_takeover_only_that() {
    let mut state = asking();
    state.status.role_requests = vec![cards::takeover(Role::Main)];
    let mut stage = opened(state);
    assert!(stage.shows("Make laptop the main machine?"));
    assert!(!stage.shows("Accept for desk"), "only a bar");
    // It is looked at where all of murmur is.
    stage.click("Answer");
    assert!(stage.shows("Accept for desk"));
}

#[test]
fn an_answer_makes_an_agent_done_until_its_pane_is_seen() {
    let mut state = state();
    state.status.approvals.clear();
    let answers = ["reviewer", "api-refactor"].map(|who| inbox::answer(995, who, 1, "All fine."));
    state.history.insert(0, answers[1].clone());
    let mut stage = opened(state);
    // Who has an answer matters more than who works.
    assert_eq!(stage.panes(), ["API refactor, has the focus"]);
    let read = |stage: &Stage| {
        let state = &stage.daemon.as_ref().unwrap().state;
        state.lock().unwrap().read.len()
    };
    assert_eq!(read(&stage), 1);
    assert!(stage.shows("API refactor, api-refactor@desk, working"));

    let mut other = answers[0].clone();
    other.id.sequence += 1;
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.history.insert(0, other));
    stage.wait_for("Code reviewer, reviewer@desk, done");
    assert_eq!(read(&stage), 1);
    stage.click_on("Code reviewer, reviewer@desk, done");
    stage.wait_for("Code reviewer, reviewer@desk, idle");
    assert_eq!(read(&stage), 2);
}

#[test]
fn the_work_of_others_is_as_private_as_in_the_other_layout() {
    let mut stage = opened(state());
    stage.after(Key::V);
    stage.key(Key::Enter);
    assert!(stage.shows("Only bob can read this"));
    let who = |ask: &WorkAsk| ask.agent.to_string();
    assert!(
        asked(&stage)
            .iter()
            .all(|ask| who(ask) != "frontend@laptop")
    );
}

#[test]
fn an_agent_that_left_keeps_its_pane_until_it_is_closed() {
    let mut stage = opened(many());
    stage.add_panes(&["one"]);
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| {
        let agents = &mut state.status.machines[0].agents;
        agents.retain(|agent| agent.name.as_str() != "one");
    });
    stage.wait_for("Show another agent");
    assert_eq!(stage.panes().len(), 2);
    stage.click("Show another agent");
    assert!(stage.shows("What shall this pane show?"));
    stage.click("two, two@desk, working");
    assert_eq!(stage.panes()[1], "two, has the focus");
}

#[test]
fn without_a_room_or_a_daemon_there_is_a_way_back() {
    let mut none = data::empty();
    none.status.room = None;
    for state in [None, Some(none)] {
        let mut stage = open(state, LARGE, "dark", |builder| builder);
        assert!(stage.panes().is_empty());
        stage.click("Back to murmur");
        assert!(!stage.shows("Back to murmur"));
    }
    let mut stage = opened(state());
    let state = stage.daemon.take().unwrap().state.clone();
    stage.wait_for("Not connected");
    assert_eq!(stage.panes().len(), 1);
    stage.daemon = Some(Fake::share(stage.socket(), state));
    while stage.shows("Not connected") {
        stage.settle();
    }
    assert_eq!(stage.panes(), ["Code reviewer, has the focus"]);
}
