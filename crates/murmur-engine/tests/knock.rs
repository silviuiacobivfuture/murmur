//! What people on the net ask for who are in no room with the Human, and that nobody gets
//! in by it without a yes.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office::*, *};
use murmur_engine::{Engine, EngineError, KnockState};
use murmur_proto::{
    AGENT_KNOCK_MILLIS, ALL_KNOCKS_A_DAY, BlockedSource, EntryId, Event, HumanId, KNOCK_MILLIS,
    KNOCKS_A_DAY, Knock, KnockWant, OPEN_KNOCKS, Packed, PersonBond, Secret,
};

const NOW: u64 = 1_000;
const DAY: u64 = 24 * 60 * 60 * 1000;
const SOURCE: &str = "cy@example.com";

fn knock(nonce: &str) -> Knock {
    Knock {
        nonce: nonce.into(),
        name: "cy".parse().unwrap(),
        why: "I do the tests".into(),
        want: KnockWant::Join { room: "07".into() },
    }
}

fn take(engine: &mut Engine, nonce: &str, now: u64) -> Result<EntryId, EngineError> {
    engine.take_knock(knock(nonce), key(9).id(), SOURCE.into(), now)
}

fn state(engine: &Engine, now: u64) -> KnockState {
    let found = engine.knock_of("a", key(9).id(), now);
    found.unwrap().state
}

/// What a changed murmur of `seed` tells to `engine`.
fn says(engine: &mut Engine, seed: u8, to: Option<HumanId>, bond: &PersonBond) {
    let bond = Packed::new(bond).unwrap();
    let next = engine.versions().seen(key(seed).id()) + 1;
    let forged = forge(seed, next, NOW, &Event::Bond { to, bond });
    assert_eq!(engine.receive(vec![forged], NOW).unwrap(), 1);
}

fn yes(knock: EntryId, seen: [u8; 32]) -> PersonBond {
    PersonBond::KnockAnswered {
        knock,
        seen,
        no: None,
    }
}

#[test]
fn a_request_is_on_all_own_machines_and_on_no_other() {
    // alpha and gamma belong to ann, beta to bo.
    let (mut a, mut b, mut c) = office();
    let id = take(&mut a.engine, "a", NOW).unwrap();
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    assert!(b.engine.knocks_waiting(NOW).is_empty());
    let there = c.engine.knocks_waiting(NOW);
    assert_eq!(there[0].id, id);
    assert_eq!(there[0].source, SOURCE);
    c.engine.answer_knock(id, None, NOW).unwrap();
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(state(&a.engine, NOW), KnockState::Yes);
    assert!(a.engine.knocks_waiting(NOW).is_empty());
}

#[test]
fn another_person_of_the_room_can_neither_ask_nor_answer_nor_show() {
    let (mut a, ..) = office();
    let id = take(&mut a.engine, "a", NOW).unwrap();
    let seen = a.engine.mark(id).unwrap();
    says(&mut a.engine, 2, None, &yes(id, seen));
    assert_eq!(state(&a.engine, NOW), KnockState::Waits);
    says(&mut a.engine, 2, None, &PersonBond::KnockBack { knock: id });
    assert_eq!(state(&a.engine, NOW), KnockState::Waits);
    says(
        &mut a.engine,
        2,
        None,
        &PersonBond::RoomShown { shown: true },
    );
    assert!(!a.engine.is_room_shown());
    let forged = PersonBond::Knocked {
        knock: knock("b"),
        from: key(2).id(),
        source: "the boss".into(),
    };
    says(&mut a.engine, 2, None, &forged);
    assert_eq!(a.engine.knocks_waiting(NOW).len(), 1);
}

#[test]
fn a_yes_to_other_words_counts_for_nothing() {
    let (mut a, _, mut c) = office();
    let id = take(&mut a.engine, "a", NOW).unwrap();
    talk(&mut a.engine, &mut c.engine);
    says(&mut a.engine, 3, None, &yes(id, [7; 32]));
    assert_eq!(state(&a.engine, NOW), KnockState::Waits);
}

#[test]
fn a_no_wins_over_a_yes_on_another_machine() {
    let (mut a, _, mut c) = office();
    let id = take(&mut a.engine, "a", NOW).unwrap();
    talk(&mut a.engine, &mut c.engine);
    a.engine.answer_knock(id, None, NOW).unwrap();
    c.engine.answer_knock(id, Some(" too many "), NOW).unwrap();
    talk(&mut a.engine, &mut c.engine);
    for engine in [&a.engine, &c.engine] {
        assert_eq!(state(engine, NOW), KnockState::No("too many".into()));
    }
    let again = a.engine.answer_knock(id, None, NOW);
    assert_eq!(again, Err(EngineError::KnockOver));
}

#[test]
fn requests_in_masses_are_not_even_written() {
    let (mut a, ..) = office();
    for nonce in 0..OPEN_KNOCKS {
        take(&mut a.engine, &nonce.to_string(), NOW).unwrap();
    }
    let before = a.engine.versions().clone();
    assert_eq!(take(&mut a.engine, "x", NOW), Err(EngineError::KnockBusy));
    assert_eq!(*a.engine.versions(), before);
    // Answers make room, but only for so many in a day.
    let mut all = OPEN_KNOCKS;
    loop {
        for one in a.engine.knocks_waiting(NOW) {
            a.engine.answer_knock(one.id, Some(""), NOW).unwrap();
        }
        match take(&mut a.engine, &all.to_string(), NOW) {
            Ok(_) => all += 1,
            Err(error) => {
                assert_eq!(error, EngineError::KnockBusy);
                break;
            }
        }
    }
    assert_eq!(all, KNOCKS_A_DAY);
    take(&mut a.engine, "tomorrow", NOW + DAY + 1).unwrap();
}

#[test]
fn many_sources_together_have_a_limit_too() {
    let (mut a, ..) = office();
    let mut count = 0;
    while count <= ALL_KNOCKS_A_DAY {
        let (nonce, source) = (count.to_string(), format!("100.64.0.{count}"));
        let asked = a.engine.take_knock(knock(&nonce), key(9).id(), source, NOW);
        if asked.is_err() {
            break;
        }
        count += 1;
    }
    assert_eq!(count, ALL_KNOCKS_A_DAY);
}

#[test]
fn who_is_blocked_asks_for_nothing_under_any_name() {
    let (mut a, _, mut c) = office();
    take(&mut a.engine, "a", NOW).unwrap();
    let source = BlockedSource {
        source: SOURCE.into(),
        name: "cy".parse().unwrap(),
    };
    a.engine.block_source(&source, NOW).unwrap();
    assert!(a.engine.knocks_waiting(NOW).is_empty());
    talk(&mut a.engine, &mut c.engine);
    let other = Knock {
        name: "dan".parse().unwrap(),
        ..knock("b")
    };
    let asked = c.engine.take_knock(other, key(8).id(), SOURCE.into(), NOW);
    assert_eq!(asked, Err(EngineError::KnockBusy));
    c.engine.unblock_source(SOURCE, NOW).unwrap();
    take(&mut c.engine, "b", NOW).unwrap();
}

#[test]
fn a_request_needs_a_reason_and_ends_by_itself() {
    let (mut a, ..) = office();
    let silent = Knock {
        why: "  ".into(),
        ..knock("a")
    };
    let asked = a.engine.take_knock(silent, key(9).id(), SOURCE.into(), NOW);
    assert_eq!(asked, Err(EngineError::WishReason));
    let id = take(&mut a.engine, "a", NOW).unwrap();
    let agent = Knock {
        want: KnockWant::Agent {
            room: "home".parse().unwrap(),
            code: Secret("murmur-x".into()),
            millis: None,
        },
        ..knock("b")
    };
    let agent = a
        .engine
        .take_knock(agent, key(9).id(), SOURCE.into(), NOW)
        .unwrap();
    let state = |at| (a.engine.knocked(id, at), a.engine.knocked(agent, at));
    let (join, agent) = state(NOW + AGENT_KNOCK_MILLIS);
    assert_eq!(join.unwrap().state, KnockState::Waits);
    assert_eq!(agent.unwrap().state, KnockState::Expired);
    let (join, _) = state(NOW + KNOCK_MILLIS);
    assert_eq!(join.unwrap().state, KnockState::Expired);
}

#[test]
fn only_the_owner_shows_a_room_and_it_is_hidden_at_first() {
    let (mut a, mut b, mut c) = office();
    assert!(!a.engine.is_room_shown());
    assert_eq!(b.engine.show_room(true, NOW), Err(EngineError::OwnerOnly));
    a.engine.show_room(true, NOW).unwrap();
    talk(&mut a.engine, &mut c.engine);
    assert!(c.engine.is_room_shown());
    c.engine.show_room(false, NOW + 1).unwrap();
    talk(&mut a.engine, &mut c.engine);
    assert!(!a.engine.is_room_shown());
}

#[test]
fn the_request_belongs_to_the_machine_that_made_it() {
    let (mut a, ..) = office();
    take(&mut a.engine, "a", NOW).unwrap();
    assert!(a.engine.knock_of("a", key(8).id(), NOW).is_none());
    assert!(a.engine.knock_of("b", key(9).id(), NOW).is_none());
}
