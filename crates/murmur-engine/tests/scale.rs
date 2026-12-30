//! What a year of heavy use costs. Run it with
//! `cargo test --release -p murmur-engine --test scale -- --ignored --nocapture`.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use common::*;
use murmur_core::Entry;
use murmur_engine::Engine;
use murmur_proto::{Delivery, EntryId, Event, Message, Sender};
use murmur_store::Store;
use tempfile::TempDir;

const DAY: u64 = 24 * 60 * 60 * 1000;
const ROUNDS: u64 = 25_000;
const AGENTS: u64 = 20;

/// Memory of this process in MiB.
fn memory() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("VmRSS:"));
    let number = line.unwrap().split_whitespace().nth(1).unwrap();
    number.parse::<u64>().unwrap() / 1024
}

/// On the disk of the build folder, because `/tmp` is often in memory.
fn folder() -> TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

/// A message from beta to gamma, gamma's two reports about it, and a clip.
fn round(n: u64) -> [Entry; 4] {
    let time = 2_000 + n * (365 * DAY / ROUNDS);
    let id = EntryId {
        author: key(2).id(),
        sequence: 2 * n + 1,
    };
    let message = Event::Message(Message {
        from: Sender::User,
        to: format!("agent{}@gamma", n % AGENTS).parse().unwrap(),
        machine: key(3).id(),
        group: None,
        text: "word ".repeat(60),
        attachments: vec![],
        reply_to: None,
        hops: 0,
    });
    let report = |state| Event::Progress { message: id, state };
    [
        forge(2, 2 * n + 1, time, &message),
        forge(3, 2 * n + 1, time + 1, &report(Delivery::Ready)),
        forge(3, 2 * n + 2, time + 2, &report(Delivery::Delivered)),
        forge(2, 2 * n + 2, time + 3, &clip(&"text ".repeat(60))),
    ]
}

/// Opens the engine alone and prints what it costs.
fn measure(name: &str, folder: &TempDir) -> Engine {
    let used = memory_of_another_process(folder);
    let started = Instant::now();
    let engine = open(folder, 1);
    let start = started.elapsed();

    let mut before = None;
    let mut slowest = Duration::ZERO;
    for _ in 0..20 {
        let started = Instant::now();
        let page = engine.history(before, 50).unwrap();
        slowest = slowest.max(started.elapsed());
        before = page.last().map(|item| item.timestamp);
    }
    let size = fs::metadata(folder.path().join("db")).unwrap().len() / (1024 * 1024);
    let storage = engine.storage().unwrap();
    println!("{name}: {} entries, {} kept", storage.entries, storage.kept);
    println!("  start {start:?}, page of 50 at most {slowest:?}");
    let released = storage.released / (1024 * 1024);
    println!("  memory {used} MiB, database {size} MiB, of which {released} released");
    engine
}

const FOLDER: &str = "MURMUR_SCALE_FOLDER";

/// This process reuses memory it once had, so another one has to measure.
fn memory_of_another_process(folder: &TempDir) -> String {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "memory_alone", "--nocapture"])
        .env(FOLDER, folder.path())
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let line = text.lines().find_map(|line| line.split_once("memory: "));
    line.unwrap().1.to_owned()
}

#[test]
#[ignore = "used by the other test"]
fn memory_alone() {
    let Some(folder) = std::env::var_os(FOLDER) else {
        return;
    };
    let before = memory();
    let store = Store::open(&Path::new(&folder).join("db"), &[1; 32]).unwrap();
    let engine = open_on(store, 1);
    println!("memory: {}", memory() - before);
    drop(engine);
}

fn sync_all(from: &Engine, now: u64) {
    let folder = folder();
    let mut to = open(&folder, 4);
    let started = Instant::now();
    loop {
        let entries = from.missing_from(to.versions(), 256).unwrap();
        if entries.is_empty() {
            break;
        }
        let sent = entries.len();
        assert_eq!(to.receive(entries, now).unwrap(), sent);
    }
    println!("  everything to a new machine {:?}", started.elapsed());
    assert_eq!(from.versions(), to.versions());
}

#[test]
#[ignore = "takes a while and only prints numbers"]
fn a_hundred_thousand_entries() {
    let folder = folder();
    let mut engine = open(&folder, 1);
    engine.found("alpha".parse().unwrap(), 1_000).unwrap();
    for (seed, name) in [(2_u8, "beta"), (3, "gamma")] {
        let name = name.parse().unwrap();
        engine.admit(key(seed).id(), name, 1_000).unwrap();
    }
    for start in (0..ROUNDS).step_by(100) {
        let entries: Vec<_> = (start..start + 100).flat_map(round).collect();
        let now = entries.last().unwrap().timestamp.millis;
        assert_eq!(engine.receive(entries, now).unwrap(), 400);
    }
    drop(engine);
    let now = 2_000 + 375 * DAY;
    // The first one is not measured, since the allocator keeps some memory.
    drop(open(&folder, 1));

    let mut engine = measure("before", &folder);
    sync_all(&engine, now);
    let (mut steps, mut slowest) = (0, Duration::ZERO);
    let started = Instant::now();
    loop {
        let step = Instant::now();
        let more = engine.clean(now).unwrap();
        slowest = slowest.max(step.elapsed());
        if !more {
            break;
        }
        steps += 1;
    }
    let total = started.elapsed();
    let released = engine.storage().unwrap().released;
    println!("cleanup: {steps} steps in {total:?}, slowest {slowest:?}, {released} released");
    drop(engine);
    // A start does this by itself once it is worth the wait.
    let started = Instant::now();
    store(&folder, 1).compact().unwrap();
    println!("compaction {:?}", started.elapsed());
    let engine = measure("after", &folder);
    sync_all(&engine, now);
}
