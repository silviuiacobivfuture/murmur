//! What the window shows without being asked.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use support::{data, stage::Stage};

const SIZE: (f32, f32) = (1120.0, 740.0);

#[test]
fn a_question_is_shown_on_every_view_once_no_message_waits() {
    let mut state = data::busy();
    state.status.approvals.clear();
    let author = state.status.machines[1].id;
    let question = murmur_proto::Event::Question(murmur_proto::Question {
        from: "design-tokens".parse().unwrap(),
        text: "Which blue is the brand colour?".into(),
        why: String::new(),
        options: Vec::new(),
    });
    let question = data::item(author, "laptop", 950, 60_000, question);
    state.status.questions.push(question);
    let mut stage = Stage::new(Some(state), SIZE);
    stage.ctrl(Key::Num4);
    assert!(stage.shows("Design tokens on laptop asks you"));
    stage.click_on("asks you. Answer");
    assert!(stage.shows("Claude asks you"));
    assert!(!stage.shows("asks you. Answer") && stage.shows("Which blue is the brand colour?"));
}

#[test]
fn settings_say_whether_a_phone_reached_the_page() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.setting("Access");
    assert!(stage.shows("No other device has opened it yet"));
    let mut state = data::busy();
    state.status.visits.push(murmur_proto::Visit {
        address: "100.64.0.9".parse().unwrap(),
        at: 0,
    });
    let mut stage = Stage::new(Some(state), SIZE);
    stage.setting("Access");
    assert!(stage.shows("Last opened from 100.64.0.9"));
}

#[test]
fn an_interrupted_paste_can_continue_or_be_given_up() {
    let mut state = data::busy();
    state.status.paste = Some(murmur_proto::PasteInfo {
        from: "laptop".parse().unwrap(),
        names: vec!["photos/".into()],
        done: 25,
        total: 100,
        started: 0,
        state: murmur_proto::PasteState::Ready,
        is_old: false,
    });
    let mut stage = Stage::new(Some(state), SIZE);
    stage.ctrl(Key::Num4);
    assert!(stage.shows("The paste from laptop was interrupted"));
    // Also where the clipboard is.
    stage.ctrl(Key::Num7);
    assert!(stage.shows("The paste from laptop was interrupted"));
    stage.click("Give up");
    assert!(stage.shows("Gave up the interrupted paste"));
}

#[test]
fn a_chosen_policy_is_shown_although_every_agent_has_its_own() {
    use murmur_core::{Policy, PolicySource};
    let mut state = data::busy();
    let machine = &mut state.status.machines[0];
    for agent in &mut machine.agents {
        agent.policy = Policy::resolve(Some(Policy::Auto), None);
    }
    let policy = Policy::resolve(None, Some(Policy::Block));
    assert_eq!(policy.source, PolicySource::Machine);
    machine.facts = Some(murmur_proto::Facts {
        policy: Some(policy),
        ..Default::default()
    });
    let mut stage = Stage::new(Some(state), SIZE);
    stage.machine("desk");
    assert!(stage.shows("Block"));
    assert!(stage.shows("for new agents. Each one below has its own"));
}
