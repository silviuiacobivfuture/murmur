//! A start with much history must find everything as it was.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{memory::Memory, *};
use murmur_engine::Engine;
use murmur_net::MachineKey;
use murmur_proto::{Delivery, EntryId, Event, Message, Sender};

/// More than the reports that are kept about messages nobody has heard of.
const MESSAGES: u64 = 10_500;

/// Seeds of the founder's peer, with a smaller and a larger ID than its own.
/// The log is stored in the order of these IDs.
fn peers() -> [u8; 2] {
    let founder = key(1).id();
    let find = |smaller: bool| {
        let mut seeds = 2..=u8::MAX;
        seeds.find(|seed| (key(*seed).id() < founder) == smaller)
    };
    [find(true).unwrap(), find(false).unwrap()]
}

fn message(to: &MachineKey, agent: &str) -> Event {
    Event::Message(Message {
        from: Sender::User,
        to: agent.parse().unwrap(),
        machine: to.id(),
        group: None,
        text: "hi".into(),
        attachments: vec![],
        reply_to: None,
        hops: 0,
    })
}

/// The machine `to`, whose agent got many messages from `from`. One of the two
/// is the founder.
fn busy(from: u8, to: u8) -> (Memory, Engine) {
    let peer = if from == 1 { to } else { from };
    let disk = Memory::new();
    let mut engine = disk.engine(to);
    let mut entries = vec![forge(1, 1, 1_000, &joined(1, "alpha"))];
    entries.push(forge(1, 2, 1_000, &joined(peer, "beta")));
    let first = |seed| if seed == 1 { 3 } else { 1 };
    let agent = if to == 1 { "x@alpha" } else { "x@beta" };
    for n in 0..MESSAGES {
        let id = EntryId {
            author: key(from).id(),
            sequence: first(from) + n,
        };
        let state = Delivery::Delivered;
        let report = Event::Progress { message: id, state };
        entries.push(forge(
            from,
            id.sequence,
            2_000 + n,
            &message(&key(to), agent),
        ));
        entries.push(forge(to, first(to) + n, 2_000 + n, &report));
    }
    let count = entries.len();
    assert_eq!(engine.receive(entries, 20_000).unwrap(), count);
    let name = Some("x".parse().unwrap());
    let folder = Path::new("/x");
    engine
        .enable_agent("sx", name, None, folder, 20_000)
        .unwrap();
    (disk, engine)
}

fn joined(seed: u8, name: &str) -> Event {
    Event::MachineJoined {
        machine: key(seed).id(),
        name: name.parse().unwrap(),
    }
}

#[test]
fn a_restart_takes_no_message_for_new_however_many_there_were() {
    let [smaller, larger] = peers();
    // The log is read in the order of the IDs, so here the reports come before
    // the messages.
    for (from, to) in [(1, smaller), (larger, 1)] {
        let (disk, engine) = busy(from, to);
        let before = engine.versions().clone();
        drop(engine);
        let mut engine = disk.engine(to);
        let again = engine.ready("sx", false).unwrap().len();
        assert_eq!(again, 0, "messages given to the agent again");
        assert_eq!(*engine.versions(), before, "a restart wrote something");
    }
}

#[test]
fn a_start_reads_the_log_once() {
    let [smaller, larger] = peers();
    for peer in [smaller, larger] {
        let disk = Memory::new();
        let mut engine = disk.engine(1);
        let admitted = [
            forge(1, 1, 1_000, &joined(1, "alpha")),
            forge(1, 2, 1_000, &joined(peer, "beta")),
        ];
        engine.receive(admitted.into(), 2_000).unwrap();
        // Several times what the store keeps in memory.
        let text = "x".repeat(400_000);
        let clips = (1..=120).map(|n| forge(peer, n, 1_000 + n, &clip(&text)));
        assert_eq!(engine.receive(clips.collect(), 2_000).unwrap(), 120);
        drop(engine);

        let read = || disk.state().read;
        let before = read();
        let store = disk.store(1);
        for range in store.versions().unwrap().missing_from(&Default::default()) {
            store.stored(range, usize::MAX).unwrap();
        }
        drop(store);
        let once = read() - before;
        let engine = disk.engine(1);
        let start = read() - before - once;
        assert!(start < once * 5 / 4, "{start} bytes, once is {once}");
        assert_eq!(engine.storage().unwrap().kept, 120);
    }
}
