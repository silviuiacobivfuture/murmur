//! Machines whose version of murmur can change.
#![allow(dead_code)]

use std::path::Path;

use murmur_core::VersionVector;
use murmur_engine::{Engine, RoomId};
use murmur_proto::{EntryId, Event, decode};
use tempfile::TempDir;

use crate::common::*;

pub const OLD: &str = "0.4.0";
pub const NEW: &str = "0.5.0";

/// A machine, and which version runs on it. `None` knows nothing of the rule,
/// and nothing of `Event::Later`, as 0.3.1.
pub struct Desk {
    engine: Option<Engine>,
    folder: TempDir,
    seed: u8,
}

impl Desk {
    pub fn new(seed: u8, version: Option<&str>) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut desk = Self {
            engine: None,
            folder,
            seed,
        };
        desk.run(version);
        desk
    }

    /// Starts again, maybe with another version.
    pub fn run(&mut self, version: Option<&str>) {
        self.engine = None;
        let room = RoomId {
            id: [7; 16],
            founder: key(1).id(),
        };
        let store = store(&self.folder, self.seed);
        let engine = Engine::open_as(store, key(self.seed), room, version);
        self.engine = Some(engine.unwrap());
    }

    pub fn get(&mut self) -> &mut Engine {
        self.engine.as_mut().unwrap()
    }

    pub fn agent(&mut self, session: &str, name: &str) {
        let name = name.parse().unwrap();
        let folder = Path::new("/a");
        let engine = self.get();
        engine
            .enable_agent(session, Some(name), None, folder, 1_000)
            .unwrap();
        allow_all(engine);
    }

    pub fn texts(&mut self, session: &str) -> Vec<String> {
        let items = self.get().ready(session, false).unwrap();
        let ids: Vec<_> = items.iter().map(|item| item.id).collect();
        self.get().delivered(session, &ids, 2_000).unwrap();
        let texts = items.into_iter().map(|item| match item.event {
            Event::Message(message) => message.text,
            other => panic!("{other:?}"),
        });
        texts.collect()
    }

    pub fn say(&mut self, to: &str, text: &str) -> EntryId {
        let to = to.parse().unwrap();
        let from = murmur_proto::Sender::User;
        let sent = self.get().send(from, &to, draft(text.into()), 1_000);
        sent.unwrap()[0].id
    }
}

/// Connects two machines: their entries arrive first, then what they say about
/// themselves, and then what follows from that.
pub fn meet(a: (&mut Desk, Option<&str>), b: (&mut Desk, Option<&str>), now: u64) {
    let (one, other) = (a.0.get(), b.0.get());
    exchange(one, other, now);
    let (first, second) = (one.id(), other.id());
    one.heard_version(second, b.1, now).unwrap();
    other.heard_version(first, a.1, now).unwrap();
    exchange(one, other, now);
}

pub fn exchange(a: &mut Engine, b: &mut Engine, now: u64) {
    let (first, second) = (a.id(), b.id());
    loop {
        let to_b = a.missing_from(b.versions(), 50).unwrap();
        let to_a = b.missing_from(a.versions(), 50).unwrap();
        if to_a.is_empty() && to_b.is_empty() {
            return;
        }
        b.receive_from(Some(first), to_b, now).unwrap();
        a.receive_from(Some(second), to_a, now).unwrap();
    }
}

/// `alpha` with agent `one` and `beta` with agent `two`, both with `OLD`.
pub fn both() -> (Desk, Desk) {
    let (mut a, mut b) = (Desk::new(1, Some(OLD)), Desk::new(2, Some(OLD)));
    a.get().found("alpha".parse().unwrap(), 1_000).unwrap();
    let name = "beta".parse().unwrap();
    a.get().admit(key(2).id(), name, 1_000).unwrap();
    meet((&mut a, Some(OLD)), (&mut b, Some(OLD)), 1_000);
    a.agent("sa", "one");
    meet((&mut a, Some(OLD)), (&mut b, Some(OLD)), 1_000);
    b.agent("sb", "two");
    meet((&mut a, Some(OLD)), (&mut b, Some(OLD)), 1_000);
    (a, b)
}

pub fn is_later(engine: &Engine, id: EntryId) -> bool {
    let mut before = VersionVector::default();
    for range in engine.versions().missing_from(&VersionVector::default()) {
        let is_author = range.author == id.author;
        let last = if is_author {
            id.sequence - 1
        } else {
            range.last
        };
        for sequence in 1..=last {
            before.advance(range.author, sequence);
        }
    }
    let entries = engine.missing_from(&before, 1).unwrap();
    matches!(decode(&entries[0].body), Ok(Event::Later { .. }))
}
