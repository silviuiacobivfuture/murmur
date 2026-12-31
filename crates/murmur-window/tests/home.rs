//! The first screen: what waits in every room is answered in place, and the
//! last places are there again.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::{Closed, DialogReply, Leading, Request, Role};
use support::{
    State, cards, crowd, data, inbox,
    look::{SIZE, enabled, hides, listed, seen_in, shows, wait_until_steady},
    people::{HOME, OFFICE, shared},
    stage::Stage,
};

const PHONE: (f32, f32) = (390.0, 844.0);

/// Nothing waits in the room that is shown, and `change` fills the other.
fn office(change: impl FnOnce(&mut State)) -> State {
    let mut state = shared();
    state.status.approvals.clear();
    let other = &mut state.elsewhere[0].1;
    other.status.approvals.clear();
    change(other);
    state
}

fn write_to_reviewer(stage: &mut Stage) {
    stage.ctrl(Key::N);
    stage.write("reviewer@desk");
    stage.key(Key::Enter);
    shows(stage, &["Write to Code reviewer"]);
}

#[test]
fn a_message_of_another_room_is_allowed_in_place_with_the_pin_of_that_one() {
    let mut state = shared();
    state.status.approvals.clear();
    let other = &mut state.elsewhere[0].1;
    other.pin = Some("4711".into());
    other.status.pin_set = true;
    let mut stage = listed(state);
    shows(&stage, &["Waiting for you", "of ann, not yours"]);
    let decided = |stage: &Stage, id| {
        let seen = seen_in(stage, id).into_iter();
        let decide = |request: &Request| matches!(request, Request::Decide { allow: true, .. });
        seen.filter(decide).count()
    };
    stage.click("Allow");
    shows(&stage, &["Enter the PIN of office"]);
    stage.write("1234");
    stage.key(Key::Enter);
    shows(&stage, &["the PIN is wrong"]);
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("Nothing waits for you");
    // Once in vain without the PIN, and once with it.
    assert_eq!(decided(&stage, OFFICE), 2);
    assert_eq!(seen_in(&stage, HOME), []);
    shows(&stage, &["in office"]);
    // The window still shows its own room, which has no PIN.
    hides(&stage, &["Unlocked"]);
    shows(&stage, &["Choose a room, 1 waiting in others"]);
}

#[test]
fn questions_of_another_room_are_answered_there() {
    let text = "Should the report round the numbers?";
    let mut stage = listed(office(|other| {
        other.status.dialogs = vec![cards::question()];
        other.status.questions = vec![inbox::question(303, "reports", text)];
    }));
    shows(&stage, &[text, "Which colour?"]);
    stage.click("Green");
    stage.click("Send answer");
    wait_until_steady(&mut stage);
    stage.click("Round them");
    stage.wait_for("Nothing waits for you");
    let seen = seen_in(&stage, OFFICE);
    assert!(
        matches!(&seen[0], Request::AnswerDialog { dialog, reply: DialogReply::Picks(_) }
            if *dialog == cards::question().id)
    );
    assert!(
        matches!(&seen[1], Request::Send { text, reply_to: Some(id), .. }
            if text == "Round them" && id.sequence == 303)
    );
    assert_eq!(seen_in(&stage, HOME), []);
}

fn leaderless(is_own: bool) -> State {
    let mut state = office(|other| {
        other.status.roles.leading = Leading::Away {
            agent: "docs@desk".parse().unwrap(),
            since: data::now() - 5 * data::MINUTE,
            restartable: false,
            failure: None,
        };
    });
    state.status.rooms[1].is_own = is_own;
    state
}

#[test]
fn another_room_without_an_lead_can_wait_or_be_opened() {
    let stage = listed(leaderless(false));
    shows(&stage, &["The lead is away", "who alone decides about it"]);
    hides(&stage, &["Wait for it", "Choose another"]);

    let mut stage = listed(leaderless(true));
    stage.click("Wait for it");
    stage.wait_for("Nothing waits for you");
    assert_eq!(seen_in(&stage, OFFICE), [Request::WaitForLead]);

    let mut stage = listed(leaderless(true));
    stage.click("Choose another");
    stage.wait_for("Choose a room, 2 waiting in others");
    shows(&stage, &["Waiting for you", "The lead is away"]);
}

#[test]
fn a_takeover_of_another_room_is_only_in_the_bar() {
    let request = cards::takeover(Role::Lead);
    let id = request.id;
    let mut stage = listed(office(|other| other.status.role_requests = vec![request]));
    shows(
        &stage,
        &[
            "Start new leads of the room office on laptop?",
            "Nothing waits for you",
        ],
    );
    hides(&stage, &["Accept for desk"]);
    stage.click("Look at it");
    stage.click("Accept for desk");
    let allow = true;
    assert_eq!(seen_in(&stage, OFFICE), [Request::AnswerRole { id, allow }]);
    assert_eq!(seen_in(&stage, HOME), []);
}

#[test]
fn half_an_answer_is_there_again_until_its_question_has_ended() {
    let mut state = office(|other| other.status.dialogs = vec![cards::question()]);
    state.status.dialogs = vec![cards::questions()];
    let mut stage = listed(state);
    stage.click("PostgreSQL");
    stage.click("Green");
    assert!(enabled(&stage, "Send answer"));
    let kept = stage.folder.path().join("drafts.json");
    stage.reopen();
    assert!(enabled(&stage, "Send answer"), "of the other room");
    shows(&stage, &["Still without an answer: questions 2, 3, 4"]);
    // They end while the window is closed.
    stage.close();
    assert!(kept.exists());
    stage.daemon.as_ref().unwrap().change(|state| {
        cards::close(state, Closed::Terminal);
        state.elsewhere[0].1.status.dialogs.clear();
    });
    stage.reopen();
    shows(&stage, &["Nothing waits for you"]);
    stage.close();
    assert!(!kept.exists());
}

#[test]
fn a_question_says_beforehand_that_it_needs_the_pin() {
    let mut state = cards::with(vec![cards::question()]);
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = listed(state);
    shows(
        &stage,
        &["Choose or write an answer first. Needs your PIN."],
    );
    stage.click("Green");
    shows(&stage, &["in its terminal closes. Needs your PIN."]);
    stage.click("Send answer");
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("Nothing waits for you");
}

#[test]
fn the_last_places_are_one_click_away_and_open_again_after_closing() {
    let mut stage = Stage::new(Some(shared()), SIZE);
    hides(&stage, &["Continue"]);
    write_to_reviewer(&mut stage);
    stage.write("Half a thought");
    stage.reopen();
    shows(&stage, &["Write to Code reviewer"]);
    assert!(stage.holds("Half a thought"));
    stage.ctrl(Key::Num1);
    shows(&stage, &["Continue with Code reviewer on desk, Draft"]);
    stage.reach("Continue with Code reviewer");
    shows(&stage, &["Write to Code reviewer"]);
    // The work of an agent as well.
    stage.ctrl(Key::K);
    stage.write("docs@desk");
    stage.key(Key::Enter);
    let place = stage.folder.path().join("place.json");
    let place = std::fs::read_to_string(place).unwrap();
    assert!(place.contains(r#""view":"Work""#), "{place}");
    stage.reopen();
    hides(&stage, &["Waiting for you"]);
    shows(&stage, &["With others", "Write to docs"]);
    stage.click("Back");
    shows(&stage, &[" agents, "]);
}

#[test]
fn the_work_of_an_agent_is_opened_from_everywhere_and_left_to_there() {
    let mut stage = listed(shared());
    let at_work = ["With others", "Everybody"];
    // From what waits here, whose agent is of this Human.
    stage.click("See the work of Code reviewer on desk");
    shows(&stage, &["With others", "Write to Code reviewer"]);
    stage.click("Back");
    shows(&stage, &["Waiting for you", "Continue with Code reviewer"]);
    // From the row of an agent, and from its conversation.
    stage.ctrl(Key::Num2);
    stage.click_on("API refactor, api-refactor@desk");
    shows(&stage, &["With others", "Write to API refactor"]);
    stage.click("Back");
    shows(&stage, &[" agents, "]);
    write_to_reviewer(&mut stage);
    hides(&stage, &at_work);
    stage.click("See the work of Code reviewer on desk");
    shows(&stage, &["With others"]);
    stage.click("Back");
    hides(&stage, &at_work);
    shows(&stage, &["Write to Code reviewer"]);
}

#[test]
fn the_work_in_another_room_opens_there() {
    let mut stage = listed(office(|other| {
        let text = "Should the report round the numbers?";
        other.status.questions = vec![inbox::question(303, "reports", text)];
    }));
    stage.click_on("See the work of reports on ");
    stage.wait_for("Choose a room, 2 waiting in others");
    stage.wait_for("Write to Monthly reports");
    shows(&stage, &["With others"]);
}

#[test]
fn a_place_of_the_version_before_opens_too() {
    let mut stage = Stage::new(Some(shared()), SIZE);
    let old = format!(
        r#"{{"view":"Conversations","session":"{HOME}","talks":{{"{HOME}":"reviewer@desk"}}}}"#
    );
    stage.close();
    std::fs::write(stage.folder.path().join("place.json"), old).unwrap();
    stage.reopen();
    shows(&stage, &["Write to Code reviewer"]);
    stage.ctrl(Key::Num1);
    shows(&stage, &["Continue with Code reviewer"]);
}

#[test]
fn a_phone_wide_window_has_the_tabs_below_and_one_line_for_what_waits() {
    let mut stage = Stage::new(Some(shared()), PHONE);
    for tab in ["Home, 3 waiting", "Agents", "Messages", "Tasks", "More"] {
        let mut all = stage.window.get_all_by_label_contains(tab);
        assert!(all.any(|node| node.rect().top() > 760.0), "{tab}");
    }
    hides(&stage, &["Look at it"]);
    stage.ctrl(Key::Num2);
    stage.click_on("Look at it");
    shows(&stage, &["Waiting for you"]);
}

#[test]
fn an_answer_of_an_agent_is_new_until_it_was_opened() {
    let mut state = office(|other| {
        let answer = inbox::answer(302, "reports", 4, "November is done.");
        other.history.insert(0, answer);
    });
    let answer = inbox::answer(301, "reviewer", 9, "The login page is fine.");
    state.history.insert(0, answer);
    let read = |stage: &Stage, id| {
        let is_read = |request: &Request| matches!(request, Request::MarkRead { .. });
        seen_in(stage, id).iter().filter(|r| is_read(r)).count()
    };
    let mut stage = listed(state);
    shows(&stage, &["New answers", "2 new answers"]);
    stage.click_on("Code reviewer on desk answered you");
    assert_eq!((read(&stage, HOME), read(&stage, OFFICE)), (1, 0));
    stage.ctrl(Key::Num1);
    shows(&stage, &["1 new answer", "November is done."]);
    stage.click("Mark all as read");
    stage.settle();
    hides(&stage, &["New answers"]);
    assert_eq!((read(&stage, HOME), read(&stage, OFFICE)), (1, 1));
}

#[test]
fn without_the_list_the_shown_room_can_still_be_answered() {
    let mut state = shared();
    let failure = data::failure(inbox::FAILS, "the list cannot be read", "", "");
    state.refuse = Some(failure);
    let mut stage = listed(state);
    shows(&stage, &["Other rooms may have more", "Try again"]);
    stage.daemon.as_ref().unwrap().state.lock().unwrap().refuse = None;
    wait_until_steady(&mut stage);
    stage.click("Allow");
    let decided = |request: &Request| matches!(request, Request::Decide { allow: true, .. });
    assert!(seen_in(&stage, HOME).iter().any(decided));
}

#[test]
fn views_are_found_by_their_former_names() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    for (name, shown) in [
        ("overview", " agents, "),
        ("approvals", "Waiting for you"),
        ("conversations", "Find by name"),
    ] {
        stage.ctrl(Key::K);
        stage.write(name);
        stage.key(Key::Enter);
        shows(&stage, &[shown]);
    }
}

#[test]
fn what_does_not_go_on_is_shown_once_and_leads_to_where_it_is_solved() {
    let mut state = data::busy();
    assert!(support::board::play("tasks", &mut state.status));
    assert!(support::board::play("versions", &mut state.status));
    assert!(support::board::play("versions-later", &mut state.status));
    let mut stage = Stage::new(Some(state), (1280.0, 4_800.0));
    shows(
        &stage,
        &[
            "Needs a look",
            "build-box is offline",
            "laptop has an old murmur",
            "It has 0.4.0, the newest is 0.4.1",
            "is not ready",
        ],
    );
    let stuck = stage.window.get_all_by_label_contains("SHOP-17, ");
    assert_eq!(stuck.count(), 1);
    stage.click_on("is not ready");
    shows(&stage, &["Overview", "It needs a lead"]);
}

#[test]
fn nothing_needs_a_look_where_all_is_well() {
    let mut state = data::busy();
    state.status.machines.retain(|machine| machine.online);
    state.status.settings.lacks.clear();
    let stage = Stage::new(Some(state), (1280.0, 4_800.0));
    assert!(!stage.shows("Needs a look"));
}

#[test]
fn the_way_to_the_map_is_above_what_waits() {
    for count in [0, 1, 7] {
        let mut state = data::busy();
        crowd::ask(&mut state.status, count);
        let mut stage = Stage::new(Some(state), PHONE);
        if count == 0 {
            stage.wait_for("Nothing waits for you");
            hides(&stage, &["Go to the map"]);
            continue;
        }
        stage.wait_for("Go to the map");
        let top = |stage: &Stage, name: &str| stage.window.get_by_label_contains(name).rect().top();
        assert!(top(&stage, "Machine desk") > PHONE.1);
        stage.click_on("Go to the map");
        stage.settle();
        // Its title and the counts are above it.
        let machine = top(&stage, "Machine desk");
        assert!((0.0..260.0).contains(&machine), "{count}: {machine}");
        // The arrow keys go on from there.
        let agent = stage.window.get_by_label_contains("api-refactor@desk, ");
        assert!(agent.is_focused(), "{count}");
    }
}
