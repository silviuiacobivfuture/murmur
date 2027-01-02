//! The router: when one is needed, what waits for it, and that only words of the Human can
//! go on in their name.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{
    talk::{answer, read},
    *,
};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    EntryId, Event, Handed, LeadGone, Packed, Quick, RouterSet, RouterStep, Sender,
};

fn words(engine: &Engine) -> Vec<String> {
    let waiting = engine.waits_for_router().into_iter();
    waiting.map(|(_, text)| text).collect()
}

fn said(engine: &mut Engine, text: &str, now: u64) -> EntryId {
    let to = "router@beta".parse().unwrap();
    let sent = engine.send(Sender::User, &to, draft(text.into()), now);
    sent.unwrap()[0].id
}

fn handed(message: EntryId) -> Handed {
    Handed {
        message,
        room: "aa".into(),
        room_name: "shop".parse().unwrap(),
        to: "api@desk".parse().unwrap(),
        note: "It works on the search.".into(),
        entry: message,
        by_human: false,
    }
}

/// Beta started the router, and both know it.
fn routed() -> (Machine, Machine) {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    a.engine.turn_router(true, 2_000).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 2_000);
    let chosen = b.engine.last_lead().unwrap().chosen;
    b.engine
        .start_lead(
            "sr",
            "Router",
            std::path::Path::new("/r"),
            (chosen, LeadGone::Left),
            3_000,
        )
        .unwrap();
    sync_at(&mut a.engine, &mut b.engine, 3_000);
    (a, b)
}

#[test]
fn none_is_needed_before_the_human_turns_it_on_and_writes() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    a.need_router(1_500).unwrap();
    assert!(!a.is_router_on() && !a.is_router_needed() && !a.has_router());
    a.turn_router(true, 2_000).unwrap();
    assert!(a.is_router_on() && !a.is_router_needed());
    a.need_router(3_000).unwrap();
    assert!(a.is_router_needed());
    sync_at(a, b, 3_000);
    assert!(b.is_router_needed());
    b.turn_router(false, 4_000).unwrap();
    sync_at(a, b, 4_000);
    for engine in [&*a, &*b] {
        assert!(!engine.is_router_on() && !engine.is_router_needed());
        assert!(engine.has_router());
    }
}

#[test]
fn the_name_is_for_the_router_alone() {
    let (_a, b) = routed();
    assert_eq!(b.engine.lead().unwrap().to_string(), "router@beta");

    let (mut a, _b) = pair();
    let name = Some("router".parse().unwrap());
    let refused = a
        .engine
        .enable_agent("sx", name, None, std::path::Path::new("/x"), 1_000);
    assert!(refused.is_err());
    // A title is only a wish, so it gets another name.
    let given = a
        .engine
        .enable_agent(
            "sy",
            None,
            Some("Router"),
            std::path::Path::new("/y"),
            1_000,
        )
        .unwrap();
    assert_ne!(given.agent.as_str(), "router");
}

#[test]
fn what_waits_is_what_nobody_answered_or_handed_on() {
    let (mut a, mut b) = routed();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let first = said(a, "the search is slow", 4_000);
    let second = said(a, "and the login too", 5_000);
    sync_at(a, b, 5_000);
    assert_eq!(words(b), ["the search is slow", "and the login too"]);
    b.note_handed(handed(first), 6_000).unwrap();
    assert_eq!(words(b), ["and the login too"]);
    b.note_handed(handed(second), 6_500).unwrap();
    assert!(words(b).is_empty() && !b.is_router_needed());
    sync_at(a, b, 7_000);
    assert_eq!(a.handed(first), [handed(first)]);
    let chat = a.router_chat(None, 10).unwrap();
    assert_eq!(chat.len(), 4, "{chat:#?}");
}

#[test]
fn only_words_of_the_human_to_the_router_can_go_on() {
    let (mut a, mut b) = routed();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let human = said(a, "the search is slow", 4_000);
    let agent = send_at(a, Some("one"), "router@beta", 4_500);
    sync_at(a, b, 5_000);
    assert_eq!(b.said_to_router(human).unwrap().text, "the search is slow");
    assert!(b.said_to_router(agent).is_none());
    let nothing = EntryId {
        sequence: 9_999,
        ..human
    };
    assert!(b.said_to_router(nothing).is_none());
    a.take_back(&[human], 5_500).ok();
    if a.said_to_router(human).is_none() {
        sync_at(a, b, 6_000);
        assert!(b.said_to_router(human).is_none());
    }
}

#[test]
fn the_receiver_sees_the_words_and_the_note_apart() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    let to = "two@beta".parse().unwrap();
    let note = "It works on the search.";
    let sent = a
        .hand_on(&to, ("slow search".into(), Vec::new()), note, 2_000)
        .unwrap();
    sync_at(a, b, 2_000);
    let item = b.entry(sent.id).unwrap().unwrap();
    assert_eq!(item.through_router(), Some(note));
    let Event::Message(message) = item.event else {
        panic!("no message");
    };
    assert_eq!(
        (message.from, message.text.as_str()),
        (Sender::User, "slow search")
    );
    // The reason of an agent is its own.
    let id = send_at(a, Some("one"), "two@beta", 3_000);
    assert_eq!(a.entry(id).unwrap().unwrap().through_router(), None);
}

/// A machine of somebody else can sign what it wants, and it counts for nothing.
#[test]
fn another_human_cannot_turn_it_on_or_hand_on() {
    let (mut a, mut c, _) = office::office();
    let (a, c) = (&mut a.engine, &mut c.engine);
    assert!(matches!(
        c.turn_router(true, 2_000),
        Err(EngineError::OwnerOnly)
    ));
    let to = "one@alpha".parse().unwrap();
    assert!(
        c.hand_on(&to, ("x".into(), Vec::new()), "y", 2_000)
            .is_err()
    );
    assert!(!a.has_router());
}

#[test]
fn entries_that_are_forged_or_unknown_change_nothing() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let set = Event::RouterSet(Packed::new(&RouterSet { on: true }).unwrap());
    // Seed 9 is nobody here.
    let entry = forge(9, 1, 2_000, &set);
    a.engine.receive(vec![entry], 2_000).ok();
    let step = Event::Routed(Packed::new(&RouterStep::Needed).unwrap());
    a.engine
        .receive(vec![forge(9, 2, 2_000, &step)], 2_000)
        .ok();
    assert!(!a.engine.has_router() && !a.engine.is_router_needed());
}

#[test]
fn what_it_asks_back_is_news_and_that_it_handed_on_is_not() {
    let (mut a, mut b) = routed();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let unread = |engine: &Engine, now| -> Vec<EntryId> {
        let all = engine.unread_of_router(now).into_iter();
        all.map(|item| item.id).collect()
    };
    let asked = said(a, "fix it", 4_000);
    sync_at(a, b, 4_000);
    read(b, "sr", 4_100);
    answer(b, "sr", "The shop or the office?", 4_200);
    sync_at(a, b, 4_300);
    let [question] = unread(a, 4_400)[..] else {
        panic!("one question");
    };
    assert_eq!(unread(b, 4_400), [question]);
    // Its message has a place now, so the question is over.
    b.note_handed(handed(asked), 4_500).unwrap();
    sync_at(a, b, 4_600);
    assert!(unread(a, 4_700).is_empty() && unread(b, 4_700).is_empty());

    said(a, "who works on the shop?", 5_000);
    sync_at(a, b, 5_000);
    read(b, "sr", 5_100);
    answer(b, "sr", "api@desk does", 5_200);
    sync_at(a, b, 5_300);
    let found = unread(a, 5_400);
    assert_eq!(found.len(), 1);
    assert!(a.mark_read(&found, 5_500).unwrap());
    assert!(unread(a, 5_600).is_empty());
    a.turn_router(false, 6_000).unwrap();
    sync_at(a, b, 6_000);
    assert!(unread(b, 6_100).is_empty(), "nobody can answer it any more");
}

#[test]
fn what_took_the_quick_way_waits_for_nobody() {
    let (mut a, mut b) = routed();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let quick = Quick {
        text: "fix the search".into(),
        files: 0,
        room: "aa".into(),
        room_name: "shop".parse().unwrap(),
        to: "api@desk".parse().unwrap(),
        entry: EntryId {
            author: a.id(),
            sequence: 1,
        },
    };
    a.note_quick(quick.clone(), 4_000).unwrap();
    sync_at(a, b, 4_000);
    let chat = b.router_chat(None, 10).unwrap();
    let Event::Routed(step) = &chat[0].event else {
        panic!("not there: {chat:#?}");
    };
    assert_eq!(step.read(), Ok(RouterStep::Quick(quick)));
    assert!(words(b).is_empty() && !b.is_router_needed());
}
