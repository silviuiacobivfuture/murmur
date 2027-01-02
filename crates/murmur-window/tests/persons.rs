//! Chats with other people of the room, apart from those with agents.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::{AroundAsk, PeopleAsk, PersonState, Request};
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

#[test]
fn a_wish_is_shown_and_refused_with_a_reason() {
    let mut state = people::shared();
    persons::wish(&mut state.persons, "bob", "to check my plan");
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Rooms");
    stage.reach("Open home, ");
    stage.reach("Open People: ");
    stage.wait_for("bob asked you for an agent");
    shows(&stage, &["For: to check my plan", "Waits for an answer"]);
    stage.reach("Say no");
    stage.write("All are busy");
    // Behind the sheet is the button that opened it.
    let sheet = "Why not? You can leave it empty";
    shows(&stage, &[sheet]);
    stage
        .window
        .get_all_by_label("Say no")
        .last()
        .unwrap()
        .click();
    stage.settle();
    stage.wait_for("Answer: All are busy");
    let asked = asked(&stage);
    let is_no =
        |ask: &PeopleAsk| matches!(ask, PeopleAsk::Refuse { why, .. } if why == "All are busy");
    assert!(asked.iter().any(is_no), "{asked:?}");
}

#[test]
fn the_end_of_a_lent_agent_asks_first() {
    let mut state = people::shared();
    persons::wish(&mut state.persons, "bob", "to check my plan");
    let lent = &mut state.persons.wishes[0];
    lent.state = murmur_proto::WishState::Lent;
    lent.agent = Some("reviewer@desk".parse().unwrap());
    lent.level = Some(murmur_proto::ShareLevel::View);
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Rooms");
    stage.reach("Open home, ");
    stage.reach("Open People: ");
    stage.wait_for("bob asked you for an agent");
    stage.reach("End");
    shows(
        &stage,
        &[
            "End the access of bob to reviewer@desk?",
            "bob cannot write to reviewer@desk any more",
            "To have it again, ask for it again",
        ],
    );
    let is_end = |ask: &PeopleAsk| matches!(ask, PeopleAsk::End { .. });
    assert!(!asked(&stage).iter().any(is_end));
    stage.click("End access now");
    stage.settle();
    assert!(asked(&stage).iter().any(is_end));
}

fn near(stage: &mut Stage) {
    stage.view("Rooms");
    stage.wait_for("People on your net");
}

#[test]
fn nobody_is_shown_on_the_net_before_what_they_see_was_said() {
    let mut stage = Stage::new(Some(people::shared()), SIZE);
    near(&mut stage);
    stage.wait_for("Nobody sees you. ");
    stage.reach("People on my net can find me: it is off. Turn on");
    shows(
        &stage,
        &["They see no agent, no machine name and no message."],
    );
    let shown = |ask: &PeopleAsk| {
        matches!(
            ask,
            PeopleAsk::Around(AroundAsk::FindMe { .. } | AroundAsk::ShowRoom { .. })
        )
    };
    assert!(!asked(&stage).iter().any(shown));
}

#[test]
fn a_room_on_the_net_is_asked_for_with_a_reason() {
    let mut state = people::shared();
    state.persons.near.people.push(persons::near::person());
    let mut stage = Stage::new(Some(state), SIZE);
    near(&mut stage);
    stage.reach("Look for people and rooms");
    stage.wait_for("cleo@shop.example");
    shows(
        &stage,
        &["Plans for the garden", "1 other computer shows nothing."],
    );
    stage.reach("Ask to join garden");
    shows(&stage, &["Why do you want to join?"]);
    let joins = |ask: &PeopleAsk| matches!(ask, PeopleAsk::Around(AroundAsk::AskJoin { .. }));
    // Without a reason nothing is sent.
    assert!(!asked(&stage).iter().any(joins));
}
