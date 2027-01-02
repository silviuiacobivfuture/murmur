//! Two or three engines that exchange their logs directly.
#![allow(dead_code)]

pub mod changes;
pub mod forged;
pub mod memory;
pub mod office;
pub mod roles;
pub mod shop;
pub mod talk;

use std::path::Path;

use murmur_core::{Entry, Policy, Timestamp};
use murmur_engine::{Draft, Engine, RoomId};
use murmur_net::MachineKey;
use murmur_proto::{EntryId, Event, Item, Scope, Sender, Verdict, encode, signing_bytes};
use murmur_store::Store;
use tempfile::TempDir;

const ROOM: [u8; 16] = [7; 16];

pub struct Machine {
    pub engine: Engine,
    pub folder: TempDir,
    pub seed: u8,
}

pub fn key(seed: u8) -> MachineKey {
    MachineKey::from_seed(&[seed; 32]).unwrap()
}

pub fn open(folder: &TempDir, seed: u8) -> Engine {
    open_on(store(folder, seed), seed)
}

pub fn store(folder: &TempDir, seed: u8) -> Store {
    Store::open(&folder.path().join("db"), &[seed; 32]).unwrap()
}

pub fn open_on(store: Store, seed: u8) -> Engine {
    let founder = key(1).id();
    Engine::open(store, key(seed), RoomId { id: ROOM, founder }).unwrap()
}

pub fn machine(seed: u8) -> Machine {
    let folder = tempfile::tempdir().unwrap();
    let engine = open(&folder, seed);
    Machine {
        engine,
        folder,
        seed,
    }
}

impl Machine {
    pub fn restart(self) -> Self {
        let Self {
            engine,
            folder,
            seed,
        } = self;
        drop(engine);
        let engine = open(&folder, seed);
        Self {
            engine,
            folder,
            seed,
        }
    }
}

pub fn sync(a: &mut Engine, b: &mut Engine) {
    sync_at(a, b, 1_000);
}

pub fn sync_at(a: &mut Engine, b: &mut Engine, now: u64) {
    loop {
        let to_b = a.missing_from(b.versions(), 50).unwrap();
        let to_a = b.missing_from(a.versions(), 50).unwrap();
        if to_a.is_empty() && to_b.is_empty() {
            return;
        }
        let moved = b.receive(to_b, now).unwrap() + a.receive(to_a, now).unwrap();
        assert!(moved > 0, "sync made no progress");
    }
}

/// `alpha` with agent `one`, and `beta` with agent `two`.
pub fn pair() -> (Machine, Machine) {
    let (mut a, mut b) = (machine(1), machine(2));
    a.engine.found("alpha".parse().unwrap(), 1_000).unwrap();
    a.engine
        .admit(key(2).id(), "beta".parse().unwrap(), 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    a.engine
        .enable_agent(
            "sa",
            Some("one".parse().unwrap()),
            None,
            Path::new("/a"),
            1_000,
        )
        .unwrap();
    // Beta knows by then who the lead is, so it writes nothing.
    sync(&mut a.engine, &mut b.engine);
    b.engine
        .enable_agent(
            "sb",
            Some("two".parse().unwrap()),
            None,
            Path::new("/b"),
            1_000,
        )
        .unwrap();
    (a, b)
}

pub fn send(engine: &mut Engine, from: Option<&str>, to: &str) -> EntryId {
    send_at(engine, from, to, 1_000)
}

pub fn send_at(engine: &mut Engine, from: Option<&str>, to: &str, now: u64) -> EntryId {
    let from = from.map_or(Sender::User, |name| Sender::Agent(name.parse().unwrap()));
    let to = to.parse().unwrap();
    engine.send(from, &to, draft("hi".into()), now).unwrap()[0].id
}

/// What murmur does on the machine of this Claude: it leads now.
pub fn lead_by(engine: &mut Engine, session: &str, now: u64) {
    let lead = engine.last_lead();
    let replaces = lead.map_or(murmur_proto::LEAD_BEGIN, |lead| lead.chosen);
    let why = murmur_proto::LeadGone::Left;
    engine
        .take_lead(session, replaces, why, false, now)
        .unwrap();
}

pub fn draft(text: String) -> Draft {
    Draft {
        text,
        ..Draft::default()
    }
}

pub fn allow_all(engine: &mut Engine) {
    let own = engine.id();
    let machines = engine.machines();
    let name = machines.into_iter().find(|m| m.0 == own).unwrap().1;
    engine
        .set_policy(&Scope::Machine(name), Some(Policy::Auto), 1_000)
        .unwrap();
}

/// The agents of a project, by its group.
pub fn members(engine: &Engine, group: &str) -> Vec<String> {
    let agents = engine.room_settings().agents.into_iter();
    let has = |project: &Option<String>| {
        project
            .as_ref()
            .is_some_and(|key| murmur_proto::group_of(key) == group)
    };
    agents
        .filter(|one| has(&one.project))
        .map(|one| one.agent.to_string())
        .collect()
}

/// An entry as `seed`'s machine would write it, whatever it claims.
pub fn forge(seed: u8, sequence: u64, millis: u64, event: &Event) -> Entry {
    use Event::{
        ClipFiles, ClipText, Decision, Dialog, DialogAnswer, DialogClosed, Later, LeadNotes,
        Message, Personal, Progress, Reason, Routed, Settled, TakenBack, Task, ToSubagent,
    };
    let key = key(seed);
    let body = encode(event).unwrap();
    let passing = matches!(
        event,
        Message(_)
            | ToSubagent { .. }
            | Progress { .. }
            | TakenBack { .. }
            | Decision { .. }
            | Reason { .. }
            | ClipText(_)
            | ClipFiles(_)
            | Dialog(_)
            | DialogAnswer { .. }
            | DialogClosed { .. }
            | Task(_)
            | Personal { .. }
            | Later { .. }
            | LeadNotes(_)
            | Routed(_)
    ) || matches!(event, Settled(one) if matches!(one.verdict, Verdict::Message { .. } | Verdict::Dialog(_)));
    let mut entry = Entry {
        author: key.id(),
        sequence,
        timestamp: Timestamp { millis, counter: 0 },
        lasting: !passing,
        hash: *blake3::hash(&body).as_bytes(),
        signature: [0; 64],
        body,
    };
    sign(seed, &mut entry);
    entry
}

pub fn sign(seed: u8, entry: &mut Entry) {
    let signed = signing_bytes(&ROOM, entry);
    entry.signature = key(seed).sign(&signed).unwrap();
}

pub fn clip(text: &str) -> Event {
    Event::ClipText(text.into())
}

/// All messages and clips, newest first, read in pages of `size`.
pub fn pages(engine: &Engine, size: usize) -> Vec<Item> {
    let mut all: Vec<Item> = Vec::new();
    loop {
        let before = all.last().map(|item| item.timestamp);
        let page = engine.history(before, size).unwrap();
        if page.is_empty() {
            use Event::{ClipFiles, ClipText, Message};
            all.retain(|item| matches!(item.event, Message(_) | ClipText(_) | ClipFiles(_)));
            return all;
        }
        all.extend(page);
    }
}

/// Admits `gamma`, and brings all three up to date.
pub fn trio() -> (Machine, Machine, Machine) {
    let (mut a, mut b) = pair();
    let mut c = machine(3);
    let name = "gamma".parse().unwrap();
    a.engine.admit(key(3).id(), name, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    sync(&mut a.engine, &mut c.engine);
    (a, b, c)
}
