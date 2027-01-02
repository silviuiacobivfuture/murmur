//! A lead that the Human removed: it is not away, nobody waits for it, and it leads again
//! only if the Human chooses it.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office, *};
use murmur_core::Address;
use murmur_engine::Engine;
use murmur_proto::{Author, Event, LeadGone, LeadStep, NamedChange, Packed};

fn at(name: &str) -> Address {
    name.parse().unwrap()
}

fn back(engine: &mut Engine, session: &str, name: &str, now: u64) {
    let folder = std::path::Path::new("/a");
    engine
        .enable_agent(session, Some(name.parse().unwrap()), None, folder, now)
        .unwrap();
}

#[test]
fn all_machines_know_that_the_human_removed_it() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    assert_eq!(b.lead_removed(), None);
    // From the other machine, which tells the one of the agent.
    b.dismiss_agent(&at("one@alpha"), 9_000).unwrap();
    assert!(b.lead().is_none(), "at once, also before alpha hears of it");
    sync_at(a, b, 9_000);
    for engine in [&*a, &*b] {
        assert!(engine.lead().is_none());
        assert_eq!(engine.lead_removed(), Some(9_000));
    }
    assert!(a.agents().is_empty());
}

#[test]
fn it_does_not_lead_again_by_itself_when_it_is_back() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    a.dismiss_agent(&at("one@alpha"), 9_000).unwrap();
    back(a, "sa", "one", 9_100);
    assert!(a.lead().is_none());
    // A new name is no way back either.
    back(a, "sa", "uno", 9_200);
    sync_at(a, b, 9_300);
    for engine in [&*a, &*b] {
        assert!(engine.lead().is_none());
        assert!(engine.lead_removed().is_some());
    }
    a.set_lead(&at("uno@alpha"), 9_400).unwrap();
    sync_at(a, b, 9_400);
    for engine in [&*a, &*b] {
        assert_eq!(engine.lead().unwrap(), at("uno@alpha"));
        assert_eq!(engine.lead_removed(), None);
    }
}

#[test]
fn another_one_leads_in_the_same_step() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    let next = NamedChange::Lead {
        agent: at("two@beta"),
    };
    let next = a.meant(next).unwrap();
    a.replace_lead(&at("one@alpha"), next, Author::Human, 9_000)
        .unwrap();
    sync_at(a, b, 9_000);
    for engine in [&*a, &*b] {
        assert_eq!(engine.lead().unwrap(), at("two@beta"));
        assert_eq!(engine.lead_removed(), None);
    }
    assert!(a.agents().is_empty());
}

#[test]
fn nobody_is_removed_if_the_next_one_cannot_lead() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let of_b = b.engine.agents();
    let (beta, a) = (b.engine.id(), &mut a.engine);
    a.set_remote_agents(beta, of_b);
    let next = NamedChange::Lead {
        agent: at("gone@beta"),
    };
    let next = a.meant(next).unwrap();
    let refused = a.replace_lead(&at("one@alpha"), next, Author::Human, 9_000);
    assert!(refused.is_err());
    assert_eq!(a.lead().unwrap(), at("one@alpha"));
    assert_eq!(a.agents().len(), 1);
}

#[test]
fn the_next_one_says_that_you_removed_the_one_before() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    a.dismiss_agent(&at("one@alpha"), 9_000).unwrap();
    sync_at(a, b, 9_000);
    let chosen = b.last_lead().unwrap().chosen;
    b.take_lead("sb", chosen, LeadGone::Left, false, 9_500)
        .unwrap();
    let change = b.lead_change().unwrap();
    assert_eq!(change.why, LeadGone::Removed);
    assert!(change.words.contains("you removed one@alpha"));
}

/// Who ends its own Claude with `/murmur off` is no agent that the Human took out.
#[test]
fn one_that_left_by_itself_was_not_removed() {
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
