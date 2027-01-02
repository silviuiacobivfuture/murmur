//! Rules that end by themselves: then what was there before counts again, on each machine
//! and without the others.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{
    changes::{accept, agent, ask, on, outcome, room, why, yes},
    shop::{act, begun, shop},
    *,
};
use murmur_core::{Diagnostic, Policy};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    ApprovalOf, Author, Change, EndProblem, Ends, LimitRefused, NamedChange, Refused, TaskAct,
};

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;

fn timed(change: NamedChange, ends: Ends) -> NamedChange {
    let Change::Approval {
        of,
        policy: Some(policy),
    } = change
    else {
        panic!("{change:?}");
    };
    Change::Timed {
        of,
        policy,
        ends,
        before: None,
    }
}

fn hours(count: u32) -> Ends {
    Ends::After {
        minutes: 60 * count,
    }
}

/// `pair` where both know each other, without anything set.
fn room_of_two() -> (Machine, Machine) {
    let (mut a, mut b) = pair();
    meet(&mut a.engine, &mut b.engine);
    (a, b)
}

fn meet(a: &mut Engine, b: &mut Engine) {
    sync(a, b);
    a.set_remote_agents(b.id(), b.agents());
    b.set_remote_agents(a.id(), a.agents());
}

#[test]
fn a_rule_of_the_room_ends_after_its_time() {
    let (mut a, mut b) = room_of_two();
    let (a, b) = (&mut a.engine, &mut b.engine);
    yes(a, room(Some(Policy::Inbox)));
    yes(a, timed(room(Some(Policy::Auto)), hours(2)));
    meet(a, b);
    for engine in [&mut *a, &mut *b] {
        assert_eq!(why(engine, "one@alpha", "two@beta"), "auto room");
        let rules = engine.room_settings().timed;
        assert_eq!(rules[0].at, Some(1_000 + 2 * HOUR));
        assert!(!engine.end_rules(2 * HOUR).unwrap());
        // Each ends it alone.
        assert!(engine.end_rules(1_000 + 2 * HOUR).unwrap());
        assert_eq!(why(engine, "one@alpha", "two@beta"), "inbox room");
        assert!(!engine.end_rules(3 * HOUR).unwrap());
    }
    // Both said so, and it ended once.
    sync_at(a, b, 3 * HOUR);
    for engine in [&*a, &*b] {
        assert_eq!(why(engine, "one@alpha", "two@beta"), "inbox room");
        assert!(engine.room_settings().timed.is_empty());
        assert_eq!(engine.rule_notices(3 * HOUR).len(), 1);
    }
}

/// The attack: a message reaches a machine that slept over the end of the rule.
#[test]
fn a_message_after_the_end_does_not_pass_on_a_machine_that_did_not_look() {
    let (mut a, mut b) = room_of_two();
    let (a, b) = (&mut a.engine, &mut b.engine);
    yes(a, timed(room(Some(Policy::Auto)), hours(1)));
    meet(a, b);
    assert_eq!(why(b, "one@alpha", "two@beta"), "auto room");
    send(a, Some("one"), "two@beta");
    sync_at(a, b, 5 * HOUR);
    assert_eq!(why(b, "one@alpha", "two@beta"), "ask default");
    assert_eq!(b.approvals().len(), 1);
}

#[test]
fn an_agent_and_a_machine_get_back_what_they_had() {
    let (mut a, mut b) = room_of_two();
    let (a, b) = (&mut a.engine, &mut b.engine);
    yes(b, agent("two@beta", Some(Policy::Block)));
    yes(b, on("beta", Some(Policy::Inbox)));
    yes(b, timed(agent("two@beta", Some(Policy::Auto)), hours(1)));
    yes(b, timed(on("beta", Some(Policy::Auto)), hours(2)));
    assert_eq!(why(b, "one@alpha", "two@beta"), "auto agent");
    b.end_rules(1_000 + HOUR).unwrap();
    assert_eq!(why(b, "one@alpha", "two@beta"), "block agent");
    assert_eq!(b.machine_policy().policy, Policy::Auto);
    b.end_rules(1_000 + 2 * HOUR).unwrap();
    assert_eq!(b.machine_policy().policy, Policy::Inbox);
    meet(a, b);
}

/// From another machine, which carries the setting there and back.
#[test]
fn a_rule_for_an_agent_elsewhere_ends_there_too() {
    let (mut a, mut b) = room_of_two();
    let (a, b) = (&mut a.engine, &mut b.engine);
    yes(a, timed(agent("two@beta", Some(Policy::Auto)), hours(1)));
    meet(a, b);
    assert_eq!(why(b, "one@alpha", "two@beta"), "auto agent");
    // beta does not wait for alpha.
    b.end_rules(1_000 + HOUR).unwrap();
    assert_eq!(why(b, "one@alpha", "two@beta"), "ask default");
}

#[test]
fn a_second_rule_keeps_what_was_there_before_the_first() {
    let (mut a, _b) = room_of_two();
    let a = &mut a.engine;
    yes(a, agent("one@alpha", Some(Policy::Inbox)));
    yes(a, timed(agent("one@alpha", Some(Policy::Auto)), hours(1)));
    yes(a, timed(agent("one@alpha", Some(Policy::Auto)), hours(4)));
    assert_eq!(a.room_settings().timed.len(), 1);
    assert!(!a.end_rules(2 * HOUR).unwrap());
    a.end_rules(5 * HOUR).unwrap();
    assert_eq!(why(a, "two@beta", "one@alpha"), "inbox agent");
}

#[test]
fn what_the_human_sets_later_has_no_end() {
    let (mut a, _b) = room_of_two();
    let a = &mut a.engine;
    yes(a, timed(room(Some(Policy::Auto)), hours(1)));
    yes(a, room(Some(Policy::Inbox)));
    yes(a, timed(agent("one@alpha", Some(Policy::Auto)), hours(1)));
    yes(a, agent("one@alpha", Some(Policy::Block)));
    assert!(a.room_settings().timed.is_empty());
    assert!(!a.end_rules(9 * HOUR).unwrap());
    assert!(a.rule_notices(9 * HOUR).is_empty());
    assert_eq!(why(a, "two@beta", "one@alpha"), "block agent");
}

#[test]
fn a_rule_ends_with_its_task() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    meet(a, b);
    let key = a.tasks()[0].info.key.clone();
    let ends = |key: &str| Ends::Task {
        key: key.into(),
        id: None,
    };
    yes(a, timed(room(Some(Policy::Auto)), ends(&key)));
    assert!(!a.end_rules(99 * HOUR).unwrap());
    let done = TaskAct::Cancel {
        task,
        why: "No longer wanted.".into(),
    };
    act(a, Author::Human, done);
    assert!(a.end_rules(2_000).unwrap());
    assert_eq!(a.rule_notices(2_000).len(), 1);
    // And there is none for a task that is over, or that nobody knows.
    for key in [&*key, "SHOP-99"] {
        let change = a.meant(timed(room(Some(Policy::Auto)), ends(key))).unwrap();
        let asked = a.ask_change(Author::Human, change, "", 2_000);
        let problem = LimitRefused::End(EndProblem::Task);
        assert_eq!(asked, Err(Refused::Limit(problem).into()));
    }
}

#[test]
fn an_agent_can_ask_for_a_rule_with_an_end_and_the_human_sees_the_end() {
    let (mut a, _b) = room_of_two();
    let a = &mut a.engine;
    let one = Author::Agent("one".parse().unwrap());
    let change = timed(agent("one@alpha", Some(Policy::Auto)), hours(1));
    let seen = outcome(a, change.clone());
    assert!(seen.loosens);
    assert!(seen.notes.iter().any(|note| note.contains("After its end")));
    let id = ask(a, one, change).unwrap();
    assert_eq!(why(a, "two@beta", "one@alpha"), "ask default");
    accept(a, id).unwrap();
    assert_eq!(why(a, "two@beta", "one@alpha"), "auto agent");
}

#[test]
fn an_end_in_the_past_or_after_years_is_refused_also_at_the_yes() {
    let (mut a, _b) = room_of_two();
    let a = &mut a.engine;
    let code = |result: Result<_, EngineError>| result.unwrap_err().code().to_owned();
    for ends in [Ends::At { at: 999 }, Ends::At { at: u64::MAX }, hours(0)] {
        let asked = ask(a, Author::Human, timed(room(Some(Policy::Auto)), ends));
        assert_eq!(code(asked), "rule.end");
    }
    // It was in time when somebody asked for it.
    let soon = timed(room(Some(Policy::Auto)), Ends::At { at: 5_000 });
    let id = ask(a, Author::Somebody, soon).unwrap();
    let shown = a.change_asked(id).unwrap();
    let seen = a.outcome(&shown).unwrap().seen;
    let late = a.answer_change(id, true, &seen, 6_000);
    assert!(matches!(late, Err(EngineError::Refused(Refused::Limit(_)))));
}

#[test]
fn the_human_hears_before_and_after_and_says_it_once() {
    let (mut a, mut b) = room_of_two();
    let (a, b) = (&mut a.engine, &mut b.engine);
    yes(a, timed(room(Some(Policy::Auto)), hours(1)));
    assert!(a.rule_notices(HOUR - 11 * MINUTE).is_empty());
    let soon = a.rule_notices(HOUR - 5 * MINUTE);
    assert_eq!(soon[0].ended, None);
    assert_eq!(a.next_end(2_000), Some(1_000 + HOUR - 10 * MINUTE));
    a.end_rules(2 * HOUR).unwrap();
    let ended = a.rule_notices(2 * HOUR);
    assert_eq!(ended[0].ended, Some(2 * HOUR));
    assert!(a.rule_notices(27 * HOUR).is_empty());
    let rule = ended[0].rule.id;
    a.make_change(Author::Human, Change::TimedSeen { rule }, 2 * HOUR)
        .unwrap();
    assert!(a.rule_notices(2 * HOUR).is_empty());
    sync_at(a, b, 2 * HOUR);
    assert!(b.rule_notices(2 * HOUR).is_empty());
}

#[test]
fn a_rule_follows_a_renamed_agent_and_goes_with_one_that_left() {
    let (mut a, _b) = room_of_two();
    let a = &mut a.engine;
    yes(a, timed(agent("one@alpha", Some(Policy::Auto)), hours(1)));
    let new = Some("uno".parse().unwrap());
    a.rename_agent(&"one@alpha".parse().unwrap(), new, 1_000)
        .unwrap();
    let rules = a.room_settings().timed;
    assert_eq!(rules[0].of, ApprovalOf::Agent("uno@alpha".parse().unwrap()));
    a.end_rules(2 * HOUR).unwrap();
    assert_eq!(why(a, "two@beta", "uno@alpha"), "ask default");
}

#[test]
fn a_restart_over_the_end_changes_nothing() {
    let (mut a, _b) = room_of_two();
    yes(&mut a.engine, timed(room(Some(Policy::Auto)), hours(1)));
    let mut a = a.restart();
    assert_eq!(a.engine.room_settings().timed.len(), 1);
    assert!(a.engine.end_rules(2 * HOUR).unwrap());
    assert!(a.restart().engine.room_settings().timed.is_empty());
}
