//! The kinds of entries that are new since 0.4.0: whether they stay, who sees them,
//! and those that the Human's lists and notices need.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office::*, *};
use murmur_core::{Entry, Timestamp, VersionVector};
use murmur_engine::Engine;
use murmur_proto::{
    AgentRef, Author, Change, EntryId, Event, Message, Packed, Passage, Refused, RoomPatch, Sender,
    Talk, TaskAct, TaskEntry, TaskId, TeamPatch, UpdateAnswer, encode,
};

fn message(seed: u8) -> Event {
    Event::Message(Message {
        from: Sender::User,
        to: "one@alpha".parse().unwrap(),
        machine: key(seed).id(),
        group: None,
        text: "hi".into(),
        attachments: vec![],
        reply_to: None,
        hops: 0,
    })
}

fn to_subagent(seed: u8) -> Event {
    let Event::Message(message) = message(seed) else {
        panic!("no message");
    };
    Event::ToSubagent {
        message,
        subagent: Packed::raw("{}".into()),
    }
}

fn later(event: &Event) -> Event {
    Event::Later {
        since: "0.4.0".into(),
        event: encode(event).unwrap(),
    }
}

/// With whether it stays for good, and whether other Humans see it.
fn kinds() -> Vec<(Event, bool, bool)> {
    let machine = key(1).id();
    let api = AgentRef {
        machine,
        agent: "api".parse().unwrap(),
    };
    let request = EntryId {
        author: machine,
        sequence: 1,
    };
    let team = || "shop".parse().unwrap();
    let act = TaskEntry {
        free: false,
        by: Author::Human,
        saw: None,
        sure: false,
        after: None,
        murmur: false,
        text: None,
        act: TaskAct::Accept {
            task: TaskId::New(request),
        },
    };
    let change = Change::Lead { agent: api.clone() };
    vec![
        (Event::TakenBack { message: request }, false, false),
        (
            Event::TeamSet {
                team: team(),
                by: Author::Human,
                patch: Packed::new(&TeamPatch::default()).unwrap(),
            },
            true,
            true,
        ),
        (
            Event::RoomSet {
                by: Author::Human,
                patch: Packed::new(&RoomPatch::default()).unwrap(),
            },
            true,
            true,
        ),
        (
            Event::AgentRenamed {
                from: team(),
                to: team(),
                chosen: false,
            },
            true,
            true,
        ),
        (
            Event::ChangeAsked {
                by: Author::Somebody,
                why: "w".into(),
                change: Packed::new(&change).unwrap(),
            },
            true,
            false,
        ),
        (
            Event::ChangeAnswered {
                request,
                allow: true,
                members: vec![api.clone()],
            },
            true,
            false,
        ),
        (
            Event::Template {
                name: team(),
                body: None,
            },
            true,
            false,
        ),
        (Event::Task(Packed::new(&act).unwrap()), false, false),
        (Event::RoomRenamed { name: team() }, true, true),
        (
            Event::ConversationRemoved {
                with: Talk::Agent(api.clone()),
                removed: true,
            },
            true,
            false,
        ),
        (
            Event::UpdateAnswered {
                version: "0.4.1".into(),
                answer: UpdateAnswer::Skip,
            },
            true,
            false,
        ),
        (
            Event::AgentNamed {
                machine,
                agent: api.agent,
                name: None,
            },
            true,
            false,
        ),
        (to_subagent(3), false, false),
        (to_subagent(2), false, true),
        // What waits for a machine is seen by whoever may see it then.
        (later(&message(3)), false, false),
        (later(&message(2)), false, true),
        (later(&later(&message(2))), false, false),
        (
            Event::Later {
                since: "9.0.0".into(),
                event: vec![250, 1],
            },
            false,
            false,
        ),
    ]
}

/// The entries that `seed`'s machine writes next.
fn next(engine: &Engine, seed: u8, events: Vec<(Event, bool)>) -> Vec<Entry> {
    let first = engine.versions().seen(key(seed).id()) + 1;
    let entry = |(sequence, (event, lasting)): (u64, (Event, bool))| {
        let body = encode(&event).unwrap();
        let mut entry = Entry {
            author: key(seed).id(),
            sequence,
            timestamp: Timestamp {
                millis: 1_000,
                counter: 0,
            },
            lasting,
            hash: *blake3::hash(&body).as_bytes(),
            signature: [0; 64],
            body,
        };
        sign(seed, &mut entry);
        entry
    };
    (first..).zip(events).map(entry).collect()
}

#[test]
fn each_kind_says_rightly_whether_it_stays() {
    for (event, lasting, _) in kinds() {
        let (mut a, _b) = pair();
        let wrong = next(&a.engine, 2, vec![(event.clone(), !lasting)]);
        assert_eq!(a.engine.receive(wrong, 1_000).unwrap(), 0, "{event:?}");
        let right = next(&a.engine, 2, vec![(event.clone(), lasting)]);
        assert_eq!(a.engine.receive(right, 1_000).unwrap(), 1, "{event:?}");
        // Only what does not stay can be put into `Event::Later`.
        assert!(event.passage() != Passage::Waits || !lasting, "{event:?}");
    }
}

/// In the office, 1 and 3 belong to the owner, and 2 to a guest.
#[test]
fn another_human_sees_only_what_concerns_their_agents() {
    let (mut a, mut b, mut c) = office();
    let events = kinds();
    let written: Vec<_> = events.iter().map(|one| (one.0.clone(), one.1)).collect();
    let entries = next(&a.engine, 3, written);
    let count = entries.len();
    assert_eq!(a.engine.receive(entries.clone(), 1_000).unwrap(), count);
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    // The third machine reports about the message that is for it.
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.versions(), b.engine.versions());
    let nothing = VersionVector::default();
    let theirs = b.engine.missing_from(&nothing, 10_000).unwrap();
    for (entry, (event, _, shown)) in entries.iter().zip(events) {
        let id = (entry.author, entry.sequence);
        let found = theirs.iter().find(|e| (e.author, e.sequence) == id);
        assert_eq!(found.unwrap() == entry, shown, "{event:?}");
    }
}

#[test]
fn a_room_is_renamed_by_its_owner_and_the_latest_name_wins() {
    let (mut a, mut b, mut c) = office();
    let name = |name: &str| Some(name.parse().unwrap());
    assert_eq!(a.engine.room_name(), None);
    let refused = b.engine.rename_room("mine".parse().unwrap(), 2_000);
    assert!(refused.is_err());
    // Both machines of the owner rename it while they are apart.
    a.engine
        .rename_room("first".parse().unwrap(), 2_000)
        .unwrap();
    c.engine
        .rename_room("second".parse().unwrap(), 3_000)
        .unwrap();
    talk(&mut a.engine, &mut c.engine);
    talk(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine, &c.engine] {
        assert_eq!(engine.room_name(), name("second"));
    }
    assert_eq!(b.restart().engine.room_name(), name("second"));
}

#[test]
fn a_guest_cannot_rename_a_room_with_an_entry_of_their_own() {
    let (mut a, ..) = office();
    let name = "mine".parse().unwrap();
    let forged = next(&a.engine, 2, vec![(Event::RoomRenamed { name }, true)]);
    assert_eq!(a.engine.receive(forged, 1_000).unwrap(), 1);
    assert_eq!(a.engine.room_name(), None);
}

#[test]
fn a_removed_conversation_is_gone_on_all_machines_until_it_is_taken_back() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let with = "two@beta".parse().unwrap();
    a.engine.remove_conversation(&with, true, 5_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    let removed = b.engine.removed_conversations();
    assert_eq!(removed.len(), 1);
    assert_eq!((&removed[0].with, removed[0].at.millis), (&with, 5_000));
    b.engine.remove_conversation(&with, false, 4_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert!(a.engine.removed_conversations().is_empty());
}

#[test]
fn an_answer_about_an_update_counts_on_all_machines() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let version = || "0.4.1".to_owned();
    a.engine
        .answer_update(version(), UpdateAnswer::Later, 5_000)
        .unwrap();
    b.engine
        .answer_update(version(), UpdateAnswer::Skip, 6_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        let (version, answer, at) = engine.update_answer().unwrap();
        let found = (version, answer, at.millis);
        assert_eq!(found, ("0.4.1", UpdateAnswer::Skip, 6_000));
    }
}

#[test]
fn what_is_refused_keeps_its_code_in_the_engine() {
    use murmur_core::Diagnostic;
    let error = murmur_engine::EngineError::from(Refused::ChangeOutdated);
    assert_eq!(error.code(), "change.outdated");
}
