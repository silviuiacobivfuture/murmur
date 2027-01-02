//! A room of somebody else: what a guest sees and can do at each level.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::{
    DialogReply, GuestAct, GuestAnswer, GuestAsk, Request, ShareAsk, ShareLevel, ShareRefusal,
    SharedState,
};
use support::{
    State, data,
    look::{SIZE, enabled, hides, seen_in, shows},
    people::OFFICE,
    shares::{self, guest},
    stage::Stage,
};

const PHONE: (f32, f32) = (390.0, 844.0);

fn stage(state: State) -> Stage {
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Inbox");
    stage
}

fn room_of_ann(stage: &mut Stage) {
    stage.view("Rooms");
    stage.reach("Open the Room of ann, ");
}

fn change(stage: &Stage, change: impl FnOnce(&mut shares::Shares)) {
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| change(&mut state.elsewhere[0].1.shares));
}

/// Waits until so much was answered, its card is gone and the others rest again.
fn next(stage: &mut Stage, count: usize, card: &str) {
    let start = Instant::now();
    while asked(stage).len() < count || stage.shows(card) {
        assert!(start.elapsed() < Duration::from_secs(30), "{card:?} stays");
        std::thread::sleep(Duration::from_millis(10));
        stage.window.step();
    }
    std::thread::sleep(Duration::from_millis(700));
    stage.settle();
}

/// All that was asked as a guest.
fn asked(stage: &Stage) -> Vec<GuestAct> {
    let acts = seen_in(stage, OFFICE).into_iter();
    let acts = acts.filter_map(|request| match request {
        Request::Share(ShareAsk::Guest {
            guest: GuestAsk::Act(act),
            machine,
        }) => {
            assert_eq!(machine.as_str(), "laptop");
            Some(act)
        }
        _ => None,
    });
    acts.collect()
}

#[test]
fn who_can_only_view_has_nothing_to_press() {
    let mut stage = stage(guest(ShareLevel::View));
    stage.wait_for("In shared rooms");
    shows(
        &stage,
        &[
            "Nothing waits for you",
            "For ann, room office",
            "ann decides",
            "Answers to choose from: Yes · No",
            "npm run release",
        ],
    );
    for name in ["Allow once", "Allow", "Deny", "Answer", "Send answer"] {
        assert!(stage.window.query_by_label(name).is_none(), "{name}");
    }
    room_of_ann(&mut stage);
    shows(&stage, &["You can only view, 7 h 5", "Waits for ann"]);
    stage.reach("Open docs, ");
    shows(
        &stage,
        &["You can only view. ann writes, answers and decides."],
    );
    hides(&stage, &["More for docs@laptop", "Message to docs@laptop"]);
    // Nothing of that was tried.
    assert!(asked(&stage).is_empty());
}

#[test]
fn a_guest_answers_every_kind_of_card() {
    let mut stage = stage(guest(ShareLevel::Answer));
    stage.wait_for("In shared rooms");
    hides(&stage, &["Nothing waits for you"]);
    shows(&stage, &["Inbox, 4 waiting"]);
    stage.click("Allow once");
    next(&mut stage, 1, "npm run release");
    stage.tick("Austria");
    stage.click("Send answer");
    next(&mut stage, 2, "Which price list is the right one?");
    stage.click("Yes");
    next(&mut stage, 3, "Do I publish the page today?");
    stage.click("Deny");
    stage.wait_for("Denied the message from docs@laptop");
    let all = asked(&stage);
    assert!(
        matches!(
            &all[..],
            [
                GuestAct::Dialog { reply: DialogReply::Allow(true), .. },
                GuestAct::Dialog { reply: DialogReply::Picks(_), .. },
                GuestAct::Reply { text, .. },
                GuestAct::Decide { allow: false, .. },
            ] if text == "Yes"
        ),
        "{all:?}"
    );
    stage.wait_for("Nothing waits for you");
}

#[test]
fn one_key_only_goes_to_a_button_at_somebody_else() {
    let mut stage = stage(guest(ShareLevel::Answer));
    stage.wait_for("Allow once");
    // Two lines of murmur come first.
    for _ in 0..3 {
        stage.key(Key::J);
    }
    stage.key(Key::A);
    stage.settle();
    assert!(asked(&stage).is_empty());
    stage.key(Key::Enter);
    stage.wait_for("Allowed it for api on laptop");
    assert_eq!(asked(&stage).len(), 1);
}

#[test]
fn full_access_writes_and_keeps_what_was_refused() {
    let mut stage = stage(guest(ShareLevel::Full));
    room_of_ann(&mut stage);
    stage.reach("Open docs, ");
    let field = "Message to docs@laptop, for ann";
    stage.window.get_by_label(field).click();
    stage.settle();
    stage.write("Use the new list");
    stage.key(Key::Enter);
    stage.wait_for("Sent to docs@laptop");
    assert!(!stage.holds("Use the new list"));
    assert!(
        matches!(&asked(&stage)[..], [GuestAct::Write { text, .. }] if text == "Use the new list")
    );
    shows(&stage, &["You, for ann"]);

    let refused = GuestAnswer::Refused(ShareRefusal::Level(ShareLevel::Full));
    change(&stage, |shares| shares.answer = Some(refused));
    stage.write("And the old one");
    stage.key(Key::Enter);
    stage.wait_for("docs@laptop did not get your message. Your text is kept");
    assert!(stage.holds("And the old one"));

    // After the end it is shown until the Human does not want it any more.
    change(&stage, |shares| *shares = Default::default());
    stage.wait_for("Access ended");
    stage.settle();
    shows(
        &stage,
        &[
            "This was not sent. Your text is kept here",
            "And the old one",
        ],
    );
    assert!(!enabled(&stage, "OK"));
    stage.click("Discard it");
    stage.click("OK");
    stage.view("Rooms");
    hides(&stage, &["Room of ann", "In shared rooms"]);
}

#[test]
fn what_needs_the_owner_waits_for_them() {
    let mut stage = stage(guest(ShareLevel::Full));
    room_of_ann(&mut stage);
    stage.reach("Open docs, ");
    stage.act("More for docs@laptop", "Change the policy");
    shows(&stage, &["ann must say yes first.", "ann or you approve"]);
    stage.click("Auto");
    stage.wait_for("ann must say yes first. Nothing was done yet");
    shows(
        &stage,
        &["Waits for ann", "Make a policy less strict: only ann"],
    );
    stage.reach("Hide: Policy of docs@laptop: Auto");
    hides(&stage, &["Make a policy less strict: only ann"]);

    stage.act("More for docs@laptop", "Stop");
    shows(&stage, &["ann sees that you did it"]);
    stage.click("Stop");
    stage.wait_for("Stopped docs@laptop");
    stage.act("More for docs@laptop", "Rename");
    stage.press(eframe::egui::Modifiers::COMMAND, Key::A);
    stage.write("pages");
    stage.key(Key::Enter);
    stage.wait_for("Renamed docs@laptop to pages");
    stage.wait_for("docs@laptop is not there any more");
}

#[test]
fn a_machine_that_is_away_is_said_and_comes_back() {
    let mut state = guest(ShareLevel::Full);
    state.elsewhere[0].1.shares.views[0].state = SharedState::Away;
    let mut stage = stage(state);
    room_of_ann(&mut stage);
    shows(
        &stage,
        &["laptop cannot be reached now. You can see and do nothing there until it is back."],
    );
    change(&stage, |shares| {
        shares::borrow(shares, "ann", ShareLevel::Full)
    });
    stage.wait_for("Agents of ann");
    hides(&stage, &["cannot be reached now"]);
}

#[test]
fn nothing_is_shown_before_the_human_logged_in() {
    let mut state = guest(ShareLevel::Answer);
    shares::veil(&mut state);
    let mut stage = stage(state);
    stage.wait_for("Log in to see it");
    hides(&stage, &["Allow once", "asks ann", "Nothing waits for you"]);
    room_of_ann(&mut stage);
    shows(&stage, &["Log in to see it", "Agents of ann"]);
    hides(&stage, &["Latest messages", "Allow once"]);
    change(&stage, |shares| {
        shares::borrow(shares, "ann", ShareLevel::Answer)
    });
    stage.click("Log in");
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.wait_for("Latest messages");
    hides(&stage, &["Log in to see it"]);
}

#[test]
fn nobody_allows_their_own_message_below_full_access() {
    let mut state = guest(ShareLevel::Answer);
    shares::from_dan(&mut state);
    let mut one = stage(state);
    one.wait_for("You or your agent wrote this message, so only ann can allow it.");
    assert!(one.window.query_by_label("Allow").is_none());
    assert!(enabled(&one, "Deny"));
    let mut state = guest(ShareLevel::Full);
    shares::from_dan(&mut state);
    let mut all = stage(state);
    all.wait_for("In shared rooms");
    assert!(enabled(&all, "Allow"));
}

#[test]
fn older_messages_come_from_the_other_machine() {
    let mut stage = stage(guest(ShareLevel::View));
    room_of_ann(&mut stage);
    // First what is known already, then a page of the machine.
    for _ in 0..4 {
        stage.reach("Show older messages");
    }
    stage.wait_for("docs@laptop");
    for _ in 0..3 {
        if !stage.shows("This is the beginning.") {
            stage.reach("Show older messages");
        }
    }
    stage.wait_for("This is the beginning.");
}

#[test]
fn a_phone_shows_the_same() {
    let mut stage = Stage::new(Some(guest(ShareLevel::Full)), PHONE);
    stage.view("Chats");
    shows(&stage, &["In shared rooms", "Room of ann"]);
    stage.reach("Open the Room of ann, ");
    shows(&stage, &["Full access, 7 h 5", "Waits for you and ann"]);
    stage.key(Key::Escape);
    stage.wait_for("In shared rooms");
}
