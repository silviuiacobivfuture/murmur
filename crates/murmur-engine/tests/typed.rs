//! What somebody typed in a Claude: how long a yes counts, whose question it can be, and
//! how many there can be.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forged::claim, *};
use murmur_core::Diagnostic;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    Author, Change, EntryId, Event, MAX_OPEN_TYPED, MAX_TYPED_AN_HOUR, NamedChange, Packed,
    Request, TYPED_MILLIS,
};

fn typed(name: &str) -> NamedChange {
    let name = name.parse().unwrap();
    let request = Request::NameHuman { name };
    NamedChange::typed("alpha".parse().unwrap(), &request).unwrap()
}

fn ask_at(engine: &mut Engine, name: &str, now: u64) -> Result<EntryId, EngineError> {
    let change = engine.meant(typed(name))?;
    engine.ask_change(Author::Somebody, change, "", now)
}

fn accept_at(engine: &mut Engine, id: EntryId, now: u64) -> Result<(), EngineError> {
    let seen = engine.outcome(&engine.change_asked(id)?)?.seen;
    engine.answer_change(id, true, &seen, now)
}

#[test]
fn a_yes_counts_for_an_hour_and_the_command_runs_once() {
    let (mut a, _b) = pair();
    let start = 10_000;
    let first = ask_at(&mut a.engine, "ann", start).unwrap();
    let second = ask_at(&mut a.engine, "bo", start).unwrap();
    let late = accept_at(&mut a.engine, first, start + TYPED_MILLIS).unwrap_err();
    assert_eq!(late.code(), "typed.over");
    let last = start + TYPED_MILLIS - 1;
    accept_at(&mut a.engine, second, last).unwrap();
    // This machine was off meanwhile.
    assert!(a.engine.granted(start + TYPED_MILLIS).unwrap().is_empty());
    let due = a.engine.granted(last).unwrap();
    assert_eq!(due.len(), 1);
    a.engine.note_carried(second).unwrap();
    assert!(a.engine.granted(last).unwrap().is_empty());
}

#[test]
fn no_machine_can_write_down_what_another_one_is_to_run() {
    let (mut a, _b) = pair();
    let change: Change = a.engine.meant(typed("ann")).unwrap();
    let asked = Event::ChangeAsked {
        by: Author::Somebody,
        why: String::new(),
        change: Packed::new(&change).unwrap(),
    };
    // Beta writes it, and its own yes too.
    let id = claim(&mut a.engine, 2, 2_000, &asked);
    assert!(a.engine.changes().is_empty());
    let yes = Event::ChangeAnswered {
        request: id,
        allow: true,
        members: Vec::new(),
    };
    claim(&mut a.engine, 2, 2_001, &yes);
    assert!(a.engine.granted(2_002).unwrap().is_empty());
    assert!(accept_at(&mut a.engine, id, 2_002).is_err());
}

#[test]
fn there_is_a_limit_for_an_hour_also_if_each_gets_a_no() {
    let (mut a, _b) = pair();
    for number in 0..MAX_TYPED_AN_HOUR {
        let id = ask_at(&mut a.engine, &format!("n{number}"), 10_000).unwrap();
        a.engine.answer_change(id, false, "", 10_000).unwrap();
    }
    let more = ask_at(&mut a.engine, "more", 10_000).unwrap_err();
    assert_eq!(more.code(), "typed.full");
    // Those of before count no longer.
    let later = 10_000 + TYPED_MILLIS;
    for number in 0..MAX_OPEN_TYPED {
        ask_at(&mut a.engine, &format!("m{number}"), later).unwrap();
    }
    let more = ask_at(&mut a.engine, "more", later).unwrap_err();
    assert_eq!(more.code(), "typed.full");
}
