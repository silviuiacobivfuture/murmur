//! The chat with the router, the one agent in no room: it gets what has no address, its
//! chat shows who got what, and the Human can send a message to another agent.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{
    EntryId, Event, Message, Packed, Quick, Request, RouteAsk, RouterState, RouterStep, Sender,
};
use support::{
    State, data,
    inbox::answer,
    look::{SIZE, hides, shows},
    people::{HOME, OFFICE, shared},
    routing::{found, handed},
    stage::Stage,
};

const WORDS: &str = "The search is slow";
const ELSEWHERE: &str = "Who gets it instead?";

fn state(now: RouterState) -> State {
    let mut state = shared();
    state.status.router.state = now;
    state.routing.router = state.status.router.clone();
    state.routing.found = found(false);
    let said = Message {
        from: Sender::User,
        to: "router@desk".parse().unwrap(),
        machine: data::DESK,
        group: None,
        text: "Fix the login".into(),
        attachments: Vec::new(),
        reply_to: None,
        hops: 0,
    };
    let said = data::item(data::DESK, "desk", 901, 9_000, Event::Message(said));
    let step = RouterStep::Handed(handed(said.id, HOME, "docs@desk", "It wrote that page"));
    let step = Event::Routed(Packed::new(&step).unwrap());
    let step = data::item(data::DESK, "desk", 902, 8_000, step);
    state.routing.chat = vec![step, said];
    state
}

fn asks(stage: &Stage, is_it: impl Fn(&RouteAsk) -> bool) -> usize {
    let seen = stage.seen().into_iter();
    seen.filter(|one| matches!(one, Request::Route(ask) if is_it(ask)))
        .count()
}

fn write(stage: &mut Stage) {
    stage.ctrl(Key::N);
    stage.key(Key::Enter);
    stage.write(WORDS);
}

#[test]
fn a_running_router_gets_what_has_no_address() {
    let mut stage = Stage::new(Some(state(RouterState::Here)), SIZE);
    write(&mut stage);
    shows(&stage, &["Your router finds the agent"]);
    stage.key(Key::Enter);
    stage.wait_for("Sent to docs@desk in home");
    shows(&stage, &["Fix the login", "It wrote that page"]);
    let daemon = stage.daemon.as_ref().unwrap().state.clone();
    assert_eq!(daemon.lock().unwrap().routing.said, [WORDS]);
    assert_eq!(asks(&stage, |ask| matches!(ask, RouteAsk::Find { .. })), 0);
}

#[test]
fn whoever_wants_to_see_the_address_first_gets_the_quick_way() {
    for (now, always_ask) in [(RouterState::Here, true), (RouterState::Ready, false)] {
        let mut state = state(now);
        state.routing.always_ask = always_ask;
        let mut stage = Stage::new(Some(state), SIZE);
        write(&mut stage);
        stage.key(Key::Enter);
        stage.wait_for("Nothing was sent yet. Who gets it?");
        assert_eq!(asks(&stage, |ask| matches!(ask, RouteAsk::Say { .. })), 0);
    }
}

#[test]
fn a_message_can_go_to_another_agent() {
    let mut stage = Stage::new(Some(state(RouterState::Here)), SIZE);
    stage.ctrl(Key::K);
    stage.write("open the router");
    stage.key(Key::Enter);
    stage.wait_for("Sent to docs@desk in home");
    stage.click("Send elsewhere");
    stage.wait_for("Send to reports@desk, office");
    stage.click_on("Send to reports@desk, office");
    stage.wait_for("reports@desk has the message now");
    hides(&stage, &[ELSEWHERE]);
    let asked = stage.seen().into_iter().find_map(|one| match one {
        Request::Route(RouteAsk::Elsewhere { message, room, to }) => {
            Some((message.sequence, room, to.to_string()))
        }
        _ => None,
    });
    assert_eq!(
        asked,
        Some((901, OFFICE.to_owned(), "reports@desk".to_owned()))
    );
}

#[test]
fn it_has_its_own_heading_in_chats_only_while_it_is_on() {
    for (now, is_there) in [(RouterState::Off, false), (RouterState::Away, true)] {
        let mut stage = Stage::new(Some(state(now)), SIZE);
        stage.view("Chats");
        assert_eq!(stage.shows("Router, Cannot run"), is_there);
    }
}

#[test]
fn it_is_turned_on_in_the_settings() {
    let mut stage = Stage::new(Some(state(RouterState::Off)), (1120.0, 6_000.0));
    stage.setting("Agents");
    shows(&stage, &["The router is a Claude in no room"]);
    stage.click("Let a router find who gets my messages");
    stage.wait_for("The router is on");
    let turned = asks(&stage, |ask| matches!(ask, RouteAsk::Turn { on: true }));
    assert_eq!(turned, 1);
}

#[test]
fn what_it_asks_back_is_in_the_inbox_until_its_chat_was_open() {
    let mut given = state(RouterState::Here);
    let question = answer(903, "router", 7, "Do you mean the shop or the office?");
    given.routing.chat.insert(0, question.clone());
    let mut stage = Stage::new(Some(given), SIZE);
    stage.view("Inbox");
    stage.wait_for("The router answered you");
    shows(&stage, &["Do you mean the shop or the office?"]);
    stage.click_on("The router answered you");
    stage.wait_for("Write to the router");
    let is_read =
        |one: &Request| matches!(one, Request::MarkRead { answers } if *answers == [question.id]);
    stage.view("Inbox");
    stage.wait_until_gone("The router answered you");
    assert!(stage.seen().iter().any(is_read));
}

#[test]
fn what_took_the_quick_way_is_in_its_chat() {
    let mut given = state(RouterState::Ready);
    let quick = Quick {
        text: "Print the labels".into(),
        files: 2,
        room: OFFICE.into(),
        room_name: "office".parse().unwrap(),
        to: "reports@desk".parse().unwrap(),
        entry: EntryId {
            author: data::DESK,
            sequence: 5,
        },
    };
    let step = Event::Routed(Packed::new(&RouterStep::Quick(quick)).unwrap());
    let step = data::item(data::DESK, "desk", 904, 7_000, step);
    given.routing.chat.insert(0, step);
    let mut stage = Stage::new(Some(given), SIZE);
    stage.ctrl(Key::K);
    stage.write("open the router");
    stage.key(Key::Enter);
    stage.wait_for("Sent to reports@desk in office without the router");
    shows(&stage, &["Print the labels", "2 files"]);
    stage.click_on("Open the chat with reports@desk");
    stage.wait_for("office");
}
