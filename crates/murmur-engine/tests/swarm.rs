#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::{Address, Diagnostic, MachineId, Policy};
use murmur_engine::EngineError;
use murmur_proto::{Delivery, EntryId, Event, Scope, Sender};

#[test]
fn agent_messages_wait_for_approval_by_default() {
    let (mut a, mut b) = pair();
    let id = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(id), Some(Delivery::AwaitingApproval));
    assert!(b.engine.ready("sb", false).unwrap().is_empty());

    b.engine.decide(id, true, 1_000).unwrap();
    assert_eq!(
        b.engine.decide(id, false, 1_000),
        Err(EngineError::AlreadyDecided)
    );
    assert_eq!(b.engine.ready("sb", true).unwrap().len(), 1);
    b.engine.delivered("sb", &[id], 1_000).unwrap();
    assert!(b.engine.ready("sb", true).unwrap().is_empty());
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(id), Some(Delivery::Delivered));
}

#[test]
fn policies_and_the_user_are_respected() {
    let (mut a, mut b) = pair();
    let cases = [
        (Policy::Ask, None, Delivery::Ready),
        (Policy::Auto, Some("one"), Delivery::Ready),
        (Policy::Inbox, None, Delivery::Received),
        (Policy::Block, None, Delivery::Rejected),
    ];
    for (policy, from, expected) in cases {
        let scope = Scope::Agent("two@beta".parse().unwrap());
        b.engine.set_policy(&scope, Some(policy), 1_000).unwrap();
        let id = send(&mut a.engine, from, "two@beta");
        sync(&mut a.engine, &mut b.engine);
        assert_eq!(a.engine.state(id), Some(expected), "{policy:?}");
    }
}

#[test]
fn a_restart_loses_nothing_and_repeats_nothing() {
    let (mut a, mut b) = pair();
    allow_all(&mut b.engine);
    let first = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    b.engine.delivered("sb", &[first], 1_000).unwrap();
    let second = send(&mut a.engine, Some("one"), "two@beta");
    let mut a = a.restart();
    sync(&mut a.engine, &mut b.engine);
    let mut b = b.restart();
    let ready = b.engine.ready("sb", true).unwrap();
    assert_eq!(ready.iter().map(|i| i.id).collect::<Vec<_>>(), [second]);
    assert_eq!(b.engine.machines().len(), 2);
}

#[test]
fn agents_cannot_talk_forever_without_a_user() {
    let (mut a, mut b) = pair();
    allow_all(&mut a.engine);
    allow_all(&mut b.engine);
    let mut exchanges = 0;
    loop {
        let id = send(&mut a.engine, Some("one"), "two@beta");
        sync(&mut a.engine, &mut b.engine);
        if b.engine.state(id) == Some(Delivery::AwaitingApproval) {
            break;
        }
        b.engine.delivered("sb", &[id], 1_000).unwrap();
        let id = send(&mut b.engine, Some("two"), "one@alpha");
        sync(&mut a.engine, &mut b.engine);
        if a.engine.state(id) == Some(Delivery::AwaitingApproval) {
            break;
        }
        a.engine.delivered("sa", &[id], 1_000).unwrap();
        exchanges += 1;
        assert!(exchanges < 20, "the loop was never stopped");
    }
    a.engine
        .turn("sa", true, true, Some("new task"), None, 1_000)
        .unwrap();
    let id = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(id), Some(Delivery::Ready));
}

#[test]
fn forged_and_foreign_entries_are_ignored() {
    let (mut a, mut b) = pair();
    send(&mut a.engine, None, "two@beta");
    let mut forged = a.engine.missing_from(b.engine.versions(), 10).unwrap();
    *forged[0].body.last_mut().unwrap() ^= 1;
    assert_eq!(b.engine.receive(forged, 1_000).unwrap(), 0);

    let mut stranger = machine(9);
    stranger
        .engine
        .found("evil".parse().unwrap(), 1_000)
        .unwrap();
    let entries = stranger
        .engine
        .missing_from(&Default::default(), 10)
        .unwrap();
    assert_eq!(b.engine.receive(entries, 1_000).unwrap(), 0);
    assert!(!b.engine.is_member(key(9).id()));
}

#[test]
fn a_removed_machine_is_cut_off_everywhere_and_history_converges() {
    let (mut a, mut b) = pair();
    let mut c = machine(3);
    b.engine
        .admit(key(3).id(), "gamma".parse().unwrap(), 1_000)
        .unwrap();
    sync(&mut b.engine, &mut c.engine);
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.machines().len(), 3);

    // Beta writes something only gamma sees, then alpha removes beta.
    let unseen = send(&mut b.engine, Some("two"), "one@alpha");
    sync(&mut b.engine, &mut c.engine);
    a.engine.remove(&"beta".parse().unwrap(), 1_000).unwrap();
    sync(&mut a.engine, &mut c.engine);

    let beta: MachineId = key(2).id();
    assert!(!a.engine.is_member(beta) && !c.engine.is_member(beta));
    assert_eq!(a.engine.state(unseen), None);
    let to = "two@beta".parse().unwrap();
    let to_beta = a.engine.send(Sender::User, &to, draft("hi".into()), 1_000);
    assert!(matches!(to_beta, Err(EngineError::UnknownMachine(_))));
}

#[test]
fn mistakes_are_reported_at_once() {
    let (mut a, _b) = pair();
    let mut try_send = |to: &str, text: String| {
        let to = to.parse().unwrap();
        a.engine.send(Sender::User, &to, draft(text), 1_000)
    };
    assert!(matches!(
        try_send("one@nowhere", "x".into()),
        Err(EngineError::UnknownMachine(_))
    ));
    assert!(matches!(
        try_send("nobody@alpha", "x".into()),
        Err(EngineError::UnknownAgent(_))
    ));
    assert!(matches!(
        try_send("one@alpha", "x".repeat(600_000)),
        Err(EngineError::TextTooLong(600_000))
    ));
    assert_eq!(
        a.engine.ready("unknown", true),
        Err(EngineError::NotEnabled)
    );
    let itself = a.engine.remove(&"alpha".parse().unwrap(), 1_000);
    assert_eq!(itself, Err(EngineError::LastMachine));
}

#[test]
fn machines_can_be_renamed_from_anywhere_without_losing_anything() {
    let (mut a, mut b) = pair();
    let core = || "core".parse().unwrap();
    let two: Address = "two@beta".parse().unwrap();
    a.engine.set_team(core(), two, true, 1_000).unwrap();
    let before = send(&mut a.engine, None, "two@beta");
    let (beta, tower) = ("beta".parse().unwrap(), "tower".parse().unwrap());
    let taken = a
        .engine
        .rename_machine(&beta, "alpha".parse().unwrap(), 2_000);
    assert!(taken.is_err_and(|error| error.code() == "machine.name_taken"));
    a.engine.rename_machine(&beta, tower, 2_000).unwrap();
    sync(&mut a.engine, &mut b.engine);

    let mut b = b.restart();
    let after = send(&mut b.engine, None, "two@tower");
    let ready = b.engine.ready("sb", false).unwrap();
    let ids: Vec<_> = ready.iter().map(|item| item.id).collect();
    assert_eq!(ids, [before, after]);
    assert_eq!(members(&b.engine, "core"), ["two@tower"]);
}

#[test]
fn approvals_and_policies_work_from_another_machine() {
    let (mut a, mut b) = pair();
    let id = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.approvals().len(), 1);
    a.engine.decide(id, true, 1_000).unwrap();
    assert!(a.engine.approvals().is_empty());
    // Answered here too, before the other answer arrives: this one counts.
    b.engine.decide(id, false, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(id), Some(Delivery::Rejected));

    let id = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    a.engine.decide(id, true, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(id), Some(Delivery::Ready));

    let two = Scope::Agent("two@beta".parse().unwrap());
    a.engine
        .set_policy(&two, Some(Policy::Auto), 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    let mut b = b.restart();
    let id = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(id), Some(Delivery::Ready));

    a.engine
        .dismiss_agent(&"two@beta".parse().unwrap(), 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert!(b.engine.agents().is_empty());
}

fn answers(engine: &murmur_engine::Engine) -> Vec<(String, EntryId)> {
    let items = engine.history(None, 50).unwrap();
    let texts = items.into_iter().rev().filter_map(|item| match item.event {
        Event::Answer(answer) => Some((answer.text, answer.to)),
        _ => None,
    });
    texts.collect()
}

#[test]
fn the_user_gets_the_answer_on_every_machine() {
    let (mut a, mut b) = pair();
    let asked = send(&mut a.engine, None, "two@beta");
    sync(&mut a.engine, &mut b.engine);
    assert!(!b.engine.answer("sb", "too early", 1_000).unwrap());
    b.engine.delivered("sb", &[asked], 1_000).unwrap();
    let turn = |engine: &mut murmur_engine::Engine, working, by_user| {
        engine
            .turn("sb", working, by_user, None, None, 1_000)
            .unwrap();
    };
    turn(&mut b.engine, true, false);
    assert!(b.engine.answer("sb", "It works", 1_000).unwrap());
    // Two hooks report the end of the same turn.
    assert!(!b.engine.answer("sb", "It works", 1_000).unwrap());
    sync(&mut a.engine, &mut b.engine);
    let expected = vec![("It works".to_owned(), asked)];
    assert_eq!(answers(&a.engine), expected);
    assert_eq!(answers(&b.engine), expected);

    // Background work that ends later still belongs to that message.
    turn(&mut b.engine, true, false);
    assert!(
        b.engine
            .answer("sb", "And the build is done", 1_000)
            .unwrap()
    );
    // Typing in the Claude session itself ends it.
    turn(&mut b.engine, true, true);
    assert!(
        !b.engine
            .answer("sb", "Only for the terminal", 1_000)
            .unwrap()
    );
}

#[test]
fn what_agents_tell_each_other_is_not_an_answer_to_the_user() {
    let (mut a, mut b) = pair();
    allow_all(&mut b.engine);
    let asked = send(&mut a.engine, None, "two@beta");
    let agent = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    b.engine.delivered("sb", &[asked], 1_000).unwrap();
    b.engine.delivered("sb", &[agent], 1_000).unwrap();
    assert!(!b.engine.answer("sb", "For the other agent", 1_000).unwrap());
}

#[test]
fn an_answer_that_needed_a_teammate_still_reaches_the_user() {
    let (mut a, mut b) = pair();
    allow_all(&mut a.engine);
    allow_all(&mut b.engine);
    let asked = send(&mut a.engine, None, "two@beta");
    sync(&mut a.engine, &mut b.engine);
    b.engine.delivered("sb", &[asked], 1_000).unwrap();
    let question = send(&mut b.engine, Some("two"), "one@alpha");
    assert!(b.engine.answer("sb", "I asked", 1_000).unwrap());

    sync(&mut a.engine, &mut b.engine);
    a.engine.delivered("sa", &[question], 1_000).unwrap();
    let mut reply = draft("4711".into());
    reply.reply_to = Some(question);
    let from = Sender::Agent("one".parse().unwrap());
    let to = "two@beta".parse().unwrap();
    let reply = a.engine.send(from, &to, reply, 1_000).unwrap()[0].id;
    // It is not an answer to the Human itself.
    assert!(!a.engine.answer("sa", "I told them", 1_000).unwrap());
    sync(&mut a.engine, &mut b.engine);
    b.engine.delivered("sb", &[reply], 1_000).unwrap();
    b.engine.turn("sb", true, false, None, None, 1_000).unwrap();
    assert!(b.engine.answer("sb", "It is 4711", 1_000).unwrap());
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(answers(&a.engine)[1], ("It is 4711".to_owned(), asked));
}
