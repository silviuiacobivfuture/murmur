//! Machines that hold the same entries agree, in whatever order they came.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;

use common::{memory::Memory, *};
use murmur_core::Address;
use murmur_engine::{Engine, Retention};
use murmur_proto::{Author, Delivery, EntryId, Event, Item};

const DAY: u64 = 24 * 60 * 60 * 1000;
const MACHINES: u8 = 5;

/// Repeatable, unlike a real source of randomness.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> Option<T> {
        let index = self.roll(from.len().max(1) as u64);
        from.get(index as usize).cloned()
    }
}

struct World {
    dice: Dice,
    disks: Vec<Memory>,
    engines: Vec<Engine>,
    /// Whether anyone ever admitted a machine. Others cannot write.
    admitted: Vec<bool>,
    now: u64,
}

#[derive(Debug)]
struct View {
    members: Vec<String>,
    /// Of another Human only their own agents are shown, so `None` there.
    room: Option<String>,
    versions: murmur_core::VersionVector,
}

impl PartialEq for View {
    fn eq(&self, other: &Self) -> bool {
        let rooms = self.room.as_ref().zip(other.room.as_ref());
        self.members == other.members
            && self.versions == other.versions
            && rooms.is_none_or(|(one, other)| one == other)
    }
}

fn view(engine: &Engine) -> View {
    let machines = engine.machines().into_iter();
    View {
        members: machines
            .map(|(id, name)| format!("{:?} {name} {:?}", id.0[0], engine.human_of(id)))
            .collect(),
        room: engine.is_owners().then(|| changes::view(engine)),
        versions: engine.versions().clone(),
    }
}

fn states(engine: &Engine) -> BTreeMap<EntryId, Option<Delivery>> {
    let messages = |item: &Item| matches!(item.event, Event::Message(_));
    let items = pages(engine, 100).into_iter().filter(messages);
    items.map(|item| (item.id, item.state)).collect()
}

impl World {
    fn new(seed: u64) -> Self {
        let disks: Vec<_> = (0..MACHINES).map(|_| Memory::new()).collect();
        let engines = (1..).zip(&disks).map(|(seed, disk)| disk.engine(seed));
        let mut engines: Vec<_> = engines.collect();
        engines[0].found("m1".parse().unwrap(), 1_000).unwrap();
        Self {
            dice: Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            disks,
            engines,
            admitted: (0..MACHINES).map(|n| n == 0).collect(),
            now: 2_000,
        }
    }

    fn restart(&mut self, index: usize) {
        // The old one must close its database first.
        self.engines[index] = Memory::new().engine(99);
        self.engines[index] = self.disks[index].engine(index as u8 + 1);
    }

    fn step(&mut self) {
        self.now += self.dice.roll(3);
        let index = self.dice.roll(u64::from(MACHINES)) as usize;
        // One in ten has a clock that is wrong by years.
        let now = match self.dice.roll(10) {
            0 => self.now + 1_000 * DAY,
            1 => 5,
            _ => self.now,
        };
        let other = self.dice.roll(u64::from(MACHINES)) as u8 + 1;
        let label = format!("m{}", self.dice.roll(8)).parse().unwrap();
        let kind = match self.admitted[index] {
            true => self.dice.roll(24),
            false => 99,
        };
        let names: Vec<_> = self.engines[index]
            .machines()
            .iter()
            .map(|m| m.1.clone())
            .collect();
        let named = self.dice.pick(&names);
        let engine = &mut self.engines[index];
        // Whatever a machine refuses to do is of no interest here.
        match (kind, named) {
            // One in three is invited. Only the owner's machines can do that.
            (2, _) if engine.is_owners() => {
                let human = format!("human{}", self.dice.roll(1_000)).parse().unwrap();
                let machine = key(other).id();
                drop(engine.admit_human(human, machine, label, now));
                self.admitted[usize::from(other) - 1] = true;
            }
            (0..=2, _) => {
                engine.admit(key(other).id(), label, now).unwrap();
                self.admitted[usize::from(other) - 1] = true;
            }
            (14, _) => engine.declare_human(now).unwrap(),
            (12, _) => {
                let name = Some(format!("agent{}", self.dice.roll(3)).parse().unwrap());
                let folder = "/x".as_ref();
                drop(engine.enable_agent("s", name, None, folder, now));
            }
            (13, _) => drop(engine.disable_agent("s", now)),
            (3, Some(name)) => drop(engine.remove(&name, now)),
            (4..=5, Some(name)) => drop(engine.rename_machine(&name, label, now)),
            (6..=8, Some(machine)) => {
                let agent = format!("agent{}", self.dice.roll(3)).parse().unwrap();
                let agent = Address { agent, machine }.to_string();
                let key = [Some("SHOP"), Some("CREW"), None][self.dice.roll(3) as usize];
                if let Ok(id) = changes::ask(engine, Author::Human, changes::work(&agent, key)) {
                    drop(changes::accept(engine, id));
                }
            }
            (9..=10, Some(name)) => {
                let to = format!("agent{}@{name}", self.dice.roll(3))
                    .parse()
                    .unwrap();
                drop(engine.send(murmur_proto::Sender::User, &to, draft("x".into()), now));
            }
            (11, _) => self.restart(index),
            _ => {
                let from = self.dice.roll(u64::from(MACHINES)) as usize;
                self.deliver(from, index);
            }
        }
    }

    /// Moves a few entries, some of them twice and not all in order.
    fn deliver(&mut self, from: usize, to: usize) {
        let limit = 1 + self.dice.roll(6) as usize;
        let seen = self.engines[to].versions().clone();
        let mut entries = self.engines[from].missing_from(&seen, limit).unwrap();
        if self.dice.roll(4) == 0 && entries.len() > 1 {
            let last = entries.len() as u64;
            let (a, b) = (self.dice.roll(last), self.dice.roll(last));
            entries.swap(a as usize, b as usize);
            entries.push(entries[0].clone());
        }
        self.engines[to].receive(entries, self.now).unwrap();
    }

    /// Exchanges everything until nothing is new anywhere.
    fn settle(&mut self) {
        for _ in 0..50 {
            let mut moved = 0;
            for from in 0..self.engines.len() {
                for to in 0..self.engines.len() {
                    let seen = self.engines[to].versions().clone();
                    let entries = self.engines[from].missing_from(&seen, 1_000).unwrap();
                    moved += self.engines[to].receive(entries, self.now).unwrap();
                }
            }
            if moved == 0 {
                return;
            }
        }
        panic!("they never stopped talking");
    }

    /// Which agents a machine has, the others hear from it.
    fn hear(&mut self) {
        let known: Vec<_> = self
            .engines
            .iter()
            .map(|one| (one.id(), one.agents()))
            .collect();
        for engine in &mut self.engines {
            let own = engine.id();
            for (id, agents) in known.iter().filter(|one| one.0 != own) {
                engine.set_remote_agents(*id, agents.clone());
            }
        }
    }

    fn agree(&mut self, seed: u64) -> View {
        self.hear();
        let owners = |engine: &&Engine| engine.is_owners();
        let first = self.engines.iter().find(owners);
        let first = view(first.unwrap_or(&self.engines[0]));
        for engine in &self.engines {
            assert_eq!(view(engine), first, "seed {seed}");
        }
        first
    }
}

#[test]
fn any_order_of_delivery_leads_to_the_same_state() {
    let (mut most, mut removed) = (0, 0);
    for seed in 1..=15 {
        let mut world = World::new(seed);
        for _ in 0..120 {
            world.step();
        }
        world.settle();
        let agreed = world.agree(seed);
        let messages = states(&world.engines[0]);
        for index in 0..usize::from(MACHINES) {
            assert_eq!(states(&world.engines[index]), messages, "seed {seed}");
            world.restart(index);
            assert_eq!(states(&world.engines[index]), messages, "seed {seed}");
        }
        assert_eq!(world.agree(seed), agreed, "seed {seed}");
        most = most.max(agreed.members.len());
        removed += usize::from(agreed.members.len() < 2);
    }
    // The test is of no use if nothing ever happens.
    assert!(most >= 4 && removed < 12, "{most} {removed}");
}

#[test]
fn cleaned_and_uncleaned_machines_agree_and_so_does_one_that_joins() {
    for seed in 100..=106 {
        let mut world = World::new(seed);
        for _ in 0..100 {
            world.step();
        }
        world.settle();
        world.now += 40 * DAY;
        let strict = Retention {
            messages: Some(1),
            clips: Some(1),
            bytes: None,
        };
        for index in [1, 3] {
            let engine = &mut world.engines[index];
            engine.set_retention(strict, world.now).unwrap();
            while engine.clean(world.now).unwrap() {}
        }
        world.now += 20 * DAY;
        while world.engines[1].clean(world.now).unwrap() {}
        let kept = world.engines[1].storage().unwrap().kept;
        assert!(kept <= world.engines[0].storage().unwrap().kept);
        for _ in 0..60 {
            world.step();
        }
        world.settle();
        // A machine that has nothing yet gets it all from a cleaned one.
        world.disks.push(Memory::new());
        world.engines.push(world.disks[5].engine(6));
        while world.engines[5].versions() != world.engines[1].versions() {
            world.deliver(1, 5);
        }
        world.hear();
        assert_eq!(view(&world.engines[5]), view(&world.engines[1]));
        world.settle();
        let agreed = world.agree(seed);
        for index in 0..6 {
            world.restart(index);
        }
        assert_eq!(world.agree(seed), agreed, "seed {seed}");
    }
}
