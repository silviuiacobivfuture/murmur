//! Which Plane a room has, and who the Human is there: only what they allowed.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{changes::*, forged::claim, office::office, *};
use murmur_core::Diagnostic;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Author, Change, Event, NamedChange, Packed, PlaneId, PlanePerson};

const HOME: &str = "https://plane.example.com";
const EVIL: &str = "https://plane.example.net";

fn plane(address: &str) -> NamedChange {
    Change::Plane {
        address: address.into(),
        workspace: "team".into(),
    }
}

fn you(name: &str) -> NamedChange {
    let person = PlanePerson {
        id: PlaneId(name.into()),
        name: name.into(),
    };
    Change::You {
        person: Some(person),
    }
}

fn address(engine: &Engine) -> Option<&str> {
    engine.allowed_plane().map(|(address, _)| address)
}

fn person(engine: &Engine) -> Option<&str> {
    engine.you_in_plane().map(|person| person.name.as_str())
}

#[test]
fn it_counts_after_the_yes_and_on_every_machine() {
    let (mut a, mut b) = pair();
    let agent = Author::Agent("one".parse().unwrap());
    let id = ask(&mut a.engine, agent.clone(), plane(HOME)).unwrap();
    assert_eq!(address(&a.engine), None);
    accept(&mut a.engine, id).unwrap();
    let id = ask(&mut a.engine, agent, you("Ann")).unwrap();
    assert_eq!(person(&a.engine), None);
    sync(&mut a.engine, &mut b.engine);
    // The other machine can say yes as well.
    accept(&mut b.engine, id).unwrap();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert_eq!((address(engine), person(engine)), (Some(HOME), Some("Ann")));
    }
    // Nobody there is anybody in another Plane.
    yes(&mut a.engine, plane(EVIL));
    assert_eq!((address(&a.engine), person(&a.engine)), (Some(EVIL), None));
}

/// What the Human saw was a change of another Plane than the one that is there now.
#[test]
fn a_yes_is_outdated_once_the_plane_is_another() {
    let (mut a, _b) = pair();
    yes(&mut a.engine, plane(HOME));
    let id = ask(&mut a.engine, Author::Somebody, plane(EVIL)).unwrap();
    let shown = a.engine.change_asked(id).unwrap();
    let old = a.engine.outcome(&shown).unwrap();
    assert!(old.loosens && old.notes[0].contains(HOME), "{old:?}");
    let new = "https://new.example.com";
    a.engine
        .make_change(Author::Human, a.engine.meant(plane(new)).unwrap(), 1_000)
        .unwrap();
    let late = a.engine.answer_change(id, true, &old.seen, 1_000);
    assert_eq!(late.unwrap_err().code(), "change.outdated");
    assert_eq!(address(&a.engine), Some(new));
}

/// A yes that arrives late does not win over what the Human did after it.
#[test]
fn the_last_yes_counts_whenever_it_arrives() {
    let (mut a, mut b) = pair();
    let made = |engine: &mut Engine, address, now| {
        let change = engine.meant(plane(address)).unwrap();
        engine.make_change(Author::Human, change, now).unwrap();
    };
    made(&mut b.engine, EVIL, 2_000);
    made(&mut a.engine, HOME, 3_000);
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(address(engine), Some(HOME));
    }
}

#[test]
fn another_human_can_neither_ask_nor_say_yes() {
    let (mut a, mut b, _c) = office();
    yes(&mut a.engine, plane(HOME));
    yes(&mut a.engine, you("Ann"));
    let refused: Result<_, EngineError> = ask(&mut b.engine, Author::Human, plane(EVIL));
    assert_eq!(refused.unwrap_err().code(), "room.not_owner");
    let open = ask(&mut a.engine, Author::Somebody, plane(EVIL)).unwrap();
    let mut requests = vec![open];
    for change in [plane(EVIL), you("Bo")] {
        let change = Packed::new(&a.engine.meant(change).unwrap()).unwrap();
        let lie = Event::ChangeAsked {
            by: Author::Human,
            why: String::new(),
            change,
        };
        requests.push(claim(&mut a.engine, 2, 2_000, &lie));
    }
    for request in requests {
        let answer = Event::ChangeAnswered {
            request,
            allow: true,
            members: Vec::new(),
        };
        claim(&mut a.engine, 2, 2_001, &answer);
    }
    let engine = &a.engine;
    assert_eq!((address(engine), person(engine)), (Some(HOME), Some("Ann")));
}
