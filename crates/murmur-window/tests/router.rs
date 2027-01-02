//! A message without an address: murmur finds who gets it, and asks if it is not
//! sure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{DroppedFile, Key, Modifiers};
use murmur_proto::{Request, RouteAsk, Routed, Sender};
use support::{
    State, data,
    look::{SIZE, enabled, hides, seen_in, shows},
    people::{HOME, OFFICE, shared},
    routing::{found, helpless},
    stage::Stage,
};

const WORDS: &str = "Send me the numbers of May";
const CHOOSE: &str = "Let murmur choose";
const WHO: &str = "Nothing was sent yet. Who gets it?";

fn state(routed: Option<Routed>) -> State {
    let mut state = shared();
    state.routing.found = routed;
    state
}

#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("the window never reads a dropped file".into())
    }
}

/// With the message written, but not sent.
fn written(state: State, size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(state), size);
    stage.ctrl(Key::N);
    shows(&stage, &[CHOOSE, "Finds the room and agent for your words"]);
    stage.key(Key::Enter);
    stage.write(WORDS);
    assert!(stage.holds(WORDS));
    stage
}

fn sent(stage: &Stage, room: &str) -> Vec<(String, String, bool)> {
    let sent = seen_in(stage, room)
        .into_iter()
        .filter_map(|one| match one {
            Request::Send {
                from: Sender::User,
                to,
                text,
                together,
                ..
            } => Some((to.to_string(), text, together)),
            _ => None,
        });
    sent.collect()
}

fn to(who: &str) -> Vec<(String, String, bool)> {
    vec![(who.into(), WORDS.into(), true)]
}

fn searches(stage: &Stage) -> usize {
    let asks = stage.seen().into_iter();
    asks.filter(|one| matches!(one, Request::Route(RouteAsk::Find { .. })))
        .count()
}

#[test]
fn a_sure_one_is_sent_once_in_its_room() {
    let mut stage = written(state(found(true)), SIZE);
    stage.key(Key::Enter);
    stage.wait_for("Sent to reports@desk in office");
    assert_eq!(sent(&stage, OFFICE), to("reports@desk"));
    assert_eq!(sent(&stage, HOME), []);
    assert_eq!(searches(&stage), 1);
    hides(&stage, &[WHO]);
    stage.click("Open");
    stage.settle();
    shows(&stage, &["Write to Monthly reports"]);
    assert!(!stage.holds(WORDS));
}

#[test]
fn the_check_and_a_new_line_go_along() {
    let mut stage = written(state(found(true)), SIZE);
    stage.press(Modifiers::SHIFT, Key::Enter);
    stage.write("and of June");
    stage.click("Let agents work together on this without asking me");
    stage.click("Send");
    stage.wait_for("Sent to reports@desk in office");
    let text = format!("{WORDS}\nand of June");
    let expected = vec![("reports@desk".to_owned(), text, false)];
    assert_eq!(sent(&stage, OFFICE), expected);
}

#[test]
fn an_unsure_one_waits_for_a_choice() {
    let mut stage = written(state(found(false)), SIZE);
    stage.key(Key::Enter);
    stage.wait_for(WHO);
    shows(
        &stage,
        &[
            "reports@desk, office, Reports, lead",
            "reviewer@desk, home, Website",
            "docs@desk, home",
            "Someone else",
        ],
    );
    assert_eq!((sent(&stage, OFFICE), sent(&stage, HOME)), (vec![], vec![]));
    stage.key(Key::ArrowDown);
    stage.key(Key::Enter);
    stage.wait_for("Sent to reviewer@desk in home");
    assert_eq!(sent(&stage, HOME), to("reviewer@desk"));
    assert_eq!(sent(&stage, OFFICE), []);
}

#[test]
fn a_click_chooses_too_after_murmur_could_not() {
    let mut stage = written(state(helpless()), SIZE);
    stage.key(Key::Enter);
    stage.wait_for("murmur could not choose who gets this");
    shows(&stage, &[WHO, "choose somebody yourself"]);
    stage.click_on("docs@desk, home");
    stage.wait_for("Sent to docs@desk in home");
    assert_eq!(sent(&stage, HOME), to("docs@desk"));
}

#[test]
fn someone_else_gets_it_as_a_draft() {
    let mut stage = written(state(found(false)), SIZE);
    stage.key(Key::Enter);
    stage.wait_for(WHO);
    stage.click_on("Someone else");
    shows(&stage, &["Who gets it?"]);
    hides(&stage, &[CHOOSE]);
    // Going back loses nothing.
    stage.key(Key::Escape);
    shows(&stage, &[WHO]);
    stage.click_on("Someone else");
    stage.write("frontend@laptop");
    stage.key(Key::Enter);
    shows(&stage, &["Write to Frontend: settings page"]);
    hides(&stage, &["Who gets it?", WHO]);
    assert!(stage.holds(WORDS));
    assert_eq!((sent(&stage, OFFICE), sent(&stage, HOME)), (vec![], vec![]));
}

#[test]
fn the_other_room_asks_for_its_pin() {
    let mut state = state(found(true));
    state.elsewhere[0].1.pin = Some("4711".into());
    let mut stage = written(state, SIZE);
    stage.key(Key::Enter);
    stage.wait_for("Enter the PIN of office");
    // Without it nothing is sent, and the text stays.
    stage.key(Key::Escape);
    assert!(stage.holds(WORDS));
    stage.click("Send");
    stage.wait_for("Enter the PIN of office");
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("Sent to reports@desk in office");
    hides(&stage, &["Enter the PIN of office"]);
    let tries = sent(&stage, OFFICE);
    assert_eq!(tries.last(), to("reports@desk").first());
    let daemon = stage.daemon.as_ref().unwrap().state.lock().unwrap();
    let history = &daemon.elsewhere[0].1.history;
    let arrived = history.iter().filter(
        |item| matches!(&item.event, murmur_proto::Event::Message(message) if message.text == WORDS),
    );
    assert_eq!(arrived.count(), 1);
}

#[test]
fn a_failure_keeps_the_text() {
    let mut stage = written(state(None), SIZE);
    stage.key(Key::Enter);
    stage.wait_for("no agent can get this");
    shows(&stage, &["run /murmur in a Claude session"]);
    assert!(stage.holds(WORDS));
    assert!(enabled(&stage, "Send"));
    // Enter tries it again.
    stage.key(Key::Enter);
    stage.settle();
    assert_eq!(searches(&stage), 2);

    let mut state = state(found(true));
    state.elsewhere[0].1.refuse = Some(data::failure(
        "entry.too_large",
        "the message is too long",
        "it has too many letters",
        "send it as a file",
    ));
    let mut stage = written(state, SIZE);
    stage.key(Key::Enter);
    stage.wait_for("the message is too long");
    shows(&stage, &["send it as a file"]);
    assert!(stage.holds(WORDS));
}

#[test]
fn what_is_written_stays_until_it_is_sent() {
    let mut stage = written(state(found(true)), SIZE);
    stage.key(Key::Escape);
    hides(&stage, &["murmur finds the room and agent"]);
    stage.ctrl(Key::N);
    stage.key(Key::Enter);
    assert!(stage.holds(WORDS));
    stage.reopen();
    stage.ctrl(Key::N);
    stage.key(Key::Enter);
    assert!(stage.holds(WORDS));
    stage.key(Key::Enter);
    stage.wait_for("Sent to reports@desk in office");
    stage.ctrl(Key::N);
    stage.key(Key::Enter);
    assert!(!stage.holds(WORDS) && !enabled(&stage, "Send"));
}

#[test]
fn words_that_name_nobody_become_the_message() {
    let mut stage = Stage::new(Some(state(found(true))), SIZE);
    stage.ctrl(Key::N);
    stage.write(WORDS);
    shows(&stage, &[CHOOSE]);
    stage.key(Key::Enter);
    assert!(stage.holds(WORDS));
}

#[test]
fn files_can_go_to_whom_murmur_chooses() {
    let mut stage = Stage::new(Some(state(found(true))), SIZE);
    let file = stage.folder.path().join("may.csv");
    std::fs::write(&file, "1").unwrap();
    let dropped = std::sync::Arc::new(Dropped(file.clone()));
    stage.window.input_mut().dropped_files = vec![dropped];
    stage.window.step();
    stage.window.input_mut().dropped_files.clear();
    stage.settle();
    stage.click_on(CHOOSE);
    shows(&stage, &["may.csv"]);
    stage.click("Attach files");
    stage.key(Key::Escape);
    shows(&stage, &["may.csv", "murmur finds the room and agent"]);
    stage.click("Send");
    stage.wait_for("Sent to reports@desk in office");
    let asked = stage.seen().into_iter().find_map(|one| match one {
        Request::Route(RouteAsk::Find { files, .. }) => Some(files),
        _ => None,
    });
    assert_eq!(asked, Some(vec!["may.csv".to_owned()]));
    let files = seen_in(&stage, OFFICE)
        .into_iter()
        .find_map(|one| match one {
            Request::Send { files, .. } => Some(files),
            _ => None,
        });
    assert_eq!(files, Some(vec![file]));
}

#[test]
fn the_human_can_always_be_asked() {
    let mut state = shared();
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = Stage::new(Some(state), (1120.0, 6_000.0));
    stage.setting("Agents");
    shows(
        &stage,
        &["If none runs, murmur sends at once when it is sure, and asks when it is not."],
    );
    stage.click("Always show me who gets a message first");
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("murmur always asks who gets a message");
    let is_set = |stage: &Stage| {
        let daemon = stage.daemon.as_ref().unwrap();
        daemon.state.lock().unwrap().routing.always_ask
    };
    assert!(is_set(&stage));
    // It can be read for 4 seconds, and then leaves.
    for (frames, is_shown) in [(220, true), (40, false)] {
        for _ in 0..frames {
            stage.window.step();
        }
        assert_eq!(
            stage.shows("murmur always asks who gets a message"),
            is_shown
        );
    }
    stage.click("Always show me who gets a message first");
    stage.wait_for("murmur asks only when it is not sure");
    assert!(!is_set(&stage));
}

#[test]
fn the_layout_herdr_has_the_same_entry() {
    let mut state = support::herdr::state();
    state.routing.found = found(true);
    let mut stage = support::herdr::opened(state);
    stage.ctrl(Key::K);
    stage.write("murmur choose");
    shows(&stage, &[CHOOSE]);
    stage.key(Key::Enter);
    stage.write(WORDS);
    stage.key(Key::Enter);
    stage.wait_for("Sent to reports@desk in office");
    assert_eq!(sent(&stage, OFFICE), to("reports@desk"));
}

#[test]
fn closing_it_while_murmur_looks_sends_nothing() {
    for sure in [true, false] {
        let mut stage = written(state(found(sure)), SIZE);
        let daemon = stage.daemon.as_ref().unwrap().state.clone();
        // It cannot answer meanwhile.
        let held = daemon.lock().unwrap();
        stage.key(Key::Enter);
        stage.key(Key::Escape);
        drop(held);
        stage.wait_for("Your message was not sent. It is kept in New message");
        assert_eq!(searches(&stage), 1);
        assert_eq!(sent(&stage, OFFICE), []);
        assert_eq!(sent(&stage, HOME), []);
        hides(&stage, &[WHO]);
        stage.ctrl(Key::N);
        stage.key(Key::Enter);
        assert!(stage.holds(WORDS));
    }
}
