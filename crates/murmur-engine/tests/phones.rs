//! Phones and their passes, as every machine of their Human knows them.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forged::*, office::*, *};
use murmur_core::Label;
use murmur_engine::{Engine, EngineError, KnownPass};
use murmur_proto::{Event, PhoneId};

const FAR: u64 = 4_000_000_000_000;

fn phone(seed: u8) -> PhoneId {
    PhoneId([seed; 16])
}

fn named(seed: u8, name: Option<&str>) -> Event {
    Event::Phone {
        phone: phone(seed),
        name: name.map(|name| name.parse().unwrap()),
    }
}

fn pass(seed: u8, machine: u8, hash: u8) -> Event {
    Event::PhonePass {
        phone: phone(seed),
        machine: key(machine).id(),
        hash: [hash; 32],
        pairs: false,
    }
}

fn names(engine: &Engine) -> Vec<String> {
    let phones = engine.phones().into_iter();
    phones.map(|(_, name)| name.to_string()).collect()
}

fn name(text: &str) -> Option<Label> {
    Some(text.parse().unwrap())
}

#[test]
fn a_removed_phone_never_comes_back_whichever_came_first() {
    let (mut a, mut b) = pair();
    a.engine.set_phone(phone(1), name("pixel"), FAR).unwrap();
    a.engine.set_phone(phone(2), name("old"), 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    b.engine.set_phone(phone(1), name("anna"), 2_000).unwrap();
    // The network is split: one side removes what the other one renames.
    b.engine.set_phone(phone(2), None, 2_000).unwrap();
    a.engine.set_phone(phone(2), name("new"), 3_000).unwrap();
    assert_eq!(names(&a.engine), ["new", "pixel"]);
    sync(&mut a.engine, &mut b.engine);
    let mut b = b.restart();
    for engine in [&mut a.engine, &mut b.engine] {
        assert_eq!(names(engine), ["anna"]);
        assert!(engine.is_phone_removed(phone(2)));
        assert!(!engine.is_phone_removed(phone(1)));
        let again = engine.set_phone(phone(2), name("again"), 4_000);
        assert_eq!(again, Err(EngineError::PhoneRemoved));
        // Neither of these has anything to add.
        let before = engine.versions().clone();
        engine.set_phone(phone(2), None, 4_000).unwrap();
        engine.set_phone(phone(1), name("anna"), 4_000).unwrap();
        assert_eq!(*engine.versions(), before);
    }
}

#[test]
fn a_pass_is_for_one_machine_and_goes_with_its_phone() {
    let (mut a, mut b, mut c) = trio();
    let own = key(3).id();
    a.engine.give_pass(phone(1), own, [1; 32], 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    sync_at(&mut a.engine, &mut c.engine, 7_000);
    let mut c = c.restart();
    let found = c.engine.find_pass(&[1; 32]).unwrap();
    let known = KnownPass {
        phone: phone(1),
        pairs: false,
        since: 7_000,
        by: key(1).id(),
        at: found.at,
    };
    assert_eq!(found, known);
    assert_eq!(c.engine.find_pass(&[2; 32]), None);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.find_pass(&[1; 32]), None);
    }
    // It has no name before it is paired.
    assert!(c.engine.phones().is_empty());

    b.engine.set_phone(phone(1), None, 1_000).unwrap();
    sync(&mut b.engine, &mut c.engine);
    assert_eq!(c.engine.find_pass(&[1; 32]), None);
    let late = c.engine.give_pass(phone(1), own, [3; 32], 1_000);
    assert_eq!(late, Err(EngineError::PhoneRemoved));
}

/// Whoever stole a machine could have made passes before it was removed.
#[test]
fn what_a_removed_machine_gave_away_opens_nothing() {
    let (mut a, _, _) = trio();
    claim(&mut a.engine, 3, 1_000, &pass(1, 1, 1));
    claim(&mut a.engine, 2, 1_000, &pass(1, 1, 2));
    claim(&mut a.engine, 2, 1_000, &pass(2, 1, 4));
    assert!(a.engine.find_pass(&[1; 32]).is_some());
    a.engine.remove(&"gamma".parse().unwrap(), 2_000).unwrap();
    claim(&mut a.engine, 3, 1_000, &pass(1, 1, 3));
    claim(&mut a.engine, 3, 1_000, &named(1, None));
    let mut a = a.restart();
    assert_eq!(a.engine.find_pass(&[1; 32]), None);
    assert_eq!(a.engine.find_pass(&[3; 32]), None);
    // The phone could have come to that machine with a pass of the other one.
    assert_eq!(a.engine.find_pass(&[2; 32]), None);
    assert!(a.engine.find_pass(&[4; 32]).is_some());
    // What it is given now, it got from somebody who knows.
    claim(&mut a.engine, 2, 3_000, &pass(1, 1, 5));
    assert!(a.engine.find_pass(&[5; 32]).is_some());
    assert!(!a.engine.is_phone_removed(phone(1)));
}

/// Whoever stole a machine could name devices with it, and they stayed in the list of the
/// Human for ever.
#[test]
fn a_name_goes_with_the_machine_that_gave_it_until_another_one_gives_it() {
    let (mut a, mut b, _) = trio();
    b.engine.set_phone(phone(1), name("thief"), 1_000).unwrap();
    b.engine.set_phone(phone(2), name("pixel"), 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(names(&a.engine), ["pixel", "thief"]);
    let machines = a.engine.machines().into_iter();
    let mut second = machines.filter(|(id, _)| *id == key(2).id());
    let (_, second) = second.next().unwrap();
    a.engine.remove(&second, 2_000).unwrap();
    assert_eq!(names(&a.engine), [""; 0]);
    // It is signed in here too.
    a.engine.set_phone(phone(2), name("pixel"), 3_000).unwrap();
    assert_eq!(names(&a.engine), ["pixel"]);
    let a = a.restart();
    assert_eq!(names(&a.engine), ["pixel"]);
}

#[test]
fn a_guest_can_neither_let_a_phone_in_nor_shut_one_out() {
    let (mut a, mut b, _) = office();
    a.engine.set_phone(phone(1), name("pixel"), 1_000).unwrap();
    for event in [
        named(1, None),
        named(1, Some("mine")),
        named(2, Some("theirs")),
        pass(1, 1, 1),
    ] {
        claim(&mut a.engine, 2, FAR, &event);
    }
    let a_again = a.restart();
    assert_eq!(names(&a_again.engine), ["pixel"]);
    assert_eq!(a_again.engine.find_pass(&[1; 32]), None);
    let mut a = a_again;
    // Neither may the owner let one into the page of a guest.
    let beta = a.engine.give_pass(phone(1), key(2).id(), [1; 32], 1_000);
    assert!(matches!(beta, Err(EngineError::NotYours(_))));
    b.engine.set_phone(phone(3), name("bo"), 1_000).unwrap();
    assert_eq!(names(&b.engine), ["bo"]);
}

#[test]
fn any_order_of_delivery_leads_to_the_same_phones() {
    let view = |engine: &Engine| {
        // When it arrived is not the same everywhere.
        let pass = |n| engine.find_pass(&[n; 32]).map(|pass| pass.phone);
        let passes: Vec<_> = (0..12).map(pass).collect();
        let removed: Vec<_> = (0..6)
            .filter(|n| engine.is_phone_removed(phone(*n)))
            .collect();
        format!("{:?} {passes:?} {removed:?}", engine.phones())
    };
    let (mut known, mut valid) = (0, 0);
    for seed in 1..=10 {
        let mut dice = Dice::new(seed);
        let (mut a, _, mut c) = office();
        let delta = "delta".parse().unwrap();
        a.engine.admit(key(4).id(), delta, 1_000).unwrap();
        for step in 0..50 {
            let author = 2 + dice.roll(3) as u8;
            let millis = [1_000, 1_000 + step, 1, FAR][dice.roll(4) as usize];
            let seed = dice.roll(6) as u8;
            let event = match dice.roll(8) {
                0 if dice.roll(6) == 0 => named(seed, None),
                0..=3 => named(seed, Some(&format!("p{}", dice.roll(9)))),
                // Some repeat a hash.
                _ => {
                    let machine = [3, 3, 1, 2][dice.roll(4) as usize];
                    pass(seed, machine, dice.roll(12) as u8)
                }
            };
            claim(&mut a.engine, author, millis, &event);
            if step == 35 {
                a.engine.remove(&"delta".parse().unwrap(), 1_000).unwrap();
            }
        }
        sync(&mut a.engine, &mut c.engine);
        known += c.engine.phones().len();
        valid += (0..12)
            .filter(|n| c.engine.find_pass(&[*n; 32]).is_some())
            .count();
        for _ in 0..3 {
            let (disk, engine) = shuffled(&a.engine, 3, &mut dice);
            assert_eq!(view(&engine), view(&c.engine), "seed {seed}");
            drop(engine);
            assert_eq!(view(&disk.engine(3)), view(&c.engine), "seed {seed}");
        }
    }
    assert!(known >= 10 && valid >= 10, "{known} {valid}");
}

#[test]
fn a_new_pass_replaces_the_one_that_the_same_machine_gave() {
    let (mut a, mut b, mut c) = trio();
    let (own, first, second, other) = (key(3).id(), [1; 32], [2; 32], [3; 32]);
    let give = |engine: &mut Engine, hash, now| {
        engine.give_pass(phone(1), own, hash, now).unwrap();
    };
    give(&mut a.engine, first, 1_000);
    assert_eq!(a.engine.given_pass(&first, phone(1), own), Some(1_000));
    give(&mut a.engine, second, 2_000);
    give(&mut b.engine, other, 3_000);
    sync(&mut a.engine, &mut b.engine);
    sync(&mut a.engine, &mut c.engine);
    // The phone may have come from either of the two.
    let newest = [first, second, other].map(|hash| c.engine.is_newest_pass(&hash));
    assert_eq!(newest, [false, true, true]);
    assert!(!c.engine.is_newest_pass(&[4; 32]));
    let engine = &a.engine;
    assert_eq!(engine.given_pass(&first, phone(1), own), None);
    assert!(engine.given_pass(&second, phone(1), own).is_some());
    assert_eq!(engine.given_pass(&second, phone(2), own), None);
    assert_eq!(engine.given_pass(&second, phone(1), key(2).id()), None);
    assert_eq!(engine.given_pass(&other, phone(1), own), None);

    assert_eq!(c.engine.pass_like([2; 16]), Some(second));
    assert_eq!(c.engine.pass_like([9; 16]), None);
    assert_eq!(c.engine.pass_like([0; 16]), None);
}
