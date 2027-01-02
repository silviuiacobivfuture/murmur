//! Who leads after the lead was gone: every machine comes to the same one, whatever order
//! the entries have and whatever the clocks say, and the Human's word always wins.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office, roles::id, *};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    EntryId, Event, Held, LeadGone, LeadNotes, LeadStep, MAX_LEAD_NOTES, Packed, Refused,
};

const WHY: LeadGone = LeadGone::MachineAway;

fn leads(engine: &Engine) -> String {
    engine.lead().unwrap().to_string()
}

fn chosen(engine: &Engine) -> EntryId {
    engine.last_lead().unwrap().chosen
}

fn take(engine: &mut Engine, session: &str, now: u64) {
    let replaces = chosen(engine);
    engine
        .take_lead(session, replaces, WHY, false, now)
        .unwrap();
}

/// As `trio`, with `three` on gamma.
fn three() -> (Machine, Machine, Machine) {
    let (mut a, mut b, mut c) = trio();
    let name = Some("three".parse().unwrap());
    let folder = std::path::Path::new("/c");
    c.engine
        .enable_agent("sc", name, None, folder, 1_000)
        .unwrap();
    sync(&mut a.engine, &mut c.engine);
    sync(&mut a.engine, &mut b.engine);
    (a, b, c)
}

#[test]
fn another_one_leads_and_all_know_why() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    assert_eq!(leads(a), "one@alpha");
    assert!(a.lead_change().is_none());
    take(b, "sb", 9_000);
    sync_at(a, b, 9_000);
    for engine in [&*a, &*b] {
        assert_eq!(leads(engine), "two@beta");
        let change = engine.lead_change().unwrap();
        assert_eq!(change.before.to_string(), "one@alpha");
        assert_eq!((change.why, change.started), (WHY, false));
        assert!(change.words.contains("alpha cannot be reached"));
    }
}

#[test]
fn two_sides_of_a_split_agree_once_they_meet() {
    let (mut a, mut b, mut c) = three();
    let (a, b, c) = (&mut a.engine, &mut b.engine, &mut c.engine);
    take(b, "sb", 9_000);
    take(c, "sc", 9_500);
    assert_eq!(
        (leads(b), leads(c)),
        ("two@beta".into(), "three@gamma".into())
    );
    // One after the other, in both orders.
    sync_at(a, b, 10_000);
    sync_at(a, c, 10_000);
    sync_at(b, c, 10_000);
    sync_at(a, b, 10_000);
    for engine in [&*a, &*b, &*c] {
        assert_eq!(leads(engine), "three@gamma");
    }
}

#[test]
fn a_clock_that_is_wrong_changes_nothing_about_that() {
    let (mut a, mut b, mut c) = three();
    let (a, b, c) = (&mut a.engine, &mut b.engine, &mut c.engine);
    // Beta is an hour ahead, and gamma far behind.
    take(b, "sb", 3_600_000);
    take(c, "sc", 10);
    sync_at(b, c, 3_600_000);
    sync_at(a, c, 3_600_000);
    let now = leads(a);
    assert_eq!((leads(b), leads(c)), (now.clone(), now));
    // Whoever follows after that is later than both, whatever its clock says.
    take(c, "sc", 20);
    sync_at(a, c, 3_600_000);
    sync_at(a, b, 3_600_000);
    assert_eq!(
        (leads(a).as_str(), leads(b).as_str()),
        ("three@gamma", "three@gamma")
    );
}

#[test]
fn the_human_wins_also_from_the_other_side_of_a_split() {
    let (mut a, mut b, mut c) = three();
    let (a, b, c) = (&mut a.engine, &mut b.engine, &mut c.engine);
    a.set_lead(&"three@gamma".parse().unwrap(), 5_000).unwrap();
    // Beta knows nothing of it, and is later.
    take(b, "sb", 9_000);
    sync_at(a, b, 10_000);
    sync_at(b, c, 10_000);
    for engine in [&*a, &*b, &*c] {
        assert_eq!(leads(engine), "three@gamma");
        assert!(engine.lead_change().is_none());
    }
}

#[test]
fn what_was_decided_about_an_older_lead_does_not_count() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    let old = chosen(b);
    take(b, "sb", 9_000);
    let late = b.take_lead("sb", old, WHY, false, 9_100);
    assert!(matches!(
        late,
        Err(EngineError::Refused(Refused::ChangeOutdated))
    ));
}

#[test]
fn a_guest_in_the_room_takes_no_lead() {
    let (mut a, mut b, _) = office::office();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let replaces = chosen(a);
    // Its own machine refuses it, and so do the others if it writes it all the same.
    assert!(b.take_lead("sb", replaces, WHY, false, 9_000).is_err());
    assert!(b.claim_lead_start(WHY, 9_000).is_err());
    let all = [
        LeadStep::Takes {
            agent: "two".parse().unwrap(),
            after: replaces,
            replaces,
            why: WHY,
            started: false,
        },
        LeadStep::Starts { replaces, why: WHY },
    ];
    for (sequence, step) in (b.versions().seen(b.id()) + 1..).zip(all) {
        let forged = Event::LeadStep(Packed::new(&step).unwrap());
        a.receive(vec![forge(2, sequence, 9_000, &forged)], 9_000)
            .unwrap();
    }
    assert_eq!(leads(a), "one@alpha");
    assert!(a.lead_starts().is_empty());
}

#[test]
fn a_stranger_never_makes_a_lead() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    let replaces = chosen(a);
    let step = LeadStep::Takes {
        agent: "two".parse().unwrap(),
        after: replaces,
        replaces,
        why: WHY,
        started: true,
    };
    // A key that nobody let in, and that says so all the same.
    let forged = Event::LeadStep(Packed::new(&step).unwrap());
    let _ = a.receive(vec![forge(9, 1, 9_000, &forged)], 9_000);
    assert_eq!(leads(a), "one@alpha");
}

#[test]
fn a_new_name_alone_moves_no_lead_to_another_machine() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    let replaces = chosen(a);
    let step = LeadStep::Renamed {
        agent: "two".parse().unwrap(),
        after: replaces,
        replaces,
    };
    let forged = Event::LeadStep(Packed::new(&step).unwrap());
    let sequence = b.versions().seen(b.id()) + 1;
    a.receive(vec![forge(2, sequence, 9_000, &forged)], 9_000)
        .unwrap();
    assert_eq!(leads(a), "one@alpha");
}

#[test]
fn of_several_that_want_to_start_one_all_see_the_same_first() {
    let (mut a, mut b, mut c) = three();
    let (a, b, c) = (&mut a.engine, &mut b.engine, &mut c.engine);
    c.claim_lead_start(WHY, 9_500).unwrap();
    b.claim_lead_start(WHY, 9_000).unwrap();
    sync_at(b, c, 9_600);
    sync_at(a, b, 9_600);
    for engine in [&*a, &*b, &*c] {
        let starts = engine.lead_starts();
        assert_eq!((starts.len(), starts[0].0), (2, id(2)));
        assert_eq!(engine.lead_starts_since(0), 2);
    }
    // With the next lead, a new absence begins.
    take(b, "sb", 10_000);
    assert!(b.lead_starts().is_empty());
    assert_eq!(b.lead_starts_since(0), 2);
}

#[test]
fn the_notes_of_a_lead_outlast_it() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    a.engine
        .write_lead_notes("sa", "Ann wants cards first.", 2_000)
        .unwrap();
    a.engine
        .write_lead_notes("sa", "Ann wants invoices first.", 2_100)
        .unwrap();
    sync_at(&mut a.engine, &mut b.engine, 2_200);
    let never = b.engine.write_lead_notes("sb", "I lead now.", 2_300);
    assert!(matches!(
        never,
        Err(EngineError::Refused(Refused::Held(Held::NotLeading)))
    ));
    take(&mut b.engine, "sb", 9_000);
    sync_at(&mut a.engine, &mut b.engine, 9_000);
    // The old one hands over what the new one cannot know.
    a.engine
        .write_lead_notes("sa", "Ann said yes at noon.", 9_500)
        .unwrap();
    sync_at(&mut a.engine, &mut b.engine, 9_500);
    let b = b.restart().engine;
    let notes = b.lead_notes();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].by.to_string(), "one@alpha");
    assert_eq!(notes[0].text, "Ann said yes at noon.");
}

#[test]
fn notes_have_a_limit_also_from_elsewhere() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    let long = "x".repeat(MAX_LEAD_NOTES + 1);
    assert!(a.write_lead_notes("sa", &long, 2_000).is_err());
    let notes = LeadNotes {
        agent: "two".parse().unwrap(),
        text: "I led once.".into(),
    };
    let forged = Event::LeadNotes(Packed::new(&notes).unwrap());
    let sequence = b.versions().seen(b.id()) + 1;
    a.receive(vec![forge(2, sequence, 9_000, &forged)], 9_000)
        .unwrap();
    // It never led, so nobody reads them.
    assert!(a.lead_notes().is_empty());
}

#[test]
fn another_name_keeps_the_lead_and_why_it_leads() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    take(b, "sb", 9_000);
    let (old, name) = ("two@beta".parse().unwrap(), "web".parse().unwrap());
    b.rename_agent(&old, Some(name), 9_500).unwrap();
    sync_at(a, b, 9_600);
    assert_eq!(
        (leads(a).as_str(), leads(b).as_str()),
        ("web@beta", "web@beta")
    );
    assert_eq!(a.lead_change().unwrap().why, WHY);
}
