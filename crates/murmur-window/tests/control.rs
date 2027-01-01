//! Actions from the window: PIN, approvals, policies and names.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::kittest::Queryable;
use murmur_core::{Popups, Sound};
use murmur_proto::{Request, SoundAsk, SoundChange, SoundKind};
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
fn a_waiting_message_can_be_answered_on_every_page() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    let answers = |stage: &Stage| -> Vec<_> {
        let answer = |request| match request {
            Request::Decide { message, allow, .. } => Some((message.sequence, allow)),
            _ => None,
        };
        stage.seen().into_iter().filter_map(answer).collect()
    };
    // One line on each of them leads to where it is answered.
    for page in [
        "Agents",
        "Tasks",
        "Messages",
        "Rooms",
        "Machines",
        "Clipboard",
        "Transfers",
        "Settings",
    ] {
        stage.view(page);
        assert!(stage.shows("to message"), "{page:?}");
        stage.click_on("Look at it");
        assert!(stage.shows("Waiting for you"), "{page:?}");
    }
    look::wait_until_steady(&mut stage);
    stage.click("Allow");
    assert_eq!(answers(&stage), [(902, true)]);
    // The next one takes its place.
    look::wait_until_steady(&mut stage);
    stage.click("Deny");
    assert_eq!(answers(&stage), [(902, true), (901, false)]);
    stage.view("Agents");
    assert!(!stage.shows("Look at it"));
}

#[test]
fn a_machine_is_renamed_and_a_taken_name_is_refused() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.machine("desk");
    stage.act("More for desk", "Rename");
    stage.ctrl(Key::A);
    stage.write("laptop");
    stage.key(Key::Enter);
    assert!(stage.shows("Another machine is already called laptop") && stage.shows("Use laptop-2"));
    let is_rename = |request: &Request| matches!(request, Request::RenameMachine { .. });
    assert_eq!(count(&stage, is_rename), 0);
    stage.ctrl(Key::A);
    stage.write("tower");
    stage.key(Key::Enter);
    assert_eq!(count(&stage, is_rename), 1);
    stage.view("Agents");
    stage.wait_for("api-refactor@tower");
}

#[test]
fn removing_an_agent_asks_first() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.machine("desk");
    stage.reach("Open API refactor, ");
    stage.open_work("api-refactor@desk");
    let is_dismiss = |request: &Request| matches!(request, Request::DismissAgent { .. });
    stage.act("More for api-refactor@desk", "Remove from the room");
    stage.key(Key::Enter);
    assert_eq!(count(&stage, is_dismiss), 0, "Enter means cancel");
    stage.act("More for api-refactor@desk", "Remove from the room");
    stage.click("Remove agent");
    assert_eq!(count(&stage, is_dismiss), 1);
}

#[test]
fn a_change_for_an_offline_machine_is_waiting_until_it_is_back() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 5000.0));
    stage.about("release@build-box");
    stage.click("Receive policy for release@build-box: Block");
    let role = Role::MenuItemRadio;
    stage.window.get_by_role_and_label(role, "Inbox").click();
    stage.settle();
    let is_policy = |request: &Request| matches!(request, Request::SetPolicy { .. });
    assert_eq!(count(&stage, is_policy), 1);
    stage.wait_for("Inbox waiting");
    stage.daemon.as_ref().unwrap().change(|state| {
        let machine = &mut state.status.machines[2];
        machine.online = true;
        machine.agents[0].policy.policy = murmur_core::Policy::Inbox;
        machine.agents[0].policy.source = murmur_core::PolicySource::Agent;
    });
    stage.settle();
    assert!(!stage.shows("Inbox waiting"));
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
    stage.click_on("Look at it");
    assert!(stage.shows("The tests are red") && stage.shows("Two more messages follow"));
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
fn the_lead_is_shown_and_can_be_changed() {
    let mut state = data::busy();
    state.status.lead = Some("api-refactor@desk".parse().unwrap());
    let mut stage = Stage::new(Some(state), SIZE);
    stage.ctrl(Key::Num2);
    assert!(stage.shows("Lead"));
    stage.room("home");
    stage.pick("Change the lead", "Code reviewer");
    let is_change = |request: &Request| matches!(request, Request::SetLead { agent } if agent.to_string() == "reviewer@desk");
    assert_eq!(count(&stage, is_change), 1);
}

fn with_facts() -> State {
    let mut state = data::busy();
    let running = |kind: &str, id: &str| murmur_proto::Subagent {
        id: id.into(),
        kind: kind.into(),
        since: data::now() - 240_000,
        ..murmur_proto::Subagent::default()
    };
    state.status.machines[1].facts = None;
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
    stage.view("Machines");
    stage.reach("Update every machine");
    stage.machine("laptop");
    assert!(stage.shows("murmur 0.1.1 or older"));
    stage.machine("desk");
    assert!(stage.shows("murmur 0.1.2"));
    stage.open_work("api-refactor@desk");
    stage.act("More for api-refactor@desk", "Restart");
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
    let mut stage = Stage::new(Some(with_facts()), (1120.0, 5000.0));
    stage.ctrl(Key::Num8);
    stage.reach("Open Rarely needed: ");
    assert!(stage.shows(murmur_proto::FAST_SENDING));
    let is_set = |request: &Request| matches!(request, Request::SetFastSending { enabled: true });
    stage.click("Standard");
    assert_eq!(count(&stage, is_set), 0);
    stage.click("Faster");
    assert_eq!(count(&stage, is_set), 1);
}

#[test]
fn notifications_are_chosen_in_the_settings() {
    let mut stage = Stage::new(Some(with_facts()), (1120.0, 5000.0));
    stage.ctrl(Key::Num8);
    assert!(stage.shows(Popups::Simple.about()));
    stage.click("With buttons");
    let is_set = |request: &Request| matches!(request, Request::SetPopups { popups } if *popups == Popups::Buttons);
    assert_eq!(count(&stage, is_set), 1);
}

fn sound(stage: &Stage, wanted: &SoundAsk) -> usize {
    count(stage, |request| *request == Request::Sounds(wanted.clone()))
}

#[test]
fn sounds_are_set_for_all_machines_and_the_volume_for_one() {
    let mut stage = Stage::new(Some(with_facts()), (1120.0, 5000.0));
    stage.view("Settings");
    stage.wait_for("The next sound plays on");
    let set = |change| SoundAsk::Set { change };
    stage.click_on("Work is done: No sound");
    stage.click("Done");
    let done = set(SoundChange::Kind {
        kind: SoundKind::Done,
        sound: Some(Sound::Done),
    });
    assert_eq!(sound(&stage, &done), 1);
    stage.wait_for("Work is done: Done");
    stage.click_on("Volume on desk: Medium");
    stage.click("Low");
    assert_eq!(sound(&stage, &SoundAsk::Volume { volume: 30 }), 1);
    stage.wait_for("Volume on desk: Low");
    stage.click("Play a sound on desk");
    assert_eq!(sound(&stage, &SoundAsk::Test { sound: None }), 1);
    stage.click("No sound while I look at murmur");
    let look = set(SoundChange::NotInFront { on: true });
    assert_eq!(sound(&stage, &look), 1);
}

#[test]
fn the_palette_pauses_sounds_and_the_settings_end_it() {
    let mut stage = Stage::new(Some(with_facts()), (1120.0, 5000.0));
    stage.ctrl(Key::K);
    stage.write("Pause sounds");
    stage.key(Key::Enter);
    let paused = |request: &Request| matches!(request, Request::Sounds(SoundAsk::Set { change: SoundChange::Pause { until } }) if *until > 0);
    assert_eq!(count(&stage, paused), 1);
    stage.view("Settings");
    stage.wait_for("Paused until");
    stage.click("End the pause");
    let ends = SoundChange::Pause { until: 0 };
    assert_eq!(sound(&stage, &SoundAsk::Set { change: ends }), 1);
    stage.wait_for("The next sound plays on");
}
