//! Keys alone reach everything, and never answer what the Human did not mean.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use eframe::egui::{Event, Key, Modifiers, accesskit::Role};
use egui_kittest::kittest::{By, NodeT, Queryable};
use murmur_proto::Request;
use support::{
    State, cards, data,
    look::{SIZE, hides, last, listed, shows, wait_until_steady},
    stage::{ADDS, Stage},
};

/// The name of what has the focus.
fn marked(stage: &Stage) -> Option<String> {
    let focused = By::new().predicate(|node| node.is_focused() && node.label().is_some());
    let mut all = stage.window.query_all(focused);
    all.next().and_then(|node| node.accesskit_node().label())
}

fn is_marked(stage: &Stage, name: &str) -> bool {
    marked(stage).is_some_and(|marked| marked.contains(name))
}

fn decided(stage: &Stage) -> Vec<bool> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|request| match request {
        Request::Decide { allow, .. } => Some(allow),
        _ => None,
    })
    .collect()
}

fn steady(stage: &mut Stage) {
    wait_until_steady(stage);
    wait_until_steady(stage);
}

/// Keeps a key down, as the desktop repeats it.
fn hold(stage: &mut Stage, key: Key, times: usize) {
    let event = |pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    for _ in 0..times {
        stage.window.event(event(true));
        stage.window.step();
    }
    stage.window.event(event(false));
    stage.settle();
}

fn commands() -> State {
    cards::with(vec![cards::permission(960, cards::COMMAND, false)])
}

#[test]
fn a_letter_first_marks_and_then_answers_the_message() {
    let mut stage = listed(data::busy());
    let waiting = data::busy().status.approvals.len();
    steady(&mut stage);
    stage.key(Key::A);
    assert_eq!(decided(&stage), [false; 0], "it only marks");
    assert!(is_marked(&stage, "message"), "{:?}", marked(&stage));
    // At once is too early, since the Human has not seen it marked.
    steady(&mut stage);
    stage.key(Key::A);
    assert_eq!(decided(&stage), [true]);
    // The next one took its place and is not marked by the Human.
    let began = Instant::now();
    stage.key(Key::D);
    assert_eq!(decided(&stage), [true]);
    stage.key(Key::D);
    // After that long, the second key is meant for the card that the first marked.
    if began.elapsed() < Duration::from_millis(600) {
        assert_eq!(decided(&stage), [true]);
    }
    assert!(waiting > 1);
}

#[test]
fn a_held_key_answers_nothing() {
    let mut stage = listed(data::busy());
    steady(&mut stage);
    hold(&mut stage, Key::A, 30);
    steady(&mut stage);
    assert_eq!(decided(&stage), [false; 0]);
    let first = marked(&stage);
    hold(&mut stage, Key::J, 3);
    assert_ne!(marked(&stage), first, "but it moves");
}

#[test]
fn the_focus_moves_through_the_cards_and_back() {
    let mut stage = listed(data::busy());
    steady(&mut stage);
    stage.key(Key::J);
    let first = marked(&stage);
    assert!(first.is_some());
    stage.key(Key::ArrowDown);
    assert_ne!(marked(&stage), first);
    stage.key(Key::K);
    assert_eq!(marked(&stage), first);
    assert_eq!(decided(&stage), [false; 0]);
}

#[test]
fn a_command_needs_enter_on_its_button() {
    let mut stage = listed(commands());
    steady(&mut stage);
    stage.key(Key::A);
    steady(&mut stage);
    stage.key(Key::A);
    stage.key(Key::A);
    assert_eq!(last(&stage), None, "a letter never runs anything");
    assert!(is_marked(&stage, "Allow"), "{:?}", marked(&stage));
    hold(&mut stage, Key::J, 1);
    assert_eq!(last(&stage), None);
}

#[test]
fn enter_on_the_button_of_a_command_allows_it() {
    let mut stage = listed(commands());
    steady(&mut stage);
    stage.key(Key::A);
    steady(&mut stage);
    stage.key(Key::D);
    assert!(is_marked(&stage, "Deny"), "{:?}", marked(&stage));
    stage.key(Key::A);
    stage.key(Key::Enter);
    assert!(
        matches!(last(&stage), Some(Request::AnswerDialog { .. })),
        "{:?}",
        last(&stage)
    );
}

#[test]
fn a_list_that_has_just_changed_takes_no_answer() {
    let mut stage = listed(data::busy());
    steady(&mut stage);
    stage.key(Key::J);
    stage.key(Key::J);
    steady(&mut stage);
    let first = data::busy().status.approvals.remove(0);
    let changed = Instant::now();
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.status.approvals.retain(|item| item.id != first.id));
    let count = |stage: &Stage| {
        let all = stage.window.query_all_by_label("Allow");
        all.count()
    };
    while count(&stage) > 1 {
        assert!(changed.elapsed() < Duration::from_secs(8));
        stage.window.step();
    }
    stage.window.key_press(Key::A);
    stage.window.step();
    // On a busy machine that moment may be over already.
    if changed.elapsed() < Duration::from_millis(400) {
        stage.settle();
        assert_eq!(decided(&stage), [false; 0]);
    }
}

#[test]
fn letters_are_text_while_the_human_writes() {
    let mut stage = listed(data::busy());
    steady(&mut stage);
    stage.key(Key::J);
    stage.key(Key::Enter);
    stage.write("a dark one");
    stage.key(Key::A);
    stage.key(Key::D);
    assert!(stage.holds("a dark one"));
    assert_eq!(decided(&stage), [false; 0]);
    // Leaving the field marks the card around it again.
    stage.key(Key::Escape);
    assert!(is_marked(&stage, "message"), "{:?}", marked(&stage));
    assert!(!stage.wishes.lock().unwrap().close);
}

#[test]
fn letters_can_be_turned_off() {
    let mut stage = listed(data::busy());
    let prefs = stage.folder.path().join("window.json");
    std::fs::write(prefs, r#"{"letters":false}"#).unwrap();
    stage.reopen();
    steady(&mut stage);
    for key in [Key::A, Key::D, Key::J, Key::Num6, Key::N] {
        stage.key(key);
    }
    assert_eq!(decided(&stage), [false; 0]);
    shows(&stage, &["Between agents"]);
    stage.key(Key::F1);
    shows(&stage, &["Keys of one letter are off", "New message"]);
    hides(&stage, &["Allow the marked message"]);
    stage.key(Key::Escape);
    stage.press(Modifiers::ALT, Key::N);
    shows(&stage, &["Agent, agent@machine or @group"]);
}

#[test]
fn the_list_of_keys_is_about_the_place() {
    let mut stage = listed(data::busy());
    stage.key(Key::F1);
    shows(&stage, &["Here, in Inbox", "Allow the marked message"]);
    hides(&stage, &["Next chat"]);
    stage.key(Key::Escape);
    stage.key(Key::Num2);
    stage.key(Key::F1);
    shows(&stage, &["Here, in Chats", "Next chat"]);
    hides(&stage, &["Allow the marked message"]);
}

#[test]
fn one_letter_changes_between_messages_and_work() {
    let mut state = data::busy();
    state.work = support::work::sample();
    let mut stage = Stage::new(Some(state), SIZE);
    stage.ctrl(Key::K);
    stage.write("api-refactor");
    stage.key(Key::Enter);
    shows(&stage, &["With others"]);
    stage.key(Key::V);
    hides(&stage, &["With others"]);
    shows(&stage, &["Write to API refactor"]);
    // Now one can write there at once, so a letter is text.
    stage.key(Key::Escape);
    stage.key(Key::V);
    shows(&stage, &["With others"]);
}

#[test]
fn approvals_are_answered_by_key_for_the_marked_message() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.ctrl(Key::Num1);
    assert!(stage.shows("api-refactor@desk"));
    assert!(stage.shows("design-tokens@laptop"), "of another machine");
    // Each is marked first, and answered once the Human could see that.
    for key in [Key::A, Key::D] {
        wait_until_steady(&mut stage);
        stage.key(key);
        wait_until_steady(&mut stage);
        stage.key(key);
    }
    let answers: Vec<_> = stage
        .seen()
        .into_iter()
        .filter_map(|request| match request {
            Request::Decide { message, allow, .. } => Some((message.sequence, allow)),
            _ => None,
        })
        .collect();
    assert_eq!(answers, [(902, true), (901, false)], "the oldest first");
    assert!(stage.shows("Nothing waits for you"));
}

#[test]
fn escape_closes_a_menu_and_chooses_nothing() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.about("docs@desk");
    stage.click("Receive policy for docs@desk: Inbox");
    let option = Role::MenuItemRadio;
    let is_open = |stage: &Stage| stage.window.query_all_by_role(option).next().is_some();
    assert!(is_open(&stage));
    stage.key(Key::Escape);
    assert!(!is_open(&stage));
    shows(&stage, &["Who reaches it"]);
    assert!(!stage.wishes.lock().unwrap().close);
    stage.machine("desk");
    stage.act("More for desk", "Rename");
    let sets = |request: &Request| matches!(request, Request::SetPolicy { .. });
    assert!(!stage.seen().iter().any(sets));
}

#[test]
fn two_hotkeys_for_one_thing_stay_inside_the_sheet() {
    let mut stage = listed(data::busy());
    stage.key(Key::F1);
    let line = stage.window.get_by_label(ADDS).rect();
    assert!(line.width() > 200.0 && line.right() < SIZE.0);
    // Both rows of keys are within the line.
    for key in stage.window.get_all_by_label("=") {
        assert!(line.contains_rect(key.rect()), "{:?} {line:?}", key.rect());
    }
}
