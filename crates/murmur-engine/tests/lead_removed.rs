//! A room always has a lead: nobody removes it or takes it to another room. What an older
//! version wrote about a removed lead is still read, and then the next one follows.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forged::claim, office, *};
use murmur_core::Address;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{AgentRef, Author, Change, Event, Held, LeadGone, LeadStep, Packed, Refused};

fn at(name: &str) -> Address {
    name.parse().unwrap()
}

fn back(engine: &mut Engine, session: &str, name: &str, now: u64) {
    let folder = std::path::Path::new("/a");
    engine
        .enable_agent(session, Some(name.parse().unwrap()), None, folder, now)
        .unwrap();
}

fn stays<T: std::fmt::Debug>(result: Result<T, EngineError>) {
    let is_refused = matches!(
        &result,
        Err(EngineError::Refused(Refused::Held(Held::LeadStays(_))))
    );
    assert!(is_refused, "{result:?}");
}

/// What a machine with an older version writes when its Human removes the lead.
fn removed_by_an_older_one(engine: &mut Engine, seed: u8, now: u64) {
    let replaces = engine.last_lead().unwrap().chosen;
    let step = Packed::new(&LeadStep::Removed { replaces }).unwrap();
    claim(engine, seed, now, &Event::LeadStep(step));
}

#[test]
fn nobody_removes_the_lead_from_any_machine() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    stays(a.dismiss_agent(&at("one@alpha"), 9_000));
    stays(b.dismiss_agent(&at("one@alpha"), 9_000));
    stays(a.take_out("sa", 9_000));
    let moves = Change::MoveAgent {
        agent: AgentRef {
            machine: a.id(),
            agent: "one".parse().unwrap(),
        },
        room: "07".repeat(16),
    };
    stays(a.ask_change(Author::Human, moves, "", 9_000));
    sync_at(a, b, 9_000);
    for engine in [&*a, &*b] {
        assert_eq!(engine.lead().unwrap(), at("one@alpha"));
    }
    assert_eq!(a.agents().len(), 1);
}

#[test]
fn it_can_go_as_soon_as_another_one_leads() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    b.take_out("sb", 1_500).unwrap();
    back(b, "sb", "two", 2_000);
    sync_at(a, b, 2_000);
    lead_by(b, "sb", 9_000);
    sync_at(a, b, 9_000);
    a.dismiss_agent(&at("one@alpha"), 9_100).unwrap();
    assert!(a.agents().is_empty());
    stays(a.dismiss_agent(&at("two@beta"), 9_200));
}

#[test]
fn what_an_older_version_removed_does_not_lead_again_by_itself() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    removed_by_an_older_one(a, 2, 9_000);
    assert!(a.lead().is_none());
    assert!(a.lead_removed().is_some());
    // Now it is an agent like any other.
    a.dismiss_agent(&at("one@alpha"), 9_050).unwrap();
    back(a, "sa", "one", 9_100);
    assert!(a.lead().is_none());
    // A new name is no way back either.
    back(a, "sa", "uno", 9_200);
    assert!(a.lead().is_none());
    lead_by(a, "sa", 9_400);
    assert_eq!(a.lead().unwrap(), at("uno@alpha"));
    assert_eq!(a.lead_removed(), None);
}

#[test]
fn the_next_one_says_that_you_removed_the_one_before() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    removed_by_an_older_one(a, 2, 9_000);
    let chosen = a.last_lead().unwrap().chosen;
    back(a, "sc", "web", 9_300);
    a.take_lead("sc", chosen, LeadGone::Left, false, 9_500)
        .unwrap();
    let change = a.lead_change().unwrap();
    assert_eq!(change.why, LeadGone::Removed);
    assert!(change.words.contains("you removed one@alpha"));
}

/// murmur itself takes a Claude out that did not come up as it should.
#[test]
fn one_that_murmur_took_out_was_not_removed_by_the_human() {
    let (mut a, _) = pair();
    a.engine.disable_agent("sa", 9_000).unwrap();
    assert!(a.engine.lead().is_none());
    assert_eq!(a.engine.lead_removed(), None);
}

#[test]
fn a_guest_or_a_stranger_removes_no_lead() {
    let (mut a, mut b, _) = office::office();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let lead = a.lead();
    let replaces = a.last_lead().unwrap().chosen;
    let step = LeadStep::Removed { replaces };
    let forged = Event::LeadStep(Packed::new(&step).unwrap());
    let sequence = b.versions().seen(b.id()) + 1;
    a.receive(vec![forge(2, sequence, 9_000, &forged)], 9_000)
        .unwrap();
    let _ = a.receive(vec![forge(9, 1, 9_000, &forged)], 9_000);
    assert!(lead.is_some());
    assert_eq!((a.lead(), a.lead_removed()), (lead, None));
}
