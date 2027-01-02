//! Writing to agents: what reaches the daemon and what is never lost.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use murmur_proto::{Request, Sender};
use support::{data, stage::Stage};

const SIZE: (f32, f32) = (1120.0, 740.0);

fn busy() -> Stage {
    Stage::new(Some(data::busy()), SIZE)
}

/// Opens a conversation by the keyboard alone.
fn open(stage: &mut Stage, who: &str) {
    stage.ctrl(Key::N);
    stage.write(who);
    stage.key(Key::Enter);
}

fn sent(stage: &Stage) -> Vec<(String, String)> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|request| match request {
        Request::Send { from, to, text, .. } => {
            assert_eq!(from, Sender::User);
            Some((to.to_string(), text))
        }
        _ => None,
    })
    .collect()
}

#[test]
fn a_message_goes_out_once_as_the_user_and_leaves_an_empty_field() {
    let mut stage = busy();
    open(&mut stage, "reviewer@desk");
    stage.write("Please look again");
    assert!(stage.holds("Please look again"));
    stage.key(Key::Enter);
    let expected = vec![("reviewer@desk".into(), "Please look again".into())];
    assert_eq!(sent(&stage), expected);
    assert!(!stage.holds("Please look again"));
    assert!(
        stage.shows("Please look again"),
        "it is in the conversation"
    );
}

#[test]
fn shift_enter_makes_a_new_line_and_empty_text_is_not_sent() {
    let mut stage = busy();
    open(&mut stage, "@web");
    stage.key(Key::Enter);
    stage.write("one");
    stage.press(Modifiers::SHIFT, Key::Enter);
    stage.write("two");
    assert!(sent(&stage).is_empty());
    stage.key(Key::Enter);
    assert_eq!(sent(&stage), [("@web".into(), "one\ntwo".into())]);
}

#[test]
fn a_refused_message_stays_in_the_field_with_the_reason_and_fix() {
    let mut state = data::busy();
    state.refuse = Some(data::failure("x.y", "no route", "it is off", "turn it on"));
    let mut stage = Stage::new(Some(state), SIZE);
    open(&mut stage, "reviewer@desk");
    stage.write("Keep me");
    stage.key(Key::Enter);
    assert!(stage.holds("Keep me"));
    stage.click_on("Show details");
    for part in ["no route [x.y]", "it is off", "turn it on"] {
        assert!(stage.shows(part), "{part}");
    }
    stage.click("Dismiss");
    // The line above the view goes on with what waits.
    assert!(!stage.shows("no route [x.y]") && !stage.shows("was not sent"));
    assert!(stage.holds("Keep me"));
}

#[test]
fn unsent_text_survives_a_daemon_restart() {
    let mut stage = busy();
    open(&mut stage, "reviewer@desk");
    stage.write("Half a thou");
    stage.restart(|stage| {
        stage.write("ght");
        stage.key(Key::Enter);
        assert!(stage.holds("Half a thought"), "nothing to send it to yet");
    });
    assert!(stage.holds("Half a thought"));
    assert!(sent(&stage).is_empty());
    stage.key(Key::Enter);
    assert_eq!(sent(&stage).len(), 1);
}

#[test]
fn a_renamed_agent_keeps_its_conversation_and_unsent_text() {
    let mut stage = busy();
    open(&mut stage, "reviewer@desk");
    stage.write("Half a thought");
    stage.daemon.as_ref().unwrap().change(|state| {
        let agent = &mut state.status.machines[0].agents[1];
        agent.name = "release-notes".parse().unwrap();
        agent.title = "Release notes".into();
    });
    stage.wait_for("Write to Release notes");
    assert!(stage.holds("Half a thought"));
    stage.key(Key::Enter);
    assert_eq!(
        sent(&stage),
        [("release-notes@desk".into(), "Half a thought".into())]
    );
}

#[test]
fn a_renamed_machine_keeps_its_conversation_and_unsent_text() {
    let mut stage = busy();
    open(&mut stage, "frontend@laptop");
    stage.write("Half a thought");
    stage.daemon.as_ref().unwrap().change(|state| {
        state.status.machines[1].name = "travel".parse().unwrap();
    });
    stage.settle();
    assert!(stage.holds("Half a thought"));
    stage.key(Key::Enter);
    assert_eq!(sent(&stage)[0].0, "frontend@travel");
}

#[test]
fn each_conversation_has_its_own_unsent_text() {
    let mut stage = busy();
    open(&mut stage, "reviewer@desk");
    stage.write("for the reviewer");
    open(&mut stage, "frontend@laptop");
    assert!(!stage.holds("for the reviewer"));
    open(&mut stage, "reviewer@desk");
    assert!(stage.holds("for the reviewer"));
}

#[test]
fn a_message_to_an_offline_machine_is_shown_as_queued() {
    let mut stage = busy();
    open(&mut stage, "release@build-box");
    stage.write("When you are back");
    stage.key(Key::Enter);
    assert!(stage.shows("queued"), "the result line says so");
}

#[test]
fn hostile_text_cannot_break_the_window() {
    let mut state = data::busy();
    let agent = &mut state.status.machines[0].agents[0];
    agent.title = "Evil\u{202e}\u{1b}[31m\nname".into();
    agent.activity = "\u{0}\u{7}bell".repeat(400);
    let mut stage = Stage::new(Some(state), SIZE);
    let nodes = |stage: &Stage, bad: char| stage.shows(&bad.to_string());
    for bad in ['\u{202e}', '\u{1b}', '\u{7}', '\u{0}'] {
        assert!(!nodes(&stage, bad), "{bad:?}");
    }
    open(&mut stage, "api-refactor@desk");
    assert!(!nodes(&stage, '\u{1b}'));
}

#[test]
fn agents_may_work_together_unless_the_user_says_otherwise() {
    let mut stage = busy();
    open(&mut stage, "reviewer@desk");
    // Choosing the conversation again puts the cursor back into the field.
    for (text, change) in [("First", false), ("Second", true), ("Third", false)] {
        if change {
            stage.click("Let agents work together on this without asking me");
        }
        open(&mut stage, "reviewer@desk");
        stage.write(text);
        stage.key(Key::Enter);
        stage.settle();
    }
    let allowed: Vec<_> = stage
        .seen()
        .into_iter()
        .filter_map(|request| match request {
            Request::Send { together, .. } => Some(together),
            _ => None,
        })
        .collect();
    // It holds for one message, so nobody has to remember to turn it back.
    assert_eq!(allowed, [true, false, true]);
}
