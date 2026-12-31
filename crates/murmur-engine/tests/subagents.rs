//! What the Human writes to one subagent of an agent.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office::*, *};
use murmur_core::Policy;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    Delivery, EntryId, Event, MAX_SUBAGENT_TEXT, Message, NamedSubagent, Packed, Scope, Sender,
    SubagentEnd,
};

fn named(id: &str) -> NamedSubagent {
    NamedSubagent {
        id: id.into(),
        kind: "Explore".into(),
        task: "Find it".into(),
    }
}

fn tell(engine: &mut Engine, id: &str, text: &str) -> EntryId {
    let to = "two@beta".parse().unwrap();
    engine
        .tell_subagent(&to, &named(id), text.into(), 1_000)
        .unwrap()
}

fn runs(engine: &mut Engine, id: &str) {
    engine.subagent_runs("sb", id, "Explore", 1_000).unwrap();
}

fn ends(engine: &mut Engine, id: &str) {
    let how = SubagentEnd::Done;
    engine
        .subagent_ended("sb", id, how, "All done.", 1_000)
        .unwrap();
}

fn waiting(engine: &mut Engine, id: &str) -> Vec<(EntryId, String)> {
    let items = engine.ready_for_subagent("sb", id).unwrap();
    let text = |event| match event {
        Event::ToSubagent { message, .. } => message.text,
        other => panic!("{other:?}"),
    };
    items.into_iter().map(|i| (i.id, text(i.event))).collect()
}

#[test]
fn each_subagent_gets_only_its_own_once_and_in_order() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    runs(&mut b.engine, "x1");
    runs(&mut b.engine, "x2");
    let first = tell(&mut a.engine, "x1", "first");
    let second = tell(&mut a.engine, "x1", "second");
    let other = tell(&mut b.engine, "x2", "other");
    assert_eq!(a.engine.state(first), Some(Delivery::Queued));
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(first), Some(Delivery::Ready));

    // The agent itself never gets them, neither awake nor asleep.
    for waking in [true, false] {
        assert!(b.engine.ready("sb", waking).unwrap().is_empty());
    }
    let two = vec![(first, "first".into()), (second, "second".into())];
    assert_eq!(waiting(&mut b.engine, "x1"), two);
    // Not confirmed, so they come again, also after a restart.
    let mut b = b.restart();
    assert_eq!(waiting(&mut b.engine, "x1"), two);
    b.engine.delivered("sb", &[first, second], 1_000).unwrap();
    let mut b = b.restart();
    assert!(waiting(&mut b.engine, "x1").is_empty());
    assert_eq!(waiting(&mut b.engine, "x2"), [(other, "other".into())]);
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(second), Some(Delivery::Delivered));

    // They are in the conversation with that agent.
    let with = "two@beta".parse().unwrap();
    let talk = a.engine.history_with(&with, None, 10).unwrap();
    assert_eq!(talk.len(), 3);
    let Event::ToSubagent { subagent, .. } = &talk[0].event else {
        panic!("{talk:?}");
    };
    assert_eq!(subagent.read().unwrap().kind, "Explore");
    // A client that does not know them reads the rest.
    let known = a.engine.history_for(2, Some(&with), None, 10).unwrap();
    assert!(known.is_empty());
}

#[test]
fn what_comes_too_late_says_so() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    for id in ["x1", "x2", "x3"] {
        runs(&mut b.engine, id);
    }
    let waits = tell(&mut a.engine, "x1", "waits");
    let closed = tell(&mut a.engine, "x2", "closed");
    sync(&mut a.engine, &mut b.engine);
    ends(&mut b.engine, "x1");
    assert_eq!(b.engine.state(waits), Some(Delivery::Expired));
    let late = tell(&mut a.engine, "x1", "late");
    let never = tell(&mut a.engine, "never", "never");
    sync(&mut a.engine, &mut b.engine);
    for id in [waits, late, never] {
        assert_eq!(a.engine.state(id), Some(Delivery::Expired));
    }
    // It was woken, and what is over stays over.
    runs(&mut b.engine, "x1");
    assert!(waiting(&mut b.engine, "x1").is_empty());

    b.engine.agent_offline("sb", 1_000).unwrap();
    assert_eq!(b.engine.state(closed), Some(Delivery::Expired));
    assert!(b.engine.subagents().is_empty());
    let ended = b.engine.ended_subagents(1_000);
    let ended = ended.values().next().unwrap();
    assert_eq!(ended.len(), 3);
    assert!(ended.iter().all(|one| one.how == SubagentEnd::WithClaude));
    assert!(b.engine.ended_subagents(3_600_000).is_empty());
}

#[test]
fn an_agent_that_leaves_or_blocks_gets_nothing() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    runs(&mut b.engine, "x1");
    let open = tell(&mut b.engine, "x1", "open");
    let scope = Scope::Agent("two@beta".parse().unwrap());
    b.engine
        .set_policy(&scope, Some(Policy::Block), 1_000)
        .unwrap();
    let blocked = tell(&mut b.engine, "x1", "blocked");
    for id in [open, blocked] {
        assert_eq!(b.engine.state(id), Some(Delivery::Rejected));
    }
    b.engine.set_policy(&scope, None, 1_000).unwrap();
    let left = tell(&mut b.engine, "x1", "left");
    b.engine.disable_agent("sb", 1_000).unwrap();
    assert_eq!(b.engine.state(left), Some(Delivery::Expired));
}

#[test]
fn only_so_much_comes_at_once() {
    let (_, mut b) = pair();
    runs(&mut b.engine, "x1");
    let long = "é".repeat(2_000);
    for _ in 0..3 {
        tell(&mut b.engine, "x1", &long);
    }
    let first = waiting(&mut b.engine, "x1");
    assert_eq!(first.len(), 1);
    b.engine.delivered("sb", &[first[0].0], 1_000).unwrap();
    assert_eq!(waiting(&mut b.engine, "x1").len(), 1);
    let to = "two@beta".parse().unwrap();
    for text in ["x".repeat(MAX_SUBAGENT_TEXT), "\n".repeat(3_000)] {
        let refused = b.engine.tell_subagent(&to, &named("x1"), text, 1_000);
        assert!(matches!(refused, Err(EngineError::SubagentText(_))));
    }
}

/// In the office, 1 and 3 belong to the owner, and 2 to a guest.
#[test]
fn nobody_writes_to_a_subagent_of_another_human() {
    let (mut a, mut b, _) = office();
    let agents = b.engine.agents();
    let to = format!("{}@beta", agents[0].name).parse().unwrap();
    talk(&mut a.engine, &mut b.engine);
    let refused = a
        .engine
        .tell_subagent(&to, &named("x1"), "hi".into(), 1_000);
    assert!(matches!(refused, Err(EngineError::NotYours(_))));
}

#[test]
fn a_forged_message_is_rejected() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    runs(&mut b.engine, "x1");
    // As if an agent of the other machine could write to it.
    let event = Event::ToSubagent {
        message: Message {
            from: Sender::Agent("one".parse().unwrap()),
            to: "two@beta".parse().unwrap(),
            machine: b.engine.id(),
            group: None,
            text: "hi".into(),
            attachments: vec![],
            reply_to: None,
            hops: 0,
        },
        subagent: Packed::new(&named("x1")).unwrap(),
    };
    let sequence = b.engine.versions().seen(a.engine.id()) + 1;
    let entry = forge(1, sequence, 1_000, &event);
    assert_eq!(b.engine.receive(vec![entry], 1_000).unwrap(), 1);
    let id = EntryId {
        author: a.engine.id(),
        sequence,
    };
    assert_eq!(b.engine.state(id), Some(Delivery::Rejected));
    assert!(waiting(&mut b.engine, "x1").is_empty());
}

#[test]
fn what_is_known_about_subagents_is_short_and_holds_no_secret() {
    let (_, mut b) = pair();
    let engine = &mut b.engine;
    runs(engine, "x1");
    runs(engine, "../x");
    assert!(
        engine
            .describe_subagent("sb", "x1", "Find", "Read")
            .unwrap()
    );
    assert!(!engine.describe_subagent("sb", "x1", "", "Read").unwrap());
    let token = format!("ghp_{}", "a1B2".repeat(9));
    assert!(!engine.describe_subagent("sb", "x1", "", &token).unwrap());
    let all = engine.subagents();
    let all = all.values().next().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!((&*all[0].task, &*all[0].doing), ("Find", "Read"));
    let said = format!("The token is {token}");
    engine
        .subagent_ended("sb", "x1", SubagentEnd::Done, &said, 2_000)
        .unwrap();
    let ended = engine.ended_subagents(2_000);
    let ended = &ended.values().next().unwrap()[0];
    assert_eq!((&*ended.said, &*ended.task, ended.at), ("", "Find", 2_000));
}
