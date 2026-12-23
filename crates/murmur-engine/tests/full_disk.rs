//! An engine whose disk is full or fails.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{memory::Memory, *};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{EntryId, Item, Sender};
use murmur_store::{Space, StoreError};

const DAY: u64 = 24 * 60 * 60 * 1000;

/// Cleans until there is nothing left to do.
fn clean(engine: &mut Engine, now: u64) {
    for _ in 0..1_000 {
        if !engine.clean(now).unwrap() {
            return;
        }
    }
    panic!("the cleanup never ends");
}

/// Ids of all messages and clips that can still be read, oldest first.
fn kept(engine: &Engine) -> Vec<EntryId> {
    pages(engine, 3).iter().rev().map(|item| item.id).collect()
}

fn alone(disk: &Memory) -> Engine {
    let mut engine = disk.engine(1);
    if engine.machines().is_empty() {
        engine.found("alpha".parse().unwrap(), 1_000).unwrap();
        engine
            .enable_agent(
                "s",
                Some("one".parse().unwrap()),
                None,
                Path::new("/"),
                1_000,
            )
            .unwrap();
    }
    engine
}

#[test]
fn a_low_disk_drops_old_history_early_and_accepts_only_messages() {
    let disk = Memory::new();
    let mut engine = alone(&disk);
    for n in 0..50 {
        engine.copy_text("x".repeat(10_000), 2_000 + n).unwrap();
    }
    let young = engine.copy_text("young".into(), 8 * DAY).unwrap();
    clean(&mut engine, 9 * DAY);
    assert_eq!(kept(&engine).len(), 51);
    // A twentieth of it is kept free, of which 100,000 bytes are missing.
    disk.state().space = Space {
        free: 900_000,
        total: 20_000_000,
    };
    clean(&mut engine, 9 * DAY);
    let left = kept(&engine).len();
    assert!((38..=42).contains(&left), "{left}");
    assert!(!engine.clean(9 * DAY).unwrap(), "it goes on for ever");

    disk.state().space.free = 0;
    clean(&mut engine, 9 * DAY);
    assert_eq!(kept(&engine), [young]);
    let refused = Err(EngineError::Store(StoreError::LowSpace));
    assert_eq!(engine.copy_text("no".into(), 9 * DAY), refused);
    send_at(&mut engine, None, "one@alpha", 9 * DAY);
    disk.state().space.free = 10_000_000;
    engine.copy_text("yes".into(), 9 * DAY).unwrap();
}

#[test]
fn a_disk_that_fails_at_any_moment_leaves_the_engine_right() {
    let everything = |engine: &Engine| -> (Vec<Item>, _, _) {
        let agents = engine
            .agents()
            .into_iter()
            .map(|a| a.name)
            .collect::<Vec<_>>();
        (pages(engine, 7), engine.versions().clone(), agents)
    };
    let mut reached = false;
    for allowed in 0..400 {
        let disk = Memory::new();
        let mut engine = alone(&disk);
        send(&mut engine, None, "one@alpha");
        let before = everything(&engine);
        disk.state().left = Some(allowed);
        let mut failures = 0;
        for n in 0..3 {
            let to = format!("{}@alpha", engine.agents()[0].name);
            let to = to.parse().unwrap();
            let sent = engine.send(Sender::User, &to, draft("x".into()), 2_000 + n);
            if let Err(error) = sent {
                assert_eq!(error, EngineError::Store(StoreError::DiskFull));
                failures += 1;
            }
            let name = Some(format!("name{n}").parse().unwrap());
            let renamed = engine.enable_agent("s", name, None, Path::new("/"), 2_000);
            failures += usize::from(renamed.is_err());
        }
        disk.state().left = None;
        // It works again by itself, with everything it accepted.
        engine.copy_text("again".into(), 3_000).unwrap();
        let after = everything(&engine);
        assert!(after.0.len() > before.0.len());
        drop(engine);
        let engine = alone(&disk);
        assert_eq!(everything(&engine), after, "after {allowed} writes");
        if failures == 0 {
            reached = true;
            break;
        }
    }
    assert!(reached, "nothing ever succeeded");
}
