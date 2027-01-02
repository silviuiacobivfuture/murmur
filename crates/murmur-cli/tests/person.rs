//! Writing to other people, from the terminal.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::{MachineId, Timestamp};
use murmur_proto::{
    EntryId, HumanInfo, PeopleAsk, PeopleReply, PersonChat, PersonLine, PersonState, Reply,
    Request, Status,
};

fn id(sequence: u64) -> EntryId {
    EntryId {
        author: MachineId::from_bytes([7; 32]),
        sequence,
    }
}

fn line(sequence: u64, is_yours: bool, text: &str) -> PersonLine {
    PersonLine {
        id: id(sequence),
        at: Timestamp {
            millis: NOW,
            counter: 0,
        },
        is_yours,
        machine: label(if is_yours { "desk" } else { "attic" }),
        text: text.into(),
        attachments: Vec::new(),
        reply_to: None,
        state: PersonState::Arrived,
    }
}

fn two_people(chat: PersonChat, machine: &str) -> Status {
    let human = |name, is_you, machine: &str, chat| HumanInfo {
        name: Some(label(name)),
        is_owner: is_you,
        is_you,
        machines: vec![label(machine)],
        chat,
    };
    Status {
        humans: vec![
            human("bo", true, "desk", None),
            human("ann", false, machine, Some(chat)),
        ],
        ..status()
    }
}

fn people(status: Status) -> impl FnMut(&Request) -> Reply + Send + 'static {
    let mut usual = daemon(status, vec![]);
    move |request| match request {
        Request::People(PeopleAsk::Talk { .. }) => Reply::People(PeopleReply::Talk {
            lines: vec![line(2, true, "At ten?"), line(1, false, "Lunch\u{1b}[31m?")],
            more: false,
        }),
        Request::People(PeopleAsk::Write { .. }) => {
            Reply::People(PeopleReply::Written { id: id(3) })
        }
        Request::People(_) => Reply::Done,
        other => usual(other),
    }
}

#[tokio::test]
async fn a_message_goes_to_the_person_and_says_when_it_gets_there() {
    for (chat, machine, says) in [
        (PersonChat::default(), "desk", "shows if they read it"),
        (PersonChat::default(), "attic", "They are not reachable now"),
        (
            PersonChat {
                is_outdated: true,
                ..PersonChat::default()
            },
            "desk",
            "too old to show it",
        ),
    ] {
        let mut world = World::new();
        let line = ["person", "write", "ann", "See you at ten"];
        let exit = world.run(&line, people(two_people(chat, machine))).await;
        assert_eq!(exit, 0, "{}", world.err.text());
        let expected = Request::People(PeopleAsk::Write {
            to: label("ann"),
            text: "See you at ten".into(),
            files: vec![],
            reply_to: None,
        });
        assert_eq!(world.changes(), [expected]);
        assert!(world.out.text().contains(says), "{}", world.out.text());
    }
}

#[tokio::test]
async fn reading_marks_it_as_read_unless_it_is_only_a_peek() {
    let seen = Request::People(PeopleAsk::Seen { with: label("ann") });
    for (line, marks) in [
        (&["person", "read", "ann"][..], true),
        (&["person", "read", "ann", "--peek"], false),
    ] {
        let mut world = World::new();
        let status = two_people(PersonChat::default(), "attic");
        assert_eq!(world.run(line, people(status)).await, 0);
        let shown = world.out.text();
        assert!(shown.find("Lunch").unwrap() < shown.find("At ten?").unwrap());
        // What somebody writes cannot paint the terminal.
        assert!(!shown.contains("\u{1b}[31m"), "{shown:?}");
        assert!(shown.contains("delivered"), "{shown}");
        assert_eq!(world.changes().contains(&seen), marks, "{line:?}");
    }
}

#[tokio::test]
async fn blocking_asks_first_and_says_what_it_means() {
    let status = || two_people(PersonChat::default(), "attic");
    let mut world = World::new();
    world.person(&["n"]);
    let line = ["person", "block", "ann"];
    assert_eq!(world.run(&line, people(status())).await, 4);
    assert_eq!(world.changes(), []);

    let mut world = World::new();
    world.person(&["y"]);
    assert_eq!(world.run(&line, people(status())).await, 0);
    let block = |blocked| {
        Request::People(PeopleAsk::Block {
            who: label("ann"),
            blocked,
        })
    };
    assert_eq!(world.changes(), [block(true)]);
    assert!(world.out.text().contains("murmur person unblock ann"));

    let mut world = World::new();
    let line = ["person", "unblock", "ann"];
    assert_eq!(world.run(&line, people(status())).await, 0);
    assert_eq!(world.changes(), [block(false)]);
}

#[tokio::test]
async fn nothing_is_written_without_words_or_files() {
    let mut world = World::new();
    let status = two_people(PersonChat::default(), "attic");
    let line = ["person", "write", "ann", "  "];
    assert_ne!(world.run(&line, people(status)).await, 0);
    assert_eq!(world.changes(), []);
}
