//! A machine whose murmur was changed, and logs that arrive in any order.

use std::collections::{BTreeMap, VecDeque};

use murmur_core::{Entry, VersionVector};
use murmur_engine::Engine;
use murmur_proto::{EntryId, Event};

use super::{forge, key, memory::Memory};

/// Repeatable, unlike a real source of randomness.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// Hands `engine` what `seed`'s machine would write next if it does not keep to
/// any rule. Returns the ID of the entry.
pub fn claim(engine: &mut Engine, seed: u8, millis: u64, event: &Event) -> EntryId {
    let author = key(seed).id();
    let sequence = engine.versions().seen(author) + 1;
    let entry = forge(seed, sequence, millis, event);
    let taken = engine.receive_from(Some(author), vec![entry], 1_000);
    assert_eq!(taken.unwrap(), 1, "{event:?}");
    EntryId { author, sequence }
}

/// `seed`'s machine after it got the same entries in an order of its own. Only
/// those of one author keep theirs, since machines insist on that.
pub fn shuffled(engine: &Engine, seed: u8, dice: &mut Dice) -> (Memory, Engine) {
    let everything = engine.missing_from(&VersionVector::default(), 10_000);
    let mut left: BTreeMap<_, VecDeque<Entry>> = BTreeMap::new();
    for entry in everything.unwrap() {
        left.entry(entry.author).or_default().push_back(entry);
    }
    let disk = Memory::new();
    let mut fresh = disk.engine(seed);
    while !left.is_empty() {
        let author = *left
            .keys()
            .nth(dice.roll(left.len() as u64) as usize)
            .unwrap();
        let next = left.get_mut(&author).unwrap();
        let count = next.len().min(1 + dice.roll(6) as usize);
        let some: Vec<_> = next.range(..count).cloned().collect();
        // It refuses an author that it does not know yet.
        if fresh.receive(some, 1_000).unwrap() == count {
            next.drain(..count);
        }
        left.retain(|_, next| !next.is_empty());
    }
    assert_eq!(fresh.versions(), engine.versions());
    (disk, fresh)
}
