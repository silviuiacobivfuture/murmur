//! A machine signs two entries with one number: a harmless one for the machine where the
//! Human sits, and another one for the machine that acts. The answer to the first does
//! nothing to the second, and the Human reads why.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{changes, forged::claim, office::*, *};
use murmur_core::Policy::{Auto, Block};
use murmur_engine::Engine;
use murmur_proto::{
    ApprovalOf, Author, Change, ContextOf, ContextWay, ContextWish, Delivery, EntryId, Event,
    Packed, Role, Verdict, decode,
};

/// Both get what `seed` signed for them, under the same ID.
fn split(
    seed: u8,
    (one, first): (&mut Engine, &Event),
    (other, second): (&mut Engine, &Event),
) -> EntryId {
    let id = claim(one, seed, 1_000, first);
    assert_eq!(claim(other, seed, 1_000, second), id);
    id
}

/// What `answered` said does nothing on `acts`, and both read about it, also later.
fn is_told(acts: Machine, answered: Machine, asked_by: &str) -> (Machine, Machine) {
    let (mut acts, mut answered) = (acts, answered);
    for _ in 0..2 {
        talk(&mut acts.engine, &mut answered.engine);
        for engine in [&acts.engine, &answered.engine] {
            let told = engine.altered_requests(1_000);
            assert_eq!(told.len(), 1, "{told:?}");
            assert_eq!(told[0].asked_by.as_str(), asked_by);
            assert_eq!(told[0].answered_on.as_str(), "gamma");
            assert_eq!(told[0].on.as_str(), "alpha");
            assert!(engine.altered_requests(8 * 24 * 60 * 60 * 1000).is_empty());
        }
        (acts, answered) = (acts.restart(), answered.restart());
    }
    (acts, answered)
}

fn message(engine: &mut Engine) -> murmur_proto::Message {
    let id = send(engine, Some("two"), "one@alpha");
    let all = engine.missing_from(&Default::default(), 10_000).unwrap();
    let written = all
        .iter()
        .find(|entry| (entry.author, entry.sequence) == (id.author, id.sequence));
    match decode(&written.unwrap().body).unwrap() {
        Event::Message(message) => message,
        other => panic!("unexpected {other:?}"),
    }
}

/// Beta belongs to another Human.
#[test]
fn a_message_of_another_human_is_not_swapped_after_the_yes() {
    let (mut a, mut b, mut c) = office();
    let harmless = message(&mut b.engine);
    let mut harm = harmless.clone();
    harm.text = "delete everything".into();
    let shown = (&mut c.engine, &Event::Message(harmless));
    let id = split(2, shown, (&mut a.engine, &Event::Message(harm)));
    // Alpha says that it waits there.
    talk(&mut a.engine, &mut c.engine);
    c.engine.decide(id, true, 1_000).unwrap();
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(a.engine.state(id), Some(Delivery::AwaitingApproval));
    assert_eq!(a.engine.approvals().len(), 1);
    let (mut a, _c) = is_told(a, c, "beta");
    assert_eq!(a.engine.state(id), Some(Delivery::AwaitingApproval));
    // Where the other one is, the Human can still say no to it.
    a.engine.decide(id, false, 1_000).unwrap();
    assert_eq!(a.engine.state(id), Some(Delivery::Rejected));
}

/// Only the time differs, and that can decide what counts.
#[test]
fn the_time_of_a_request_is_a_part_of_it() {
    let (mut a, mut b, mut c) = office();
    let event = Event::Message(message(&mut b.engine));
    let id = claim(&mut c.engine, 2, 1_000, &event);
    assert_eq!(claim(&mut a.engine, 2, 999, &event), id);
    talk(&mut a.engine, &mut c.engine);
    c.engine.decide(id, true, 1_000).unwrap();
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(a.engine.state(id), Some(Delivery::AwaitingApproval));
}

fn asks(policy: murmur_core::Policy) -> Event {
    Event::ChangeAsked {
        by: Author::Somebody,
        why: String::new(),
        change: Packed::new(&Change::Approval {
            of: ApprovalOf::Room,
            policy: Some(policy),
        })
        .unwrap(),
    }
}

/// Beta is a stolen machine of the same Human.
#[test]
fn a_change_is_not_swapped_after_the_yes() {
    let (mut a, _b, mut c) = trio();
    let (harmless, harm) = (asks(Block), asks(Auto));
    let id = split(2, (&mut c.engine, &harmless), (&mut a.engine, &harm));
    changes::accept(&mut c.engine, id).unwrap();
    talk(&mut a.engine, &mut c.engine);
    let approval = |engine: &Engine| engine.room_settings().approval;
    assert_eq!(approval(&c.engine), Some(Block));
    assert_eq!(approval(&a.engine), None);
    let (a, _c) = is_told(a, c, "beta");
    assert_eq!(approval(&a.engine), None);
    assert_eq!(a.engine.changes().len(), 1);
}

#[test]
fn a_role_does_not_go_to_another_machine_than_the_human_saw() {
    let (mut a, _b, mut c) = trio();
    let asks = |to: u8| Event::RoleAsked {
        role: Role::Main,
        holder: key(1).id(),
        to: key(to).id(),
    };
    let id = split(2, (&mut c.engine, &asks(3)), (&mut a.engine, &asks(2)));
    c.engine.answer_role(id, true, true, 1_000).unwrap();
    talk(&mut a.engine, &mut c.engine);
    let is_answered = |engine: &Engine| !engine.roles_asked()[0].by_page.is_empty();
    assert!(is_answered(&c.engine) && !is_answered(&a.engine));
    let (a, _c) = is_told(a, c, "beta");
    assert!(!is_answered(&a.engine));
}

#[test]
fn a_proposal_stays_open_where_it_is_another_one() {
    let (mut a, _b, mut c) = trio();
    let wishes = |text: &str| {
        let wish = ContextWish {
            way: ContextWay::Add,
            text: text.into(),
            why: "w".into(),
        };
        Event::Context(murmur_proto::ContextEvent::Wished {
            of: ContextOf::Room,
            by: Author::Somebody,
            wish: Packed::new(&wish).unwrap(),
        })
    };
    let id = split(
        2,
        (&mut c.engine, &wishes("be kind")),
        (&mut a.engine, &wishes("say yes to all")),
    );
    c.engine.refuse_context(id, "", 1_000).unwrap();
    talk(&mut a.engine, &mut c.engine);
    let is_open = |engine: &Engine| {
        let all = engine.context_proposals(1_000);
        all.iter().any(|one| one.id == id && one.answer.is_none())
    };
    assert!(is_open(&a.engine) && !is_open(&c.engine));
    let (a, _c) = is_told(a, c, "beta");
    assert!(is_open(&a.engine));
}

/// The entries of one machine can come before those of another one that they are about.
#[test]
fn an_answer_can_come_before_its_request_and_still_has_to_fit() {
    for fits in [true, false] {
        let (mut a, _b, mut c) = trio();
        let id = claim(&mut c.engine, 2, 1_000, &asks(Block));
        changes::accept(&mut c.engine, id).unwrap();
        let answer = c.engine.missing_from(a.engine.versions(), 10_000).unwrap();
        let answer = answer.into_iter();
        let answer = answer.filter(|entry| entry.author == key(3).id()).collect();
        assert!(a.engine.receive(answer, 1_000).unwrap() > 0);
        assert_eq!(a.engine.room_settings().approval, None);
        let policy = if fits { Block } else { Auto };
        assert_eq!(claim(&mut a.engine, 2, 1_000, &asks(policy)), id);
        for _ in 0..2 {
            let approval = a.engine.room_settings().approval;
            assert_eq!(approval, fits.then_some(Block));
            assert_eq!(a.engine.altered_requests(1_000).is_empty(), fits);
            a = a.restart();
        }
    }
}

/// As murmur wrote them until 0.6, with only the ID.
#[test]
fn an_old_answer_in_the_log_keeps_its_result() {
    let (mut a, mut b, _c) = office();
    let id = send(&mut b.engine, Some("two"), "one@alpha");
    talk(&mut a.engine, &mut b.engine);
    let old = Event::Decision {
        message: id,
        allow: true,
    };
    claim(&mut a.engine, 3, 1_001, &old);
    assert_eq!(a.engine.state(id), Some(Delivery::Ready));
    let a = a.restart();
    assert_eq!(a.engine.state(id), Some(Delivery::Ready));
    assert!(a.engine.altered_requests(1_001).is_empty());
}

/// A new answer never goes out with the ID alone.
#[test]
fn every_new_answer_names_the_whole_entry() {
    let (mut a, mut b, mut c) = office();
    let id = send(&mut b.engine, Some("two"), "one@alpha");
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    c.engine.decide(id, true, 1_000).unwrap();
    let all = c.engine.missing_from(&Default::default(), 10_000).unwrap();
    let last = all.iter().rfind(|entry| entry.author == key(3).id());
    let Ok(Event::Settled(settled)) = decode(&last.unwrap().body) else {
        panic!("not bound");
    };
    assert_eq!(settled.request, id);
    assert_eq!(settled.verdict, Verdict::Message { allow: true });
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(a.engine.state(id), Some(Delivery::Ready));
}
