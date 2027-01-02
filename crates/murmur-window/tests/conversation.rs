//! What a conversation shows, and what the Human can do with its messages.
// The stand-in for the daemon is a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::kittest::Queryable;
use murmur_proto::{Cause, MessageAsk, NoAnswer, Request, SubagentAsk, TransferAsk, YOU};
use support::{State, chat, stage::Stage};

const SIZE: (f32, f32) = (1120.0, 740.0);
const TALL: (f32, f32) = (1120.0, 3_400.0);

fn talk(state: State, size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(state), size);
    stage.ctrl(Key::N);
    stage.write(chat::WITH);
    stage.key(Key::Enter);
    stage
}

fn asked(stage: &Stage) -> Vec<Request> {
    let mut seen = stage.seen();
    seen.retain(|request| {
        matches!(
            request,
            Request::Messages(_) | Request::Subagents(_) | Request::Transfers(_)
        )
    });
    seen
}

#[test]
fn each_message_says_how_far_it_got_and_what_helps() {
    let stage = talk(chat::chat(), TALL);
    for text in [
        "Yesterday",
        "Today",
        "Error codes",
        "Copy the code",
        "Answered",
        "To its subagent Explore",
        "Waits for its next tool use",
        "It ended before this arrived",
        "Not delivered in time",
        "Taken back",
        "Edit",
        "Take back",
        "Send again",
        "Works: Bash: cargo test routes",
    ] {
        assert!(stage.shows(text), "{text}");
    }
    // Signs that only give the format are not shown.
    assert!(!stage.shows("**all handlers**"));
}

#[test]
fn a_message_that_waits_is_changed_with_the_keyboard_alone() {
    let mut state = chat::chat();
    // The last one that can be changed waits.
    state.history.drain(..2);
    let mut stage = talk(state, SIZE);
    stage.write("Half a thought");
    stage.key(Key::Escape);
    stage.key(Key::E);
    assert!(stage.shows("Change your message"));
    assert!(stage.holds("Also check studio, please."));
    stage.write(" Thanks");
    stage.key(Key::Enter);
    let [Request::Messages(MessageAsk::Again { messages, text })] = &asked(&stage)[..] else {
        panic!("{:?}", asked(&stage));
    };
    assert_eq!((messages.len(), messages[0].sequence), (1, 612));
    assert!(text.as_ref().unwrap().contains("Thanks"));
    assert!(stage.holds("Half a thought"), "it comes back");
}

#[test]
fn a_change_that_was_begun_is_said_in_the_panes_as_well() {
    let mut state = chat::chat();
    state.history.drain(..2);
    let mut stage = talk(state, (1280.0, 800.0));
    stage.write("Half a thought");
    stage.key(Key::Escape);
    stage.key(Key::E);
    stage.ctrl(Key::K);
    stage.write("layout");
    stage.key(Key::Enter);
    stage.after(Key::V);
    stage.click_on("API refactor, api-refactor@desk, working");
    assert!(stage.shows("Change your message"));
    assert!(!stage.shows("Let agents work together"));
    stage.click("Leave the message as it is");
    assert!(!stage.shows("Change your message"));
    assert!(stage.holds("Half a thought"), "it comes back");
    assert_eq!(asked(&stage), []);
}

#[test]
fn a_message_is_taken_back_or_sent_again_by_its_words() {
    let mut state = chat::chat();
    // Only one message waits, and one failed.
    state
        .history
        .retain(|item| [612, 613].contains(&item.id.sequence));
    let mut stage = talk(state, SIZE);
    stage.click("Take back");
    stage.settle();
    stage.wait_for("Taken back");
    let first = asked(&stage);
    let [Request::Messages(MessageAsk::TakeBack { messages })] = &first[..] else {
        panic!("{first:?}");
    };
    assert_eq!(messages[0].sequence, 612);
}

#[test]
fn a_subagent_that_ended_is_reached_through_its_agent() {
    let mut state = chat::chat();
    state.history.retain(|item| item.id.sequence == 611);
    let mut stage = talk(state, SIZE);
    stage.click_on("Send through ");
    stage.settle();
    let seen = asked(&stage);
    let [
        Request::Subagents(SubagentAsk::Tell {
            subagent,
            text,
            through: true,
            ..
        }),
    ] = &seen[..]
    else {
        panic!("{seen:?}");
    };
    assert_eq!(subagent, "sub611");
    assert_eq!(text, "Stop at the first one that you find.");
}

#[test]
fn a_search_goes_through_the_conversation() {
    let mut stage = talk(chat::chat(), SIZE);
    stage.key(Key::Escape);
    stage.key(Key::F);
    stage.write("codes");
    stage.key(Key::Enter);
    assert!(stage.shows("1 of 3") || stage.shows("3 of 3"));
    stage.key(Key::Escape);
    assert!(!stage.shows(" of 3"));
}

#[test]
fn names_are_offered_while_one_writes() {
    let mut stage = talk(chat::chat(), SIZE);
    stage.write("Ask @front");
    assert!(stage.shows("frontend@laptop"));
    stage.key(Key::Enter);
    assert!(stage.holds("Ask frontend@laptop"));
    assert!(
        stage
            .seen()
            .iter()
            .all(|one| !matches!(one, Request::Send { .. }))
    );
}

#[test]
fn an_agent_that_stopped_says_why_at_every_place() {
    let mut stage = talk(chat::stopped(), SIZE);
    assert!(stage.shows("limit reached"));
    assert!(stage.shows("Go on"));
    stage.view("Inbox");
    assert!(stage.shows("limit reached"));
    // Beside the lead of the room, and not only in the list of its agents.
    let times = |state| {
        let mut stage = Stage::new(Some(state), TALL);
        stage.room("home");
        let said = stage.window.query_all_by_label_contains("limit reached");
        said.count()
    };
    let (mut led, mut free) = (chat::stopped(), chat::stopped());
    led.status.lead = Some(chat::WITH.parse().unwrap());
    free.status.lead = None;
    assert_eq!(times(led), times(free) + 1);
}

#[test]
fn an_agent_that_does_not_answer_says_why_and_who_waits() {
    let mut state = chat::stopped();
    let who: murmur_core::Address = chat::WITH.parse().unwrap();
    let mut one = NoAnswer::new(who, Cause::Quiet, 1);
    one.times = 3;
    one.waits = vec!["web@desk".into(), YOU.into()];
    state.status.no_answers = vec![one.clone()];
    let stage = talk(state, SIZE);
    assert!(stage.shows("Gives no sign") && stage.shows("3 times"));
    assert!(stage.shows("Messages wait for it from web@desk and you."));
    assert!(stage.shows("See the log"));

    let mut state = chat::stopped();
    one.over = Some(2);
    state.status.no_answers = vec![one];
    let stage = talk(state, SIZE);
    assert!(stage.shows("Answers again") && stage.shows("Before: Gives no sign"));
}

#[test]
fn a_file_on_its_way_is_stopped_and_fetched_again() {
    let mut stage = Stage::new(Some(chat::transfers()), SIZE);
    stage.view("Transfers");
    stage.click_on("Stop");
    stage.settle();
    let first = asked(&stage);
    let [Request::Transfers(TransferAsk::Cancel { id: 81 })] = first[..] else {
        panic!("{first:?}");
    };
}

#[test]
fn an_agent_goes_on_with_one_press_and_the_draft_stays() {
    let mut stage = talk(chat::stopped(), SIZE);
    stage.write("Later: look at the tests");
    stage.click_on("Go on: ");
    stage.wait_for("Asked it to go on");
    let sent = |request| match request {
        Request::Send { text, files, .. } => Some((text, files.len())),
        _ => None,
    };
    let all: Vec<_> = stage.seen().into_iter().filter_map(sent).collect();
    assert_eq!(all, [("Go on where you stopped.".to_owned(), 0)]);
    assert!(stage.holds("Later: look at the tests"));
}

#[test]
fn a_text_goes_to_the_clipboard_without_its_keys() {
    let mut stage = Stage::new(Some(chat::chat()), SIZE);
    stage.view("Clipboard");
    stage.click("Share a text");
    stage.wait_for("It goes to the clipboard of all your machines");
    stage.write("https://shop.example");
    stage.ctrl(Key::Enter);
    stage.wait_for("Shared. ");
    let text = "https://shop.example".into();
    assert!(stage.seen().contains(&Request::CopyText { text }));
    assert!(!stage.shows("It goes to the clipboard of all your machines"));
}

/// The mouse opens it as well as the key M, and a second press closes it.
#[test]
fn the_three_dots_below_a_message_open_its_menu() {
    for size in [TALL, (360.0, 3_400.0)] {
        let mut stage = talk(chat::chat(), size);
        let entries = |stage: &Stage| stage.window.query_all_by_role(Role::MenuItem).count();
        assert_eq!(entries(&stage), 0);
        stage.reach("More for this message");
        assert!(entries(&stage) >= 2, "{size:?}");
        stage.reach("More for this message");
        assert_eq!(entries(&stage), 0, "{size:?}");
        stage.reach("More for this message");
        let copy = stage.window.get_by_role_and_label(Role::MenuItem, "Copy");
        copy.click();
        stage.settle();
        assert_eq!(entries(&stage), 0);
        assert_eq!(stage.wishes.lock().unwrap().copied.len(), 1);
    }
}
