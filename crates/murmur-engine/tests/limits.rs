//! How much agents may do without the Human: only the Human says it, and the nearest
//! place counts.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{changes::at, *};
use murmur_core::Diagnostic;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    Author, Change, EntryId, LimitKind, LimitOf, LimitRefused, Refused, WorkLimits,
};

fn minutes(count: u32) -> WorkLimits {
    WorkLimits {
        minutes: Some(count),
        ..WorkLimits::default()
    }
}

fn limit(of: LimitOf, limits: WorkLimits, at: u64) -> Change {
    Change::Limit { of, limits, at }
}

fn set(engine: &mut Engine, change: Change) {
    engine.make_change(Author::Human, change, 1_000).unwrap();
}

/// What counts for an agent of this machine, by kind.
fn for_agent(engine: &Engine, name: &str) -> Vec<(LimitKind, u32)> {
    let all = engine.limits_for(&name.parse().unwrap()).into_iter();
    all.map(|one| (one.kind, one.most)).collect()
}

fn code<T: std::fmt::Debug>(result: Result<T, EngineError>) -> String {
    result.unwrap_err().code().to_owned()
}

#[test]
fn nothing_is_limited_until_the_human_says_so() {
    let (a, b) = pair();
    for engine in [&a.engine, &b.engine] {
        assert!(engine.room_settings().limits.is_empty());
        assert_eq!(engine.at_once(), (None, None));
    }
    assert!(a.engine.limits_for(&"one".parse().unwrap()).is_empty());
}

#[test]
fn a_limit_counts_on_every_machine_and_the_nearest_one_wins() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    a.set_remote_agents(b.id(), b.agents());
    set(a, limit(LimitOf::All, minutes(60), 1));
    set(a, limit(LimitOf::Agent(at(2, "two")), minutes(0), 2));
    sync(a, b);
    assert_eq!(for_agent(a, "one"), [(LimitKind::Minutes, 60)]);
    assert!(for_agent(b, "two").is_empty());
    set(a, limit(LimitOf::Agent(at(2, "two")), minutes(5), 3));
    sync(a, b);
    assert_eq!(for_agent(b, "two"), [(LimitKind::Minutes, 5)]);
    // An empty one leaves it to the next place.
    set(
        a,
        limit(LimitOf::Agent(at(2, "two")), WorkLimits::default(), 4),
    );
    sync(a, b);
    assert_eq!(for_agent(b, "two"), [(LimitKind::Minutes, 60)]);
    assert_eq!(b.room_settings().limits.len(), 1);
    assert_eq!(b.room_settings().limits, a.room_settings().limits);
}

#[test]
fn of_two_limits_for_all_rooms_the_later_one_counts_whatever_comes_first() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    set(a, limit(LimitOf::All, minutes(10), 9));
    set(b, limit(LimitOf::All, minutes(99), 5));
    sync(a, b);
    for engine in [&*a, &*b] {
        assert_eq!(engine.limits_of_all(), Some((minutes(10), 9)));
    }
}

/// The attack: an agent takes away what holds it back.
#[test]
fn no_agent_and_no_program_can_ask_for_a_limit() {
    let (mut a, _b) = pair();
    let a = &mut a.engine;
    set(a, limit(LimitOf::Room, minutes(60), 1));
    let agent = at(1, "one");
    let changes = [
        limit(LimitOf::Room, WorkLimits::default(), 2),
        limit(LimitOf::Agent(agent.clone()), minutes(0), 2),
        limit(LimitOf::Room, minutes(1), 2),
        Change::GoOn {
            agent,
            limit: LimitKind::Minutes,
            since: 1,
        },
    ];
    for change in changes {
        for by in [Author::Agent("one".parse().unwrap()), Author::Somebody] {
            let asked = a.ask_change(by.clone(), change.clone(), "please", 1_000);
            assert_eq!(code(asked), "limit.by_hand");
            let made = a.make_change(by, change.clone(), 1_000);
            assert_eq!(code(made), "limit.by_hand");
        }
        // And a yes to one needs the PIN, also where it is stricter.
        assert!(a.outcome(&change).unwrap().loosens, "{change:?}");
    }
    assert!(a.changes().is_empty());
    assert_eq!(for_agent(a, "one"), [(LimitKind::Minutes, 60)]);
}

#[test]
fn a_limit_that_makes_no_sense_is_refused() {
    let (mut a, _b) = pair();
    let a = &mut a.engine;
    let many = WorkLimits {
        at_once: Some(2),
        ..WorkLimits::default()
    };
    let most = WorkLimits {
        five_hour: Some(101),
        ..WorkLimits::default()
    };
    let agent = LimitOf::Agent(at(1, "one"));
    for (of, limits, problem) in [
        (agent, many, LimitRefused::OfOneAgent),
        (
            LimitOf::Room,
            most,
            LimitRefused::Number(LimitKind::FiveHour),
        ),
    ] {
        let made = a.make_change(Author::Human, limit(of, limits, 1), 1_000);
        assert_eq!(made, Err(Refused::Limit(problem).into()));
    }
    let nobody = LimitOf::Agent(at(1, "nobody"));
    assert_eq!(
        code(a.make_change(Author::Human, limit(nobody, minutes(1), 1), 1_000)),
        "agent.unknown"
    );
}

#[test]
fn zero_for_the_room_also_lifts_the_number_of_all_rooms() {
    let (mut a, _b) = pair();
    let a = &mut a.engine;
    let many = |count| WorkLimits {
        at_once: Some(count),
        ..WorkLimits::default()
    };
    set(a, limit(LimitOf::All, many(5), 1));
    assert_eq!(a.at_once(), (None, Some(5)));
    set(a, limit(LimitOf::Room, many(2), 1));
    assert_eq!(a.at_once(), (Some(2), Some(5)));
    set(a, limit(LimitOf::Room, many(0), 1));
    assert_eq!(a.at_once(), (None, None));
}

#[test]
fn limits_and_going_on_follow_an_agent_to_its_new_name() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let one = at(1, "one");
    set(a, limit(LimitOf::Agent(one.clone()), minutes(7), 1));
    set(
        a,
        Change::GoOn {
            agent: one,
            limit: LimitKind::Minutes,
            since: 50,
        },
    );
    let new = Some("uno".parse().unwrap());
    a.rename_agent(&"one@alpha".parse().unwrap(), new, 1_000)
        .unwrap();
    assert_eq!(for_agent(a, "uno"), [(LimitKind::Minutes, 7)]);
    let uno = "uno".parse().unwrap();
    assert_eq!(a.went_on(&uno, LimitKind::Minutes), Some(50));
    assert_eq!(a.went_on(&uno, LimitKind::Starts), None);
    sync(a, b);
    assert_eq!(b.room_settings().limits, a.room_settings().limits);
}

#[test]
fn they_are_still_there_after_a_restart() {
    let (mut a, _b) = pair();
    set(&mut a.engine, limit(LimitOf::Room, minutes(3), 1));
    let a = a.restart();
    assert_eq!(for_agent(&a.engine, "one"), [(LimitKind::Minutes, 3)]);
}

/// A request can hold any change that can be written down, so the engine decides.
#[test]
fn the_end_of_a_rule_can_be_written_as_a_request_and_is_still_refused() {
    let (mut a, _b) = pair();
    let a = &mut a.engine;
    let rule = EntryId {
        author: key(1).id(),
        sequence: 3,
    };
    for change in [Change::TimedOver { rule }, Change::TimedSeen { rule }] {
        let asked = a.ask_change(Author::Somebody, change, "", 1_000);
        assert_eq!(code(asked), "limit.by_hand");
    }
}
