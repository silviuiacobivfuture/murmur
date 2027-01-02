//! Until 0.8 the Human chose the lead. The one that a room has on the day of the update
//! stays, and no such entry counts any more after that: whoever wrote it, whatever its
//! time is, and in whatever order it arrives.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{
    forged::{Dice, claim, shuffled},
    roles::id,
    *,
};
use murmur_core::MachineId;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    AgentRef, Author, Change, EntryId, Event, Held, LEAD_BEGIN, LeadStep, Packed, Refused,
};

fn chose(machine: MachineId, agent: &str) -> Event {
    let agent = agent.parse().unwrap();
    Event::Lead { machine, agent }
}

fn kept(choice: Option<EntryId>) -> Event {
    Event::LeadStep(Packed::new(&LeadStep::Kept { choice }).unwrap())
}

fn leads(engine: &Engine) -> String {
    let lead = engine.last_lead().unwrap();
    let machine = engine.last_name(lead.machine).unwrap();
    format!("{}@{machine}", lead.agent)
}

/// A room from before the update, in which the Human chose `two@beta`.
fn old_room() -> (Machine, Machine) {
    let (mut a, mut b) = (machine(1), machine(2));
    a.engine.found("alpha".parse().unwrap(), 1_000).unwrap();
    let beta = "beta".parse().unwrap();
    a.engine.admit(key(2).id(), beta, 1_000).unwrap();
    claim(&mut a.engine, 1, 1_100, &chose(id(1), "one"));
    claim(&mut a.engine, 1, 1_200, &chose(id(2), "two"));
    sync(&mut a.engine, &mut b.engine);
    for (engine, session, name) in [(&mut a.engine, "sa", "one"), (&mut b.engine, "sb", "two")] {
        let name = Some(name.parse().unwrap());
        engine
            .enable_agent(session, name, None, Path::new("/a"), 1_300)
            .unwrap();
    }
    sync(&mut a.engine, &mut b.engine);
    (a, b)
}

#[test]
fn the_lead_of_the_day_of_the_update_stays() {
    let (mut a, mut b) = old_room();
    let (a, b) = (&mut a.engine, &mut b.engine);
    assert_eq!(a.lead().unwrap().to_string(), "two@beta");
    // Each machine does this when it starts, and only the first time counts.
    for now in [2_000, 2_100] {
        a.keep_lead(false, now).unwrap();
        b.keep_lead(false, now).unwrap();
    }
    sync_at(a, b, 2_200);
    for engine in [&*a, &*b] {
        assert_eq!(engine.lead().unwrap().to_string(), "two@beta");
        // The list of machines says so.
        assert!(engine.kept_old_lead() && !engine.has_old_lead());
    }
}

/// What a machine wrote that was not updated yet, or a program that forges entries.
#[test]
fn no_choice_of_the_human_counts_after_that() {
    for millis in [5, 1_150, 1_250, 9_000, 4_000_000_000_000] {
        let (mut a, _) = old_room();
        let a = &mut a.engine;
        a.keep_lead(false, 2_000).unwrap();
        claim(a, 2, millis, &chose(id(1), "one"));
        assert_eq!(leads(a), "two@beta", "{millis}");
        // Nor does a second word about which one is kept.
        let late = claim(a, 2, 9_100, &chose(id(1), "one"));
        claim(a, 2, 9_200, &kept(Some(late)));
        claim(a, 2, 9_300, &kept(None));
        assert_eq!(leads(a), "two@beta", "{millis}");
    }
}

#[test]
fn a_room_of_this_version_never_had_one() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    // Whoever makes a room says so at once.
    a.keep_lead(true, 1_000).unwrap();
    sync(a, b);
    for millis in [5, 9_000] {
        claim(a, 2, millis, &chose(id(2), "two"));
    }
    assert_eq!(a.lead().unwrap().to_string(), "one@alpha");
    // What does not exist cannot be kept either, and hides nothing.
    let nothing = EntryId {
        author: id(2),
        sequence: 999,
    };
    claim(a, 2, 1, &kept(Some(nothing)));
    claim(a, 2, 2, &kept(Some(LEAD_BEGIN)));
    assert_eq!(a.lead().unwrap().to_string(), "one@alpha");
}

/// A machine that just joined takes the room for an empty one until it has read the log.
#[test]
fn a_second_first_lead_replaces_nobody() {
    let (mut a, mut b) = (machine(1), machine(2));
    let (a, b) = (&mut a.engine, &mut b.engine);
    a.found("alpha".parse().unwrap(), 1_000).unwrap();
    a.admit(key(2).id(), "beta".parse().unwrap(), 1_000)
        .unwrap();
    sync(a, b);
    for (engine, session, name, now) in
        [(&mut *a, "sa", "one", 2_000), (&mut *b, "sb", "two", 9_000)]
    {
        let name = Some(name.parse().unwrap());
        engine
            .enable_agent(session, name, None, Path::new("/a"), now)
            .unwrap();
    }
    assert_eq!(leads(b), "two@beta");
    sync_at(a, b, 9_100);
    assert_eq!(
        (leads(a), leads(b)),
        ("one@alpha".into(), "one@alpha".into())
    );
}

#[test]
fn all_machines_agree_in_whatever_order_they_hear_of_it() {
    for seed in 1..=40 {
        let mut dice = Dice::new(seed);
        let (mut a, _) = old_room();
        let a = &mut a.engine;
        let mut known = vec![a.last_lead().unwrap().chosen];
        for _ in 0..12 {
            let author = 1 + dice.roll(2) as u8;
            let millis = 1_000 + dice.roll(3_000);
            let one = known[dice.roll(known.len() as u64) as usize];
            let event = match dice.roll(4) {
                0 => kept(Some(one)),
                1 if dice.roll(3) == 0 => kept(None),
                _ => chose(id(1 + dice.roll(2) as u8), "one"),
            };
            known.push(claim(a, author, millis, &event));
        }
        for own in [1, 2] {
            let (disk, engine) = shuffled(a, own, &mut dice);
            assert_eq!(engine.last_lead(), a.last_lead(), "seed {seed}");
            drop(engine);
            assert_eq!(disk.engine(own).last_lead(), a.last_lead(), "seed {seed}");
        }
    }
}

/// An agent can still ask with an older program, or a wish waits from before the update.
#[test]
fn nobody_asks_for_a_lead_any_more() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    let two = AgentRef {
        machine: id(2),
        agent: "two".parse().unwrap(),
    };
    let wishes = [
        Change::Lead { agent: two },
        Change::StartLead {
            machine: id(1),
            folder: None,
        },
    ];
    for change in wishes {
        for by in [Author::Human, Author::Agent("one".parse().unwrap())] {
            let refused = a.ask_change(by.clone(), change.clone(), "", 2_000);
            let always = EngineError::Refused(Refused::Held(Held::LeadAlways));
            assert_eq!(refused.unwrap_err(), always);
            assert!(a.make_change(by, change.clone(), 2_000).is_err());
        }
        let old = Event::ChangeAsked {
            by: Author::Agent("two".parse().unwrap()),
            change: Packed::new(&change).unwrap(),
            why: String::new(),
        };
        let old = claim(a, 2, 2_000, &old);
        assert!(a.changes().is_empty());
        assert!(a.answer_change(old, true, "", 2_100).is_err());
    }
    assert_eq!(a.lead().unwrap().to_string(), "one@alpha");
}
