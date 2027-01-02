//! Chats with other people of the room, apart from those with agents.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{PeopleAsk, PersonState, Request};
use support::{
    look::{SIZE, hides, shows},
    people, persons,
    stage::Stage,
};

const PHONE: (f32, f32) = (390.0, 844.0);

fn chats(size: (f32, f32), texts: &[&str]) -> Stage {
    let mut state = people::shared();
    for text in texts {
        persons::wrote(&mut state.persons, &mut state.status, "bob", text);
    }
    let mut stage = Stage::new(Some(state), size);
    stage.view("Chats");
    stage
}

fn asked(stage: &Stage) -> Vec<PeopleAsk> {
    let seen = stage.seen().into_iter();
    let asked = seen.filter_map(|request| match request {
        Request::People(PeopleAsk::Talk { .. }) => None,
        Request::People(ask) => Some(ask),
        _ => None,
    });
    asked.collect()
}

#[test]
fn a_person_has_an_own_place_and_is_never_taken_for_an_agent() {
    for size in [SIZE, PHONE] {
        let mut stage = chats(size, &["Lunch at ten?"]);
        shows(&stage, &["People", "1 new"]);
        stage.reach("Open the chat with bob, a person, ");
        stage.wait_for("Lunch at ten?");
        shows(
            &stage,
            &["bob is a person. Only you two see this chat. No agent gets it."],
        );
        // What only agents have is not there.
        hides(&stage, &["Let agents work together on this", "Its work"]);
    }
}

#[test]
fn a_message_is_sent_once_and_its_state_is_shown() {
    let mut stage = chats(SIZE, &[]);
    stage.reach("Open the chat with bob, a person, ");
    stage.wait_for("No messages with bob yet");
    stage.write("See you at ten");
    stage.key(Key::Enter);
    stage.wait_for("Not there yet");
    let written: Vec<_> = asked(&stage)
        .into_iter()
        .filter(|ask| matches!(ask, PeopleAsk::Write { .. }))
        .collect();
    assert_eq!(
        written,
        [PeopleAsk::Write {
            to: "bob".parse().unwrap(),
            text: "See you at ten".into(),
            files: vec![],
            reply_to: None,
        }]
    );
    for (state, word) in [
        (PersonState::Arrived, "Delivered"),
        (PersonState::Read, "Read"),
    ] {
        let daemon = stage.daemon.as_ref().unwrap();
        daemon.change(|now| persons::is_now(&mut now.persons, "bob", state));
        stage.wait_for(word);
    }
}

#[test]
fn who_left_the_room_is_said() {
    let mut stage = chats(SIZE, &[]);
    stage.reach("Open the chat with bob, a person, ");
    stage.wait_for("No messages with bob yet");
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.status.humans.retain(|human| human.is_you));
    stage.wait_for("bob is not in this room any more");
}

#[test]
fn blocking_asks_first_and_can_be_taken_back() {
    let mut stage = chats(SIZE, &["Hello"]);
    stage.reach("Open the chat with bob, a person, ");
    stage.click("Block bob");
    shows(&stage, &["they are not told"]);
    stage.click("Block");
    stage.wait_for("Take messages again");
    stage.click("Take messages again");
    stage.wait_until_gone("Take messages again");
    let who = || "bob".parse().unwrap();
    let asked = asked(&stage);
    for blocked in [true, false] {
        let ask = PeopleAsk::Block {
            who: who(),
            blocked,
        };
        assert!(asked.contains(&ask), "{asked:?}");
    }
}
