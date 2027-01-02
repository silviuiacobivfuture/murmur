//! The Inbox: the groups and their choice, the questions of Claude by mouse and by keys,
//! one card at a time on a small window, and what was answered.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{
    Event, Key, Modifiers, TouchDeviceId, TouchId, TouchPhase, accesskit::Role as Kind, pos2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use murmur_proto::{Closed, Delivery, DialogReply, Event as Logged, Pick, Request, Role};
use support::{
    State, board, cards, crowd, data, inbox,
    look::{hides, last, listed, shows, wait_until_steady},
    people::shared,
    stage::Stage,
};

const PHONE: (f32, f32) = (390.0, 844.0);

fn pick(options: &[u8], other: &str, notes: &str) -> Pick {
    Pick {
        options: options.into(),
        other: other.into(),
        notes: notes.into(),
    }
}

fn sent(stage: &Stage) -> Option<Vec<Pick>> {
    match last(stage) {
        Some(Request::AnswerDialog {
            reply: DialogReply::Picks(picks),
            ..
        }) => Some(picks),
        _ => None,
    }
}

fn marked(stage: &Stage) -> String {
    let all = stage.window.query_all_by_role(Kind::Group);
    let one = all.rev().find(|node| node.is_focused());
    one.and_then(|node| node.accesskit_node().label())
        .unwrap_or_default()
}

/// Something in every group, and in two rooms and on two machines.
fn full() -> State {
    let mut state = shared();
    assert!(board::play("tasks", &mut state.status));
    state.status.dialogs = vec![cards::question(), cards::permission(9, "ls", false)];
    state.status.role_requests = vec![cards::takeover(Role::Main)];
    let text = "Should the report round the numbers?";
    state.elsewhere[0].1.status.questions = vec![inbox::question(303, "reports", text)];
    state
}

fn top(stage: &Stage, text: &str) -> f32 {
    let mut all = stage.window.get_all_by_label_contains(text);
    all.next_back().unwrap().rect().top()
}

#[test]
fn what_waits_is_in_groups_and_claude_is_first() {
    let mut stage = Stage::new(Some(full()), (1280.0, 5_000.0));
    stage.click_on("Show ");
    let abouts = [
        "Choose an answer or write one.",
        "murmur denies it after 10 minutes.",
        "They go on only if you allow them.",
        "What somebody wants to change",
        "Needs a look",
    ];
    for two in abouts.windows(2) {
        assert!(top(&stage, two[0]) < top(&stage, two[1]), "{two:?}");
    }
    shows(
        &stage,
        &[
            "stands still for 2 min",
            "About 8 min are left.",
            "Make laptop the main machine?",
        ],
    );
}

#[test]
fn a_group_a_room_and_a_machine_can_be_chosen() {
    let mut stage = Stage::new(Some(full()), (1280.0, 5_000.0));
    shows(&stage, &["Claude asks 2", "Permissions 1", "Changes "]);
    stage.click("Claude asks 2");
    shows(&stage, &["Which colour?", "round the numbers?"]);
    hides(&stage, &["Allow once", "Needs a look", "Accept for desk"]);
    // Each count respects the other choices.
    stage.pick("Of which room", "office 1");
    shows(&stage, &["Claude asks 1", "round the numbers?"]);
    hides(&stage, &["Which colour?"]);
    // A choice that nothing is left of ends by itself.
    stage.click("Round them");
    stage.wait_for("Which colour?");
    shows(&stage, &["You answered here: Round them"]);
}

#[test]
fn claude_is_answered_with_the_keys_alone() {
    let mut stage = listed(cards::with(vec![cards::questions()]));
    wait_until_steady(&mut stage);
    // Until a card is marked, a number opens a view.
    stage.key(Key::Num2);
    hides(&stage, &["Which database"]);
    stage.key(Key::Num1);
    stage.key(Key::J);
    assert!(marked(&stage).contains("asks you 4 questions"));
    // Without an answer Enter does not go on, it goes to the first choice.
    stage.key(Key::Num2);
    stage.key(Key::Enter);
    shows(&stage, &["Question 2 of 4"]);
    // Several, and one of them taken away again.
    stage.key(Key::Num1);
    stage.key(Key::Num2);
    stage.key(Key::Num3);
    stage.key(Key::Num1);
    wait_until_steady(&mut stage);
    stage.key(Key::Enter);
    shows(&stage, &["Question 3 of 4"]);
    // The last number is for words of one's own, where the numbers are text.
    stage.key(Key::Num3);
    stage.settle();
    stage.write("Ask Ann in 2");
    stage.press(Modifiers::SHIFT, Key::Enter);
    stage.write("days");
    shows(&stage, &["Question 3 of 4"]);
    wait_until_steady(&mut stage);
    stage.key(Key::Enter);
    shows(&stage, &["Question 4 of 4"]);
    // No choices here, so Enter goes to the field.
    wait_until_steady(&mut stage);
    stage.key(Key::Enter);
    stage.settle();
    stage.write("Finch");
    assert_eq!(sent(&stage), None);
    wait_until_steady(&mut stage);
    stage.key(Key::Enter);
    stage.wait_for("Nothing waits for you");
    let expected = vec![
        pick(&[1], "", ""),
        pick(&[1, 2], "", ""),
        pick(&[], "Ask Ann in 2\ndays", ""),
        pick(&[], "Finch", ""),
    ];
    assert_eq!(sent(&stage), Some(expected));
}

#[test]
fn enter_comes_back_to_a_question_that_was_left_out() {
    let mut stage = listed(cards::with(vec![cards::questions()]));
    stage.click("Question 4: Name");
    stage
        .window
        .get_by_label_contains("Your answer: What should")
        .click();
    stage.settle();
    stage.write("Finch");
    wait_until_steady(&mut stage);
    stage.key(Key::Enter);
    shows(&stage, &["Question 1 of 4"]);
    assert_eq!(sent(&stage), None);
}

#[test]
fn a_press_right_after_another_question_does_not_send() {
    let mut stage = listed(cards::with(vec![cards::question()]));
    wait_until_steady(&mut stage);
    stage.key(Key::J);
    stage.key(Key::Num2);
    stage.key(Key::Enter);
    stage.wait_for("Nothing waits for you");
    assert_eq!(sent(&stage), Some(vec![pick(&[1], "", "")]));
    shows(&stage, &["Answered", "You answered here: Green"]);
}

#[test]
fn what_was_answered_stays_with_who_did_it() {
    let dialogs = vec![
        cards::question(),
        cards::permission(9, "ls", false),
        cards::permission(10, "cat notes", false),
    ];
    let mut stage = listed(cards::with(dialogs));
    hides(&stage, &["They stay here for 10 minutes."]);
    wait_until_steady(&mut stage);
    stage.click("Deny");
    wait_until_steady(&mut stage);
    stage.click("Allow once");
    stage.wait_for("Allowed once here");
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| cards::close(state, Closed::Terminal));
    stage.wait_for("Answered in its terminal");
    shows(
        &stage,
        &[
            "Nothing waits for you",
            "All that needs an answer from you comes here",
            "They stay here for 10 minutes.",
            "Denied here",
        ],
    );
    // Nothing was begun here, so no card has to say that it ended.
    hides(&stage, &["Settled:"]);
    // It leads to the agent.
    stage.click_on("asks you a question: Answered in its terminal");
    shows(&stage, &["Write to Frontend: settings page"]);
}

#[test]
fn messages_say_who_decided_about_them_and_where() {
    let mut stage = listed(data::busy());
    let item = data::busy().status.approvals.remove(0);
    let (id, daemon) = (item.id, stage.daemon.as_ref().unwrap());
    daemon.change(|state| {
        state.status.approvals.retain(|one| one.id != id);
        let decision = Logged::Decision {
            message: id,
            allow: false,
        };
        let entry = data::item(data::LAPTOP, "laptop", 950, 0, decision);
        state.history.insert(0, entry);
    });
    stage.wait_for("Denied by you on laptop");
    // Without a word about it, only its own machine is known.
    let item = data::busy().status.approvals.remove(1);
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| {
        state.status.approvals.clear();
        let mut item = item;
        item.state = Some(Delivery::Rejected);
        let known = state.history.iter().position(|one| one.id == item.id);
        known.map(|place| state.history.remove(place));
        state.history.insert(0, item);
    });
    stage.wait_for("Nothing waits for you");
    shows(&stage, &["Answered"]);
}

#[test]
fn a_wide_window_shows_eight_and_goes_from_one_to_the_next() {
    let mut state = data::busy();
    crowd::ask(&mut state.status, 12);
    let mut stage = Stage::new(Some(state), (1280.0, 9_000.0));
    stage.wait_for("waiting");
    let cards = |stage: &Stage| {
        let all = stage.window.query_all_by_role(Kind::Group);
        let label = |node: egui_kittest::Node<'_>| node.accesskit_node().label();
        let asks = all.filter_map(label);
        asks.filter(|name| name.contains("to message") || name.contains("asks"))
            .count()
    };
    assert_eq!(cards(&stage), 8);
    for _ in 0..8 {
        stage.click("Next");
    }
    assert_eq!(cards(&stage), 8);
    stage.click("Next");
    assert!(cards(&stage) > 8);
}

/// A finger that goes from one place to another.
fn swipe(stage: &mut Stage, by: f32) {
    let from = pos2(200.0, 420.0);
    for (phase, pos) in [
        (TouchPhase::Start, from),
        (TouchPhase::End, pos2(from.x + by, from.y + 10.0)),
    ] {
        stage.window.event(Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(1),
            phase,
            pos,
            force: None,
        });
        stage.window.step();
    }
    stage.settle();
}

#[test]
fn a_small_window_shows_one_card_at_a_time() {
    let dialogs = vec![cards::question(), cards::permission(9, "ls", false)];
    let mut stage = Stage::new(Some(cards::with(dialogs)), PHONE);
    stage.wait_for("1 of 2");
    shows(&stage, &["Which colour?"]);
    hides(&stage, &["Allow once"]);
    stage.click("Next");
    shows(&stage, &["2 of 2", "Allow once"]);
    hides(&stage, &["Which colour?"]);
    // A finger to the side does the same, and so do the keys.
    swipe(&mut stage, 120.0);
    shows(&stage, &["1 of 2", "Which colour?"]);
    swipe(&mut stage, 120.0);
    shows(&stage, &["1 of 2"]);
    swipe(&mut stage, -120.0);
    shows(&stage, &["2 of 2"]);
    stage.key(Key::K);
    shows(&stage, &["1 of 2"]);
    // A new one does not take the place of the one on screen.
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.status.dialogs.insert(0, cards::questions()));
    stage.wait_for(" of 3");
    shows(&stage, &["Which colour?"]);
    // After an answer the next one comes by itself.
    stage.reach("Green");
    wait_until_steady(&mut stage);
    stage.reach("Send answer");
    stage.wait_for(" of 2");
    shows(&stage, &["asks you 4 questions"]);
    hides(&stage, &["Which colour?"]);
}

#[test]
fn the_line_above_other_views_leads_to_the_card_itself() {
    let dialogs = vec![cards::question(), cards::permission(9, "ls", false)];
    for size in [PHONE, (1280.0, 2_000.0)] {
        let mut stage = Stage::new(Some(cards::with(dialogs.clone())), size);
        stage.wait_for("waiting");
        stage.view("Agents");
        stage.click_on("run a command. Answer");
        // The permission is the most urgent, and not the first in the Inbox.
        shows(&stage, &["Allow once"]);
        assert!(marked(&stage).contains("wants to run a command"));
    }
}

#[test]
fn the_list_of_keys_tells_of_the_numbers() {
    let mut stage = listed(cards::with(vec![cards::question()]));
    stage.key(Key::F1);
    shows(&stage, &["At a question of Claude: choose"]);
}

/// The ring of the marked card goes with the first press, which still counts.
#[test]
fn the_first_press_after_a_key_counts() {
    let mut stage = listed(cards::with(vec![cards::question(), cards::questions()]));
    wait_until_steady(&mut stage);
    stage.key(Key::J);
    stage.click("PostgreSQL");
    shows(&stage, &["Still without an answer: questions 2, 3, 4."]);
}
