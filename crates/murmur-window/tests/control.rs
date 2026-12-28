//! Actions from the window: PIN, approvals, teams, policies and names.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::kittest::Queryable;
use murmur_core::Popups;
use murmur_proto::Request;
use support::{State, data, look, stage::Stage};

const SIZE: (f32, f32) = (1120.0, 740.0);

fn locked() -> State {
    let mut state = data::busy();
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    state
}

fn count(stage: &Stage, wanted: impl Fn(&Request) -> bool) -> usize {
    stage
        .seen()
        .iter()
        .filter(|request| wanted(request))
        .count()
}

fn is_send(request: &Request) -> bool {
    matches!(request, Request::Send { .. })
}

fn write_to_reviewer(stage: &mut Stage, text: &str) {
    stage.ctrl(Key::N);
    stage.write("reviewer@desk");
    stage.key(Key::Enter);
    stage.write(text);
    stage.key(Key::Enter);
}

fn delivered(stage: &Stage, text: &str) -> usize {
    let state = stage.daemon.as_ref().unwrap().state.lock().unwrap();
    let is_it = |item: &&murmur_proto::Item| matches!(&item.event, murmur_proto::Event::Message(message) if message.text == text);
    state.history.iter().filter(is_it).count()
}

#[test]
fn a_pin_is_asked_once_and_the_action_then_happens_once() {
    let mut stage = Stage::new(Some(locked()), SIZE);
    assert!(stage.shows("Locked"));
    write_to_reviewer(&mut stage, "First");
    assert_eq!(delivered(&stage, "First"), 0);
    stage.write("1234");
    stage.key(Key::Enter);
    assert!(stage.shows("the PIN is wrong"));
    assert_eq!(delivered(&stage, "First"), 0);
    stage.write("4711");
    stage.key(Key::Enter);
    stage.settle();
    assert_eq!(delivered(&stage, "First"), 1);
    assert!(stage.shows("Unlocked"));

    write_to_reviewer(&mut stage, "Second");
    assert_eq!(delivered(&stage, "Second"), 1, "no second question");

    stage.ctrl(Key::L);
    assert!(stage.shows("Locked"));
    write_to_reviewer(&mut stage, "Third");
    assert_eq!(delivered(&stage, "Third"), 0);
}

#[test]
fn cancelling_the_pin_keeps_the_text_and_sends_nothing() {
    let mut stage = Stage::new(Some(locked()), SIZE);
    write_to_reviewer(&mut stage, "Not yet");
    stage.key(Key::Escape);
    stage.settle();
    assert!(stage.holds("Not yet"));
    assert_eq!(delivered(&stage, "Not yet"), 0);
    assert_eq!(count(&stage, is_send), 1);
}

#[test]
fn a_restarted_daemon_asks_for_the_pin_again() {
    let mut stage = Stage::new(Some(locked()), SIZE);
    write_to_reviewer(&mut stage, "First");
    stage.write("4711");
    stage.key(Key::Enter);
    assert!(stage.shows("Unlocked"));
    stage.restart(|_| ());
    assert!(!stage.shows("Unlocked"));
    write_to_reviewer(&mut stage, "Second");
    assert_eq!(delivered(&stage, "Second"), 0);
}

#[test]
fn a_pin_is_never_written_to_the_preferences() {
    let mut stage = Stage::new(Some(locked()), SIZE);
    write_to_reviewer(&mut stage, "First");
    stage.write("4711");
    stage.key(Key::Enter);
    for file in std::fs::read_dir(stage.folder.path()).unwrap().flatten() {
        if let Ok(text) = std::fs::read_to_string(file.path()) {
            assert!(!text.contains("4711"));
        }
    }
}

#[test]
fn a_new_pin_is_typed_twice_and_only_then_set() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 2400.0));
    let is_set = |request: &Request| matches!(request, Request::SetPin { .. });
    stage.ctrl(Key::Num5);
    stage.click("Set a PIN");
    stage.write("4711");
    stage.key(Key::Tab);
    stage.write("4712");
    stage.key(Key::Enter);
    assert!(stage.shows("The two new PINs differ"));
    assert_eq!(count(&stage, is_set), 0);
    stage.click("New PIN again");
    stage.ctrl(Key::A);
    stage.write("4711");
    stage.key(Key::Enter);
    assert_eq!(count(&stage, is_set), 1);
    let daemon = stage.daemon.as_ref().unwrap().state.clone();
    assert_eq!(daemon.lock().unwrap().pin.as_deref(), Some("4711"));
}

#[test]
fn approvals_are_answered_by_key_for_the_marked_message() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.ctrl(Key::Num1);
    assert!(stage.shows("api-refactor@desk"));
    assert!(stage.shows("design-tokens@laptop"), "of another machine");
    stage.key(Key::A);
    // A key right after a card vanished could be meant for that one.
    look::wait_until_steady(&mut stage);
    stage.key(Key::D);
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
fn a_waiting_message_can_be_answered_on_every_page() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    let answers = |stage: &Stage| -> Vec<_> {
        let answer = |request| match request {
            Request::Decide { message, allow, .. } => Some((message.sequence, allow)),
            _ => None,
        };
        stage.seen().into_iter().filter_map(answer).collect()
    };
    for page in [
        "Agents",
        "Messages",
        "Clipboard",
        "Transfers",
        "Teams",
        "Settings",
    ] {
        stage.view(page);
        assert!(stage.shows("Not delivered until you answer"), "{page:?}");
    }
    stage.ctrl(Key::Num2);
    stage.click("Allow");
    assert_eq!(answers(&stage), [(901, true)]);
    // The next one takes its place.
    stage.click("Deny");
    assert_eq!(answers(&stage), [(901, true), (902, false)]);
    assert!(!stage.shows("Not delivered until you answer"));
}

#[test]
fn a_team_is_made_by_choosing_members_of_any_machine() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.view("Teams");
    stage.click("New team");
    stage.write("night");
    stage.click("API refactor, api-refactor@desk");
    stage.click("Design tokens, design-tokens@laptop");
    stage.press(eframe::egui::Modifiers::COMMAND, Key::Enter);
    stage.settle();
    let state = stage.daemon.as_ref().unwrap().state.clone();
    let state = state.lock().unwrap();
    let team = &state.status.teams[2];
    assert_eq!(team.name.as_str(), "night");
    let members: Vec<_> = team.members.iter().map(ToString::to_string).collect();
    assert_eq!(members, ["api-refactor@desk", "design-tokens@laptop"]);
}

#[test]
fn a_machine_is_renamed_and_a_taken_name_is_refused() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.ctrl(Key::Num2);
    stage.click("Rename this machine");
    stage.ctrl(Key::A);
    stage.write("laptop");
    stage.key(Key::Enter);
    assert!(stage.shows("Another machine has this name"));
    let is_rename = |request: &Request| matches!(request, Request::RenameMachine { .. });
    assert_eq!(count(&stage, is_rename), 0);
    stage.ctrl(Key::A);
    stage.write("tower");
    stage.key(Key::Enter);
    assert_eq!(count(&stage, is_rename), 1);
    stage.wait_for("api-refactor@tower");
}

#[test]
fn removing_an_agent_asks_first() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.ctrl(Key::Num5);
    let is_dismiss = |request: &Request| matches!(request, Request::DismissAgent { .. });
    stage.click("Remove api-refactor@desk from the session");
    stage.key(Key::Enter);
    assert_eq!(count(&stage, is_dismiss), 0, "Enter means cancel");
    stage.click("Remove api-refactor@desk from the session");
    stage.click("Remove agent");
    assert_eq!(count(&stage, is_dismiss), 1);
}

#[test]
fn a_change_for_an_offline_machine_is_waiting_until_it_is_back() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 2400.0));
    stage.ctrl(Key::Num5);
    stage.click("Receive policy for release@build-box: Block");
    let role = Role::MenuItemRadio;
    stage.window.get_by_role_and_label(role, "Auto").click();
    stage.settle();
    let is_policy = |request: &Request| matches!(request, Request::SetPolicy { .. });
    assert_eq!(count(&stage, is_policy), 1);
    stage.wait_for("Auto waiting");
    stage.daemon.as_ref().unwrap().change(|state| {
        let machine = &mut state.status.machines[2];
        machine.online = true;
        machine.agents[0].policy.policy = murmur_core::Policy::Auto;
        machine.agents[0].policy.source = murmur_core::PolicySource::Agent;
    });
    stage.settle();
    assert!(!stage.shows("Auto waiting"));
}

fn with_question() -> support::State {
    let mut state = data::busy();
    let event = murmur_proto::Event::Question(murmur_proto::Question {
        from: "design-tokens".parse().unwrap(),
        text: "Which blue is the brand colour?".into(),
        why: "the buttons depend on it".into(),
        options: vec!["The dark one".into(), "The light one".into()],
    });
    let author = state.status.machines[1].id;
    state
        .status
        .questions
        .push(data::item(author, "laptop", 950, 60_000, event));
    state
}

#[test]
fn a_question_shows_its_reason_and_takes_an_offered_or_a_written_answer() {
    for written in [false, true] {
        let mut stage = Stage::new(Some(with_question()), look::SIZE);
        stage.ctrl(Key::Num1);
        assert!(stage.shows("Which blue is the brand colour?"));
        assert!(stage.shows("the buttons depend on it"));
        if written {
            stage.click("Write another answer");
            stage.write("Ask the designer");
            stage.key(Key::Enter);
        } else {
            stage.click("The light one");
        }
        let answers: Vec<_> = stage
            .seen()
            .into_iter()
            .filter_map(|request| match request {
                Request::Send { text, reply_to, .. } => Some((text, reply_to.unwrap().sequence)),
                _ => None,
            })
            .collect();
        let expected = if written {
            "Ask the designer"
        } else {
            "The light one"
        };
        assert_eq!(answers, [(expected.to_owned(), 950)]);
    }
}

#[test]
fn a_decision_can_carry_a_note() {
    let mut state = data::busy();
    state.status.approvals.truncate(1);
    state.status.approvals[0].reason = Some(murmur_proto::Reason {
        why: "The tests are red".into(),
        next: "Two more messages follow".into(),
        ..murmur_proto::Reason::default()
    });
    let mut stage = look::stage(state, Key::Num2);
    // The reason is there wherever the question is.
    assert!(stage.shows("The tests are red") && stage.shows("Two more messages follow"));
    stage.ctrl(Key::Num1);
    stage.click("Add a note (optional): why not, or what to do instead");
    stage.write("Wait for me");
    stage.click("Deny");
    let notes: Vec<_> = stage
        .seen()
        .into_iter()
        .filter_map(|request| match request {
            Request::Decide { allow, note, .. } => Some((allow, note)),
            _ => None,
        })
        .collect();
    assert_eq!(notes, [(false, "Wait for me".to_owned())]);
}

#[test]
fn the_orchestrator_is_shown_and_can_be_changed() {
    let mut state = data::busy();
    state.status.orchestrator = Some("api-refactor@desk".parse().unwrap());
    let mut stage = Stage::new(Some(state), SIZE);
    stage.ctrl(Key::Num2);
    assert!(stage.shows("Orchestrator"));
    stage.ctrl(Key::Num5);
    stage.click("Make reviewer@desk the orchestrator");
    let is_change = |request: &Request| matches!(request, Request::SetOrchestrator { agent } if agent.to_string() == "reviewer@desk");
    assert_eq!(count(&stage, is_change), 1);
}

fn with_facts() -> State {
    let mut state = data::busy();
    let running = |kind: &str, id: &str| murmur_proto::Subagent {
        id: id.into(),
        kind: kind.into(),
        since: data::now() - 240_000,
    };
    state.status.machines[0].facts = Some(murmur_proto::Facts {
        version: "0.1.2".into(),
        subagents: [(
            "api-refactor".parse().unwrap(),
            vec![running("Explore", "1"), running("Explore", "2")],
        )]
        .into(),
        restartable: vec!["api-refactor".parse().unwrap()],
        ..murmur_proto::Facts::default()
    });
    state
}

#[test]
fn versions_subagents_updates_and_restarts_are_within_reach() {
    let mut stage = Stage::new(Some(with_facts()), SIZE);
    stage.ctrl(Key::Num2);
    assert!(stage.shows("Subagents: 2 Explore"));
    stage.ctrl(Key::Num5);
    assert!(stage.shows("murmur 0.1.2") && stage.shows("murmur 0.1.1 or older"));
    stage.click("Update every machine");
    stage.click("Restart api-refactor@desk");
    stage.click("Restart agent");
    let is_update =
        |request: &Request| matches!(request, Request::Update { machines } if machines.is_empty());
    let is_restart = |request: &Request| matches!(request, Request::RestartAgent { .. });
    assert_eq!(
        (count(&stage, is_update), count(&stage, is_restart)),
        (1, 1)
    );
}

#[test]
fn faster_sending_is_an_experiment_that_is_off_at_first() {
    let mut stage = Stage::new(Some(with_facts()), (1120.0, 3400.0));
    stage.ctrl(Key::Num5);
    assert!(stage.shows(murmur_proto::FAST_SENDING));
    let is_set = |request: &Request| matches!(request, Request::SetFastSending { enabled: true });
    stage.click("Standard");
    assert_eq!(count(&stage, is_set), 0);
    stage.click("Faster");
    assert_eq!(count(&stage, is_set), 1);
}

#[test]
fn notifications_are_chosen_in_the_settings() {
    let mut stage = Stage::new(Some(with_facts()), (1120.0, 3000.0));
    stage.ctrl(Key::Num5);
    assert!(stage.shows(Popups::Simple.about()));
    stage.click("With buttons");
    let is_set = |request: &Request| matches!(request, Request::SetPopups { popups } if *popups == Popups::Buttons);
    assert_eq!(count(&stage, is_set), 1);
}
