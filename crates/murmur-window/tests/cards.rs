//! Dialogs and devices that signed in: what the Human sees, and what reaches the daemon.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::Duration;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::{Closed, DialogReply, Pick, Request};
use support::{
    State, cards,
    look::{enabled, hides, last, listed, shows, stage, wait_until_steady},
};

#[test]
fn every_question_needs_an_answer_and_what_was_picked_stays() {
    let mut stage = listed(cards::with(vec![cards::questions()]));
    shows(
        &stage,
        &[
            "Frontend: settings page on laptop asks you 4 questions",
            "Question 1 of 4 · Database · choose one",
            "Still without an answer: questions 1, 2, 3, 4.",
        ],
    );
    hides(&stage, &["Send answers"]);
    // One question after the other.
    hides(&stage, &["Question 2 of 4", "Back"]);
    stage.click("SQLite");
    stage.click("PostgreSQL");
    stage.click("Add a note");
    stage.write("Only with a backup");
    stage.click("Next question");
    shows(&stage, &["Question 2 of 4 · Sign-in · choose one or more"]);
    stage.click("With a password");
    stage.click("With a link by e-mail");
    stage.click("Another answer");
    stage.write(" A passkey ");
    stage.click("Next question");
    stage.click("Another answer");
    stage.write("Ask \"Ann\", then");
    shows(&stage, &["Still without an answer: question 4."]);
    stage.click("Next question");
    hides(&stage, &["Next question"]);
    assert!(!enabled(&stage, "Send answers"));
    stage
        .window
        .get_by_label_contains("Your answer: What should")
        .click();
    stage.settle();
    stage.write("Finch");
    // Something else changes meanwhile.
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.status.phones.clear());
    stage.settle();
    assert!(stage.holds("Finch"));
    stage.click("Question 1: Database, has an answer");
    assert!(stage.holds("Only with a backup"));
    // All have an answer now, so it can be sent from here as well.
    assert!(enabled(&stage, "Send answers"));
    wait_until_steady(&mut stage);
    stage.click("Send answers");
    let pick = |options: &[u8], other: &str, notes: &str| Pick {
        options: options.into(),
        other: other.into(),
        notes: notes.into(),
    };
    let expected = Request::AnswerDialog {
        dialog: cards::questions().id,
        reply: DialogReply::Picks(vec![
            pick(&[1], "", "Only with a backup"),
            pick(&[0, 1], "A passkey", ""),
            pick(&[], "Ask \"Ann\", then", ""),
            pick(&[], "Finch", ""),
        ]),
    };
    assert_eq!(last(&stage), Some(expected));
    shows(&stage, &["Answered Frontend: settings page"]);
    // The Human's own answer does not come back as news.
    hides(&stage, &["Settled", "Question 1 of 4"]);
    stage.wait_for("You answered here: ");
}

#[test]
fn an_answer_from_the_terminal_ends_it_and_says_what_became_of_the_draft() {
    let mut stage = listed(cards::with(vec![cards::question()]));
    stage.click("Green");
    let close = |state: &mut State| cards::close(state, Closed::Terminal);
    stage.daemon.as_ref().unwrap().change(close);
    stage.wait_for("It was answered in the terminal. What you chose here was not sent.");
    shows(
        &stage,
        &["Settled: Frontend: settings page on laptop asks you a question"],
    );
    stage.click("OK");
    hides(&stage, &["Settled"]);
    shows(&stage, &["Nothing waits for you"]);
}

#[test]
fn right_after_a_card_vanished_a_click_does_nothing() {
    let first = cards::permission(1, "ls", false);
    let second = cards::permission(2, "rm -r build", false);
    let mut stage = listed(cards::with(vec![first.clone(), second.clone()]));
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.status.dialogs.retain(|item| item.id == second.id));
    while stage.window.query_all_by_label("Allow once").count() > 1 {
        std::thread::sleep(Duration::from_millis(5));
        stage.window.step();
    }
    stage.window.get_by_label("Allow once").click();
    stage.window.step();
    stage.window.step();
    wait_until_steady(&mut stage);
    assert_eq!(last(&stage), None);
    stage.click("Allow once");
    let expected = Request::AnswerDialog {
        dialog: second.id,
        reply: DialogReply::Allow(true),
    };
    assert_eq!(last(&stage), Some(expected));
}

#[test]
fn a_permission_shows_everything_or_warns_before_the_button() {
    let mut stage = listed(cards::with(vec![cards::permission(
        1,
        cards::COMMAND,
        false,
    )]));
    shows(
        &stage,
        &[
            "wants to run a command",
            "The whole command:",
            "restart releases.service",
            "It happens now on laptop, this one time.",
            "murmur tells the agent",
            "within 10 minutes, murmur denies it",
        ],
    );
    hides(
        &stage,
        &["You do not see everything", "invisible characters", "PIN."],
    );
    stage.click("Deny");
    let denied = DialogReply::Allow(false);
    assert!(matches!(last(&stage), Some(Request::AnswerDialog { reply, .. }) if reply == denied));
    shows(&stage, &["Denied it to Frontend: settings page"]);

    let mut state = cards::with(vec![cards::trick()]);
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = listed(state);
    shows(
        &stage,
        &["Only a part of the command, 42 lines:", "Needs your PIN."],
    );
    hides(&stage, &["Allow once", "\u{202e}"]);
    let top = |text: &str| stage.window.get_by_label_contains(text).rect().top();
    let allow = top("Allow anyway");
    assert!(top("invisible characters") < allow && top("You do not see everything") < allow);
    stage.click("Allow anyway");
    shows(&stage, &["Enter your PIN"]);
    stage.write("4711");
    stage.key(Key::Enter);
    // It is unlocked first and asked again then, which can take a moment.
    stage.wait_for("Allowed it for Frontend: settings page");
    // The window reads again once it is unlocked, so this may not be the last.
    let seen = stage.seen();
    let answers = seen.iter().filter_map(|request| match request {
        Request::AnswerDialog { reply, .. } => Some(reply),
        _ => None,
    });
    let answers: Vec<_> = answers.collect();
    let allowed = |reply: &&DialogReply| **reply == DialogReply::Allow(true);
    assert!(
        !answers.is_empty() && answers.iter().all(allowed),
        "{seen:?}"
    );
}

/// Somebody knows the password, so ending the device alone is not enough.
#[test]
fn a_device_of_a_stranger_is_ended_and_the_password_is_next() {
    let mut stage = stage(cards::with_device(), Key::Num6);
    stage.click_on("tablet signed in on the page");
    shows(
        &stage,
        &["at the address of laptop", "It came from 100.64.0.77"],
    );
    stage.click("That was not me");
    let phone = cards::signed_in().name;
    assert_eq!(last(&stage), Some(Request::RevokePhone { phone }));
    shows(&stage, &["tablet is signed out", "Password and machines"]);
    hides(&stage, &["tablet signed in on the page"]);
}

/// Another screen answered it.
#[test]
fn the_question_about_a_device_closes_by_itself() {
    let mut stage = stage(cards::with_device(), Key::Num6);
    stage.click_on("tablet signed in on the page");
    shows(&stage, &["That was me"]);
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.status.roles.page.as_mut().unwrap().new.clear());
    stage.settle();
    hides(&stage, &["That was me", "signed in on the page"]);
}

#[test]
fn what_waits_is_above_every_other_view() {
    let mut state = cards::away(false, None);
    cards::add_device(&mut state.status);
    let mut stage = stage(state, Key::Num2);
    shows(&stage, &["This room has no lead. Answer"]);
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| {
        state.status.dialogs = vec![cards::question(), cards::permission(9, "ls", false)];
    });
    // The permission first, because it ends by itself.
    stage.wait_for("wants to run a command");
    hides(&stage, &["asks you a question"]);
    stage.settle();
    shows(&stage, &["2 more in the Inbox"]);
    stage.click_on("run a command. Answer");
    shows(
        &stage,
        &["asks you a question", "This room has no lead", "3 waiting"],
    );
}
