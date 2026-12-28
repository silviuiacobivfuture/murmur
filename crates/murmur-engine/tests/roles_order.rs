//! Machines that hold the same entries agree about roles, in whatever order they
//! came.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forged::*, office::*, roles::*};
use murmur_engine::Engine;
use murmur_proto::{EntryId, Event, Role, RoleEnd};

const FAR: u64 = 4_000_000_000_000;

/// Random entries, by machines that keep to no rule, by a guest, and by one that
/// is removed at some point.
fn write_anything(engine: &mut Engine, dice: &mut Dice) {
    let removal = 40 + dice.roll(80);
    let chosen = engine.lead().unwrap().chosen;
    let mut requests = vec![chosen];
    for step in 0..80 {
        // The guest writes less, since nothing of theirs counts.
        let author = [2, 3, 4, 3, 4][dice.roll(5) as usize];
        // Some have the same time, and some are far too early or late.
        let millis = [1_000, 1_000 + step, 1, FAR][dice.roll(4) as usize];
        // Mostly those of the owner, but also a guest's and one nobody knows.
        let mut machine = || id([3, 4, 3, 4, 3, 1, 3, 1, 2, 5][dice.roll(10) as usize]);
        let (one, other) = (machine(), machine());
        // Mostly a recent one, or hardly any would get both answers.
        let newest = requests.len() - 1;
        let known = requests[newest - dice.roll(3).min(newest as u64) as usize];
        // One that nobody has written yet, but may.
        let ahead = EntryId {
            author: id(author),
            sequence: engine.versions().seen(id(author)) + 1 + dice.roll(4),
        };
        let request = [known, known, known, ahead][dice.roll(4) as usize];
        let role = [Role::Main, Role::Home][dice.roll(2) as usize];
        let ends = [RoleEnd::Withdrawn, RoleEnd::Done];
        let how = ends[dice.roll(2) as usize];
        let is = |dice: &mut Dice| dice.roll(2) == 0;
        let event = match dice.roll(12) {
            0 => Event::Main {
                page: is(dice),
                main: one,
                order: vec![one, other, one],
            },
            1 => Event::SessionHome { machine: one },
            2..=4 => Event::RoleAsked {
                role,
                holder: one,
                to: other,
            },
            5..=9 => answer(request, is(dice), is(dice)),
            10 if dice.roll(4) == 0 => close(request, how),
            10 => Event::OrchestratorWait { chosen },
            _ => Event::Orchestrator {
                machine: one,
                agent: "one".parse().unwrap(),
            },
        };
        let entry = claim(engine, author, millis, &event);
        if matches!(event, Event::RoleAsked { .. }) {
            requests.push(entry);
        }
        if step == removal {
            engine.remove(&"delta".parse().unwrap(), 1_000).unwrap();
        }
    }
}

#[test]
fn any_order_of_delivery_leads_to_the_same_roles() {
    let (mut open, mut answered) = (0, 0);
    for seed in 1..=6 {
        let mut dice = Dice::new(seed);
        let (mut a, _, _) = office();
        let delta = "delta".parse().unwrap();
        a.engine.admit(id(4), delta, 1_000).unwrap();
        write_anything(&mut a.engine, &mut dice);
        let expected = view(&a.engine);
        for asked in a.engine.roles_asked() {
            open += 1;
            let sides = asked.by_holder.is_some() || asked.by_receiver.is_some();
            answered += usize::from(sides);
        }
        for own in [1, 3, 1, 3] {
            let (disk, engine) = shuffled(&a.engine, own, &mut dice);
            assert_eq!(view(&engine), expected, "seed {seed}, machine {own}");
            drop(engine);
            let engine = disk.engine(own);
            assert_eq!(view(&engine), expected, "seed {seed}, after a restart");
        }
    }
    // The test is of no use if nothing ever happens.
    assert!(open >= 6 && answered >= 3, "{open} {answered}");
}
