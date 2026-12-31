//! Messages that the Human takes back or writes again.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::Policy;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Delivery, EntryId, Event, NamedSubagent, Scope};

const TWO: &str = "two@beta";

fn block(engine: &mut Engine, policy: Option<Policy>) {
    let scope = Scope::Agent(TWO.parse().unwrap());
    engine.set_policy(&scope, policy, 1_000).unwrap();
}

/// The text, the state and whether it was taken back, oldest first.
fn talk(engine: &Engine) -> Vec<(String, Delivery, bool)> {
    let mut items = engine.history(None, 50).unwrap();
    items.reverse();
    let told = |item: murmur_proto::Item| match item.event {
        Event::Message(message) | Event::ToSubagent { message, .. } => {
            Some((message.text, item.state.unwrap(), item.taken_back))
        }
        _ => None,
    };
    items.into_iter().filter_map(told).collect()
}

fn write(engine: &mut Engine, text: &str) -> EntryId {
    let to = TWO.parse().unwrap();
    let sent = engine.send(murmur_proto::Sender::User, &to, draft(text.into()), 1_000);
    sent.unwrap()[0].id
}

#[test]
fn an_agent_never_gets_what_was_taken_back_in_time() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    // Before the other machine has it, and after.
    let early = write(&mut a.engine, "early");
    a.engine.take_back(&[early], 1_000).unwrap();
    let late = write(&mut a.engine, "late");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(late), Some(Delivery::Ready));
    a.engine.take_back(&[late], 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert!(b.engine.ready("sb", false).unwrap().is_empty());
    let expected = [
        ("early".to_owned(), Delivery::Expired, true),
        ("late".to_owned(), Delivery::Expired, true),
    ];
    assert_eq!(talk(&a.engine), expected);
    assert_eq!(talk(&b.engine), expected);
    // Also after everything was read again.
    let (a, mut b) = (a.restart(), b.restart());
    assert_eq!(talk(&a.engine), expected);
    assert_eq!(talk(&b.engine), expected);
    let again = b.engine.take_back(&[late], 1_000);
    assert_eq!(again, Err(EngineError::Arrived));
}

#[test]
fn what_arrived_first_stays_delivered_on_both_sides() {
    let (mut a, mut b) = pair();
    let id = write(&mut a.engine, "t");
    sync(&mut a.engine, &mut b.engine);
    // At the same time.
    b.engine.delivered("sb", &[id], 1_000).unwrap();
    a.engine.take_back(&[id], 1_000).unwrap();
    assert!(talk(&a.engine)[0].2);
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(talk(engine), [("t".to_owned(), Delivery::Delivered, false)]);
    }
    for id in [a.engine.take_back(&[id], 1), b.engine.take_back(&[id], 1)] {
        assert_eq!(id, Err(EngineError::Arrived));
    }
    let again = a.engine.write_again(&[id], None, 1_000);
    assert_eq!(again, Err(EngineError::Arrived));
}

/// A phone acts through the machine that serves the page.
#[test]
fn another_machine_of_the_human_can_take_it_back() {
    let (mut a, mut b, mut c) = trio();
    let to = "two@beta".parse().unwrap();
    let text = draft("t".into());
    let sent = a.engine.send(murmur_proto::Sender::User, &to, text, 1_000);
    let id = sent.unwrap()[0].id;
    sync(&mut a.engine, &mut c.engine);
    c.engine.take_back(&[id], 1_000).unwrap();
    // The machine of the agent hears of it before it has the message itself.
    sync(&mut c.engine, &mut b.engine);
    sync(&mut a.engine, &mut b.engine);
    for engine in [&mut a.engine, &mut b.engine, &mut c.engine] {
        assert_eq!(engine.state(id), Some(Delivery::Expired));
        assert!(talk(engine)[0].2);
    }
}

#[test]
fn a_message_that_was_rejected_goes_out_again_as_it_was() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    block(&mut b.engine, Some(Policy::Block));
    let mut first = draft("t".into());
    first.together = true;
    let to = TWO.parse().unwrap();
    let sent = a
        .engine
        .send(murmur_proto::Sender::User, &to, first, 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(sent[0].id), Some(Delivery::Rejected));
    block(&mut b.engine, None);
    let again = a.engine.write_again(&[sent[0].id], None, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    let ready = b.engine.ready("sb", true).unwrap();
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].id, again[0].id);
    assert!(ready[0].reason.as_ref().unwrap().together);
}

#[test]
fn other_words_replace_what_still_waits() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let id = write(&mut a.engine, "wrong");
    a.engine.write_again(&[id], Some("right"), 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    let ready = b.engine.ready("sb", true).unwrap();
    let texts: Vec<_> = ready.iter().map(|item| &item.event).collect();
    assert!(
        matches!(texts[..], [Event::Message(message)] if message.text == "right"),
        "{texts:?}"
    );
}

#[test]
fn nobody_takes_back_what_an_agent_wrote_or_what_is_not_there() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let id = send(&mut a.engine, Some("one"), TWO);
    let nothing = EntryId {
        sequence: 999,
        ..id
    };
    for id in [id, nothing] {
        assert_eq!(a.engine.take_back(&[id], 1), Err(EngineError::MessageGone));
        let again = a.engine.write_again(&[id], None, 1);
        assert_eq!(again, Err(EngineError::MessageGone));
    }
}

#[test]
fn a_message_to_a_subagent_can_be_taken_back_too() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    b.engine
        .subagent_runs("sb", "x1", "Explore", 1_000)
        .unwrap();
    let to = TWO.parse().unwrap();
    let named = NamedSubagent {
        id: "x1".into(),
        ..NamedSubagent::default()
    };
    let id = a
        .engine
        .tell_subagent(&to, &named, "wrong".into(), 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    a.engine.write_again(&[id], Some("right"), 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    let ready = b.engine.ready_for_subagent("sb", "x1").unwrap();
    assert_eq!(ready.len(), 1);
    assert!(talk(&b.engine)[0].2);
}
