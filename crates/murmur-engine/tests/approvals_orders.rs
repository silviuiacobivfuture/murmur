//! Settings of a room end the same on every machine, whatever arrived first.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{
    changes::*,
    forged::{Dice, shuffled},
    memory::Memory,
    *,
};
use murmur_core::{Label, Policy::*};
use murmur_engine::Engine;
use murmur_proto::{AgentRoles, Author, NamedChange, RoomPatch, WorkRole};

fn name(text: &str) -> Label {
    text.parse().unwrap()
}

const AGENTS: [&str; 5] = ["a0@m1", "a1@m1", "a0@m2", "a1@m2", "a0@m3"];

fn random_change(dice: &mut Dice) -> NamedChange {
    let one = AGENTS[dice.roll(5) as usize];
    let policy = [None, Some(Block), Some(Ask), Some(Inbox), Some(Auto)][dice.roll(5) as usize];
    match dice.roll(8) {
        0..=2 => room(policy),
        3 => agent(one, policy),
        4 => include(one),
        5 => work(
            one,
            [None, Some("SHOP"), Some("CREW")][dice.roll(3) as usize],
        ),
        6 => NamedChange::RoomTasks {
            on: dice.roll(2) == 0,
        },
        _ => NamedChange::RoomLeadBegins {
            allowed: dice.roll(2) == 0,
        },
    }
}

fn random_step(engine: &mut Engine, dice: &mut Dice, now: u64) {
    let sessions = ["s0", "s1"];
    let session = sessions[dice.roll(2) as usize];
    let label = |dice: &mut Dice| name(&format!("a{}", dice.roll(3)));
    match dice.roll(12) {
        0..=1 => {
            let wanted = Some(label(dice));
            drop(engine.enable_agent(session, wanted, None, Path::new("/x"), now));
        }
        2 => drop(engine.disable_agent(session, now)),
        3 => {
            let text = Some(format!("text {}", dice.roll(9)));
            let patch = match dice.roll(3) {
                0 => RoomPatch {
                    purpose: text,
                    ..RoomPatch::default()
                },
                1 => RoomPatch {
                    rules: text,
                    ..RoomPatch::default()
                },
                _ => RoomPatch {
                    roles: vec![AgentRoles {
                        agent: at(1 + dice.roll(3) as u8, &format!("a{}", dice.roll(2))),
                        roles: WorkRole::ALL[dice.roll(2) as usize..].to_vec(),
                    }],
                    ..RoomPatch::default()
                },
            };
            drop(engine.set_room(Author::Somebody, patch, now));
        }
        _ => {
            let Ok(change) = engine.meant(random_change(dice)) else {
                return;
            };
            let Ok(id) = engine.ask_change(Author::Human, change, "", now) else {
                return;
            };
            let allow = dice.roll(5) > 0;
            let shown = engine
                .change_asked(id)
                .and_then(|change| engine.outcome(&change));
            engine
                .answer_change(id, allow, &shown.unwrap().seen, now)
                .unwrap();
        }
    }
}

/// Three machines that are apart most of the time, then two hundred others that get
/// the same entries in another order.
#[test]
fn any_order_of_the_entries_ends_the_same() {
    let mut with_settings = 0;
    for seed in 1..=20 {
        let mut dice = Dice::new(seed);
        let disks: Vec<_> = (0..3).map(|_| Memory::new()).collect();
        let mut engines: Vec<_> = (1..)
            .zip(&disks)
            .map(|(seed, disk)| disk.engine(seed))
            .collect();
        engines[0].found(name("m1"), 1_000).unwrap();
        for (seed, machine) in [(2, "m2"), (3, "m3"), (4, "m4")] {
            engines[0]
                .admit(key(seed).id(), name(machine), 1_000)
                .unwrap();
        }
        let agents = |engines: &mut Vec<Engine>| {
            for from in 0..3 {
                let (id, known) = (engines[from].id(), engines[from].agents());
                for to in (0..3).filter(|to| *to != from) {
                    engines[to].set_remote_agents(id, known.clone());
                }
            }
        };
        let meet = |engines: &mut Vec<Engine>, one: usize, other: usize| {
            let (low, high) = (one.min(other), one.max(other));
            let (left, right) = engines.split_at_mut(high);
            sync(&mut left[low], &mut right[0]);
        };
        for other in [1, 2] {
            meet(&mut engines, 0, other);
        }
        for step in 0..60 {
            let index = dice.roll(3) as usize;
            random_step(&mut engines[index], &mut dice, 2_000 + step);
            agents(&mut engines);
            if dice.roll(6) == 0 {
                let one = dice.roll(3) as usize;
                meet(&mut engines, one, (one + 1) % 3);
            }
        }
        for _ in 0..4 {
            for (one, other) in [(0, 1), (1, 2), (0, 2)] {
                meet(&mut engines, one, other);
            }
        }
        let agreed = view(&engines[0]);
        for engine in &engines {
            assert_eq!(view(engine), agreed, "seed {seed}");
        }
        for _ in 0..10 {
            let (_disk, fresh) = shuffled(&engines[0], 4, &mut dice);
            assert_eq!(view(&fresh), agreed, "seed {seed}");
        }
        let settings = engines[0].room_settings();
        with_settings += usize::from(settings.approval.is_some());
    }
    assert!(with_settings > 3, "{with_settings}");
}
