//! Where the next lead starts: every machine sees the same first word about it, the reason
//! comes only from the machine itself, and a guest has no say.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{office, roles::id, *};
use murmur_engine::Engine;
use murmur_proto::{
    Event, LEAD_BEGIN, LeadGone, LeadStep, MONTH_MINUTES, Packed, PlaceWhy, Record, Span,
};

fn good() -> Record {
    Record {
        month: Span {
            known: MONTH_MINUTES,
            online: MONTH_MINUTES,
            ..Span::default()
        },
        ..Record::default()
    }
}

/// A room of two machines in which nobody ever led.
fn empty() -> (Machine, Machine) {
    let (mut a, mut b) = (machine(1), machine(2));
    a.engine.found("alpha".parse().unwrap(), 1_000).unwrap();
    let beta = "beta".parse().unwrap();
    a.engine.admit(key(2).id(), beta, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    (a, b)
}

fn claim_best(engine: &mut Engine, now: u64) {
    engine
        .claim_lead_start(LeadGone::Left, (PlaceWhy::Best, good()), now)
        .unwrap();
}

#[test]
fn the_first_lead_of_a_room_has_one_place_too() {
    let (mut a, mut b) = empty();
    let (a, b) = (&mut a.engine, &mut b.engine);
    claim_best(b, 2_000);
    claim_best(a, 3_000);
    sync_at(a, b, 4_000);
    for engine in [&*a, &*b] {
        let all: Vec<_> = engine.lead_starts().into_iter().map(|(it, _)| it).collect();
        assert_eq!(all, [id(2), id(1)]);
    }
    b.enable_lead("new", "Lead", Path::new("/x"), 5_000)
        .unwrap();
    sync_at(a, b, 5_000);
    for engine in [&*a, &*b] {
        let words = engine.lead_place().unwrap();
        assert!(words.contains("beta") && words.contains("100 %"), "{words}");
        // The next absence begins anew.
        assert!(engine.lead_starts().is_empty());
        assert_eq!(engine.lead_start_times().len(), 2);
    }
    // One that was there has its reason too.
    let folder = Path::new("/a");
    a.enable_agent("sa", Some("one".parse().unwrap()), None, folder, 6_000)
        .unwrap();
    lead_by(a, "sa", 6_100);
    assert!(a.lead_place().unwrap().contains("already on alpha"));
}

/// The second try of a machine comes after the first one of another.
#[test]
fn of_each_machine_the_last_word_counts() {
    let (mut a, mut b) = empty();
    let (a, b) = (&mut a.engine, &mut b.engine);
    claim_best(a, 2_000);
    sync_at(a, b, 2_000);
    claim_best(b, 3_000);
    sync_at(a, b, 3_000);
    claim_best(a, 4_000);
    sync_at(a, b, 4_000);
    for engine in [&*a, &*b] {
        let all: Vec<_> = engine.lead_starts().into_iter().map(|(it, _)| it).collect();
        assert_eq!(all, [id(2), id(1)]);
        assert_eq!(engine.lead_start_times().len(), 3);
    }
}

#[test]
fn a_guest_says_nothing_about_places() {
    let (mut a, mut b, _) = office::office();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let replaces = a.last_lead().unwrap().chosen;
    let before = a.lead_place();
    let why = PlaceWhy::Best;
    let record = good();
    let steps = [
        LeadStep::Starts {
            replaces,
            why: LeadGone::Left,
        },
        LeadStep::Placed {
            replaces,
            why,
            record,
        },
        LeadStep::Placed {
            replaces: LEAD_BEGIN,
            why,
            record,
        },
        LeadStep::Kept { choice: None },
    ];
    for (sequence, step) in (b.versions().seen(b.id()) + 1..).zip(steps) {
        let forged = Event::LeadStep(Packed::new(&step).unwrap());
        a.receive(vec![forge(2, sequence, 9_000, &forged)], 9_000)
            .unwrap();
    }
    assert_eq!(a.lead_place(), before);
    assert_eq!(a.last_lead().unwrap().chosen, replaces);
    assert!(a.lead_starts().is_empty() && a.lead_start_times().is_empty());
}
