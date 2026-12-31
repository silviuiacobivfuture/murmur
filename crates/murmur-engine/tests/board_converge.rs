//! Tasks are the same on every machine, whatever order the entries came in, also
//! where old ones were deleted.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{memory::Memory, shop::*, *};
use murmur_core::{Entry, VersionVector};
use murmur_engine::{Engine, Retention};
use murmur_proto::{Author, Level, Preset, Risk, TaskAct, TaskId, TaskState};

const DAY: u64 = 24 * 60 * 60 * 1000;

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

fn any_act(dice: &mut Dice, task: TaskId, other: TaskId) -> TaskAct {
    let why = || "x".to_owned();
    let to = agent(2, ["two", "eye"][dice.roll(2)]);
    match dice.roll(20) {
        0..=2 => give(&task, to),
        3 | 4 => TaskAct::Begin { task },
        5 | 6 => finish(&task),
        7 => give_back(&task),
        8 => TaskAct::Accept { task },
        12 => proof(&task, &[TRIED]),
        14 => TaskAct::Risk {
            task,
            risk: Risk::ALL[dice.roll(Risk::ALL.len())],
        },
        15 | 16 => TaskAct::Plan {
            task,
            goal: dice.roll(3) == 0,
            part_of: (dice.roll(2) == 0).then(|| other.clone()),
            after: (dice.roll(2) == 0).then(|| vec![other]),
            asks: Vec::new(),
            note: String::new(),
        },
        18 => TaskAct::Checked {
            task,
            command: "make check".into(),
            passed: (dice.roll(2) == 0).then_some(1),
        },
        17 => TaskAct::Follow {
            task,
            to: [TaskState::InWork, TaskState::Review][dice.roll(2)],
        },
        9 => TaskAct::Stop { task, why: why() },
        10 => TaskAct::Review { task, by: to },
        11 => TaskAct::Cancel { task, why: why() },
        _ => TaskAct::Move {
            task,
            to: TaskState::ToDo,
            why: why(),
        },
    }
}

/// Both machines do things without always knowing of each other.
fn play(seed: u64, a: &mut Engine, b: &mut Engine) -> usize {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut done = 0;
    // For the one that joins later. Nobody else is told of tasks.
    a.admit(key(3).id(), "gamma".parse().unwrap(), 1_000)
        .unwrap();
    for step in 0..180_u64 {
        let now = 2_000 + step * 10;
        if dice.roll(5) == 0 {
            sync_at(a, b, now);
        }
        let on_a = dice.roll(2) == 0;
        let engine = if on_a { &mut *a } else { &mut *b };
        let who = match (dice.roll(3), on_a) {
            (0, _) => Author::Human,
            (1, _) | (_, true) if on_a => by("one"),
            (1, _) => by("two"),
            _ => by("eye"),
        };
        let tasks = engine.tasks();
        let acted = if tasks.is_empty() || dice.roll(12) == 0 {
            engine.act(
                who,
                new(&format!("Matter{step} thing{step}")),
                None,
                false,
                now,
            )
        } else {
            let task = tasks[dice.roll(tasks.len())].id.clone().unwrap();
            let other = tasks[dice.roll(tasks.len())].id.clone().unwrap();
            let what = any_act(&mut dice, task, other);
            engine.act(who, what, None, false, now)
        };
        done += usize::from(acted.is_ok());
        // Alpha asks Plane, which refuses some.
        if dice.roll(3) == 0
            && let Some((entry, act)) = a.unsent().into_iter().next()
        {
            let is_new = matches!(act.act, TaskAct::New { .. });
            let refused = (!is_new && dice.roll(4) == 0).then(|| "changed".to_owned());
            let task = is_new.then(|| in_plane(step as u32));
            let act = TaskAct::Carried {
                entry,
                task,
                refused,
                key: None,
            };
            a.act_alone(Author::Somebody, act, vec![], now).unwrap();
        }
    }
    sync_at(a, b, 10_000);
    done
}

/// All entries, in an order in which only those of one machine stay in line.
fn shuffled(engine: &Engine, dice: &mut Dice) -> Vec<Entry> {
    let all = engine
        .missing_from(&VersionVector::default(), 100_000)
        .unwrap();
    let mut lines: Vec<Vec<Entry>> = Vec::new();
    for entry in all {
        match lines.iter_mut().find(|line| line[0].author == entry.author) {
            Some(line) => line.push(entry),
            None => lines.push(vec![entry]),
        }
    }
    let mut mixed = Vec::new();
    while !lines.is_empty() {
        let line = dice.roll(lines.len());
        mixed.push(lines[line].remove(0));
        lines.retain(|line| !line.is_empty());
    }
    mixed
}

#[test]
fn any_order_of_entries_leads_to_the_same_tasks() {
    let mut states = std::collections::BTreeSet::new();
    for seed in 1..=9 {
        let (mut a, mut b) = shop();
        // In the last three the Human turned the checks off.
        if seed > 6 {
            change(&mut a.engine, level(Level::of(Preset::Off)));
            sync(&mut a.engine, &mut b.engine);
        }
        let done = play(seed, &mut a.engine, &mut b.engine);
        assert!(done > 30, "seed {seed}: only {done} things happened");
        let agreed = a.engine.tasks();
        states.extend(agreed.iter().map(|task| task.info.state));
        assert_eq!(b.engine.tasks(), agreed, "seed {seed}");
        assert_eq!(b.engine.unsent(), a.engine.unsent(), "seed {seed}");
        let mut dice = Dice(seed);
        for _ in 0..2 {
            let mut c = Memory::new().engine(3);
            // Those of a machine that is not known yet are refused, and sent again.
            while c.versions() != a.engine.versions() {
                for entry in shuffled(&a.engine, &mut dice) {
                    c.receive(vec![entry], 10_000).unwrap();
                }
            }
            assert_eq!(c.tasks(), agreed, "seed {seed}");
        }
        let again = a.restart();
        assert_eq!(again.engine.tasks(), agreed, "seed {seed}");
    }
    assert!(states.len() >= 4, "{states:?}");
}

#[test]
fn old_acts_go_together_and_those_of_open_tasks_stay() {
    for seed in 20..=23 {
        let (mut a, mut b) = shop();
        play(seed, &mut a.engine, &mut b.engine);
        let (a, b) = (&mut a.engine, &mut b.engine);
        let before = a.tasks();
        let needed: Vec<_> = before
            .iter()
            .filter(|task| task.info.state.is_open() || !task.info.sent)
            .cloned()
            .collect();
        let strict = Retention {
            messages: Some(1),
            clips: Some(1),
            bytes: Some(1),
        };
        b.set_retention(strict, 10_000).unwrap();
        while b.clean(20 * DAY).unwrap() {}
        assert_eq!(b.tasks(), before, "seed {seed}: a month is not over");
        while b.clean(60 * DAY).unwrap() {}
        assert_eq!(b.tasks(), needed, "seed {seed}");
        // One that joins and hears only from the cleaned machine sees the same.
        let mut c = Memory::new().engine(3);
        sync_at(b, &mut c, 60 * DAY);
        assert_eq!(c.tasks(), needed, "seed {seed}");
        // What the other machine still has does not bring anything back.
        sync_at(a, b, 60 * DAY);
        assert_eq!(b.tasks(), needed, "seed {seed}");
    }
}
