use murmur_core::{MachineId, Timestamp};
use murmur_proto::{GuestView, Question};

use super::*;

const ROOM: &str = "r";

fn got(level: ShareLevel, until: Option<u64>) -> ShareInfo {
    ShareInfo {
        human: Some("ann".parse().unwrap()),
        level,
        machines: vec!["desk".parse().unwrap()],
        until,
        trusted: vec![],
    }
}

fn question(sequence: u64) -> Item {
    Item {
        id: EntryId {
            author: MachineId([1; 32]),
            sequence,
        },
        machine: "desk".parse().unwrap(),
        timestamp: Timestamp {
            millis: 5,
            counter: 0,
        },
        event: Event::Question(Question {
            from: "api".parse().unwrap(),
            text: "Which list?".into(),
            why: String::new(),
            options: vec![],
        }),
        state: None,
        reason: None,
        other_human: None,
        by_murmur: false,
        taken_back: false,
        by_guest: None,
    }
}

fn view(state: SharedState) -> SharedView {
    SharedView {
        human: Some("ann".parse().unwrap()),
        machine: "desk".parse().unwrap(),
        state,
    }
}

fn open(questions: Vec<Item>) -> SharedView {
    view(SharedState::Open(Box::new(GuestView {
        machine: "desk".parse().unwrap(),
        level: ShareLevel::View,
        until: None,
        now: 5,
        agents: vec![],
        approvals: vec![],
        questions,
        dialogs: vec![],
        history: vec![],
    })))
}

#[test]
fn the_beginning_and_the_end_of_access_are_told_once() {
    let mut shared = Shared::default();
    assert!(shared.note(ROOM, &[], &[], 1).is_empty());
    let given = [got(ShareLevel::View, Some(9))];
    let told = shared.note(ROOM, &given, &[], 2);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].1, "ann shares agents with you");
    assert!(shared.note(ROOM, &given, &[], 3).is_empty());
    // Another level is news, and so is its end, by itself or by the owner.
    let more = [got(ShareLevel::Full, Some(9))];
    assert!(shared.note(ROOM, &more, &[], 4)[0].2.contains("full"));
    let told = shared.note(ROOM, &more, &[], 9);
    assert!(told[0].1.contains("ended"), "{told:?}");
    assert!(shared.note(ROOM, &[], &[], 10).is_empty());
}

#[test]
fn what_waits_there_is_told_once_and_says_whose_it_is() {
    let given = [got(ShareLevel::View, None)];
    let mut shared = Shared::default();
    // It was there before murmur began to look.
    assert!(
        shared
            .note(ROOM, &given, &[open(vec![question(1)])], 1)
            .is_empty()
    );
    let both = [open(vec![question(1), question(2)])];
    let told = shared.note(ROOM, &given, &both, 2);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, NewsKind::SharedQuestion);
    assert!(told[0].1.contains("ann") && told[0].1.contains("api@desk"));
    // A machine that is away for a moment says nothing twice.
    assert!(
        shared
            .note(ROOM, &given, &[view(SharedState::Away)], 3)
            .is_empty()
    );
    assert!(shared.note(ROOM, &given, &both, 4).is_empty());
}
