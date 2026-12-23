//! What is deleted, and what never is.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{memory::Memory, *};
use murmur_engine::{Draft, Engine, EngineError, Retention};
use murmur_proto::{Attachment, Delivery, EntryId, Event, Item, Message, Sender};
use murmur_store::{Space, StoreError};

const DAY: u64 = 24 * 60 * 60 * 1000;
const NONE: Retention = Retention {
    messages: None,
    clips: None,
    bytes: None,
};

fn limit(messages: u32) -> Retention {
    Retention {
        messages: Some(messages),
        ..NONE
    }
}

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

/// Sends from alpha to an agent on beta, which reads it at once.
fn exchange(a: &mut Engine, b: &mut Engine, to: &str, session: &str, now: u64) -> EntryId {
    let id = send_at(a, None, to, now);
    sync_at(a, b, now);
    b.delivered(session, &[id], now).unwrap();
    sync_at(a, b, now);
    id
}

#[test]
fn a_busy_agent_does_not_push_out_the_history_of_a_quiet_one() {
    let (mut a, mut b) = pair();
    let name = Some("quiet".parse().unwrap());
    b.engine
        .enable_agent("q", name, None, Path::new("/q"), 1_000)
        .unwrap();
    let mut quiet = Vec::new();
    for n in 0..3 {
        quiet.push(exchange(
            &mut a.engine,
            &mut b.engine,
            "quiet@beta",
            "q",
            2_000 + n,
        ));
    }
    let mut busy = Vec::new();
    for n in 0..20 {
        busy.push(exchange(
            &mut a.engine,
            &mut b.engine,
            "two@beta",
            "sb",
            3_000 + n,
        ));
        if n == 9 {
            // It keeps its count under another name.
            let name = Some("two".parse().unwrap());
            let other = Some("other".parse().unwrap());
            for name in [other, name] {
                b.engine
                    .enable_agent("sb", name, None, Path::new("/b"), 3_500)
                    .unwrap();
            }
        }
    }
    let now = 9 * DAY;
    let expected = [&quiet[..], &busy[15..]].concat();
    for machine in [&mut a, &mut b] {
        machine.engine.set_retention(limit(5), now).unwrap();
        let before = machine.engine.storage().unwrap();
        // Each step reads only what it deletes, and leaves the rest for later.
        clean(&mut machine.engine, now);
        assert_eq!(kept(&machine.engine), expected);
        let after = machine.engine.storage().unwrap();
        assert_eq!((before.kept, after.kept), (23, 8));
        assert_eq!(before.entries, after.entries);
        assert!(after.bytes < before.bytes && after.released > 0);
    }
    // The count and the setting survive a restart.
    let mut b = b.restart();
    assert_eq!(b.engine.retention(), limit(5));
    assert_eq!(b.engine.storage().unwrap().kept, 8);
    assert!(!b.engine.clean(now).unwrap());
    assert_eq!(kept(&b.engine), expected);
}

#[test]
fn a_renamed_agent_keeps_its_count() {
    let (mut a, mut b) = pair();
    let mut ids = Vec::new();
    for (n, name) in ["two", "three", "four"].into_iter().enumerate() {
        let label = Some(name.parse().unwrap());
        let now = 2_000 + n as u64;
        b.engine
            .enable_agent("sb", label, None, Path::new("/b"), now)
            .unwrap();
        let to = format!("{name}@beta");
        ids.push(exchange(&mut a.engine, &mut b.engine, &to, "sb", now));
        ids.push(exchange(&mut a.engine, &mut b.engine, &to, "sb", now));
    }
    b.engine.set_retention(limit(3), 9 * DAY).unwrap();
    clean(&mut b.engine, 9 * DAY);
    assert_eq!(kept(&b.engine), ids[3..]);
    let mut b = b.restart();
    clean(&mut b.engine, 9 * DAY);
    assert_eq!(kept(&b.engine), ids[3..]);
}

#[test]
fn young_and_open_messages_stay_whatever_the_limit() {
    let (mut a, mut b) = pair();
    let start = 10 * DAY;
    let read = exchange(&mut a.engine, &mut b.engine, "two@beta", "sb", start);
    let open = send_at(&mut a.engine, None, "two@beta", start + 2 * DAY);
    sync_at(&mut a.engine, &mut b.engine, start + 2 * DAY);
    let engine = &mut b.engine;
    engine.set_retention(limit(0), start).unwrap();
    clean(engine, start + 8 * DAY - 1);
    assert_eq!(kept(engine), [read, open]);
    clean(engine, start + 8 * DAY);
    assert_eq!(kept(engine), [open]);
    assert_eq!(engine.state(read), None);
    assert_eq!(engine.ready("sb", false).unwrap().len(), 1);
    // It expires after a week. That report is new, and keeps it a while.
    clean(engine, start + 11 * DAY);
    assert_eq!(engine.state(open), Some(Delivery::Expired));
    clean(engine, start + 18 * DAY);
    assert_eq!(kept(engine), [open]);
    clean(engine, start + 19 * DAY);
    assert!(kept(engine).is_empty());
}

#[test]
fn entries_that_arrived_late_are_young_too() {
    let (mut a, mut b) = pair();
    a.engine.copy_text("old".into(), 2_000).unwrap();
    let now = 50 * DAY;
    sync_at(&mut a.engine, &mut b.engine, now);
    for machine in [&mut a, &mut b] {
        let clips = Retention {
            clips: Some(0),
            ..NONE
        };
        machine.engine.set_retention(clips, now).unwrap();
        clean(&mut machine.engine, now + 7 * DAY);
    }
    assert!(kept(&a.engine).is_empty());
    assert_eq!(kept(&b.engine).len(), 1);
}

#[test]
fn what_a_kept_message_replies_to_is_kept() {
    let (mut a, mut b) = pair();
    let mut ids: Vec<EntryId> = Vec::new();
    for n in 0..10 {
        // The last one answers the first, and the others each other.
        let reply_to = match n {
            0 => None,
            9 => Some(ids[0]),
            n => Some(ids[n - 1]),
        };
        let draft = Draft {
            text: "x".into(),
            reply_to,
            ..Draft::default()
        };
        let (to, now) = ("two@beta".parse().unwrap(), 2_000 + n as u64);
        let id = a.engine.send(Sender::User, &to, draft, now).unwrap()[0].id;
        sync_at(&mut a.engine, &mut b.engine, now);
        b.engine.delivered("sb", &[id], now).unwrap();
        ids.push(id);
    }
    b.engine.set_retention(limit(3), 9 * DAY).unwrap();
    clean(&mut b.engine, 9 * DAY);
    let expected = [ids[0], ids[6], ids[7], ids[8], ids[9]];
    assert_eq!(kept(&b.engine), expected);
}

/// A message to an agent on a machine that never reports anything.
fn to_gamma(agent: usize) -> Event {
    Event::Message(Message {
        from: Sender::User,
        to: format!("agent{agent}@gamma").parse().unwrap(),
        machine: key(3).id(),
        team: None,
        text: "hi".into(),
        attachments: vec![],
        reply_to: None,
        hops: 0,
    })
}

#[test]
fn an_open_message_between_others_stays_until_it_ends() {
    let (mut a, _b, _c) = trio();
    a.engine
        .receive(vec![forge(2, 1, 2_000, &to_gamma(0))], 3_000)
        .unwrap();
    a.engine.set_retention(limit(0), 3_000).unwrap();
    // This machine is neither its sender nor its receiver, and waits for them.
    clean(&mut a.engine, 40 * DAY);
    assert_eq!(kept(&a.engine).len(), 1);
    let read = Event::Progress {
        message: kept(&a.engine)[0],
        state: Delivery::Delivered,
    };
    let entries = vec![forge(3, 1, 4_000, &read)];
    a.engine.receive(entries, 40 * DAY).unwrap();
    clean(&mut a.engine, 47 * DAY);
    assert_eq!(kept(&a.engine).len(), 1);
    clean(&mut a.engine, 48 * DAY);
    assert!(kept(&a.engine).is_empty());
}

#[test]
fn agents_that_are_gone_share_one_limit() {
    let (mut a, _b, _c) = trio();
    let entries = (0..40).map(|n| forge(2, n + 1, 2_000 + n, &to_gamma(n as usize % 10)));
    a.engine.receive(entries.collect(), 3_000).unwrap();
    a.engine.remove(&"gamma".parse().unwrap(), 4_000).unwrap();
    a.engine.set_retention(limit(6), 9 * DAY).unwrap();
    clean(&mut a.engine, 29 * DAY);
    assert_eq!(kept(&a.engine).len(), 40);
    clean(&mut a.engine, 31 * DAY);
    let left: Vec<_> = kept(&a.engine).iter().map(|id| id.sequence).collect();
    assert_eq!(left, [35, 36, 37, 38, 39, 40]);
}

#[test]
fn without_limits_everything_stays_and_the_size_limit_takes_the_oldest() {
    let (mut a, mut b) = pair();
    for n in 0..30 {
        a.engine.copy_text("x".repeat(10_000), 2_000 + n).unwrap();
    }
    let first = exchange(&mut a.engine, &mut b.engine, "two@beta", "sb", 3_000);
    a.engine.set_retention(NONE, 4_000).unwrap();
    clean(&mut a.engine, 400 * DAY);
    assert_eq!(kept(&a.engine).len(), 31);
    let bytes = Some(100_000);
    let small = Retention { bytes, ..NONE };
    a.engine.set_retention(small, 4_000).unwrap();
    clean(&mut a.engine, 400 * DAY);
    let left = kept(&a.engine);
    assert!((9..=10).contains(&left.len()), "{}", left.len());
    assert_eq!(left.last(), Some(&first));
    assert!(a.engine.storage().unwrap().bytes <= 100_000);
}

#[test]
fn files_are_known_as_long_as_something_mentions_them() {
    let (mut a, mut b) = pair();
    let file = |name: &str| Attachment {
        hash: [1; 32],
        size: 5,
        media_type: "text/plain".into(),
        name: name.into(),
    };
    a.engine.copy_files(vec![file("first")], 2_000).unwrap();
    let draft = Draft {
        attachments: vec![file("second")],
        ..Draft::default()
    };
    let to = "two@beta".parse().unwrap();
    let id = a.engine.send(Sender::User, &to, draft, 3_000).unwrap()[0].id;
    sync_at(&mut a.engine, &mut b.engine, 3_000);
    let engine = &mut b.engine;
    assert_eq!(engine.file(&[1; 32]).unwrap().name, "first");
    assert_eq!(engine.files_needed().len(), 1);
    engine.delivered("sb", &[id], 3_000).unwrap();
    assert!(engine.files_needed().is_empty());

    let clips = Some(0);
    engine
        .set_retention(Retention { clips, ..NONE }, 3_000)
        .unwrap();
    clean(engine, 9 * DAY);
    assert_eq!(engine.files_mentioned().len(), 1);
    engine.set_retention(limit(0), 3_000).unwrap();
    clean(engine, 9 * DAY);
    assert!(engine.files_mentioned().is_empty());
    assert_eq!(engine.file(&[1; 32]), None);
}

#[test]
fn reports_about_deleted_messages_do_not_pile_up() {
    let (mut a, mut b) = pair();
    let id = exchange(&mut a.engine, &mut b.engine, "two@beta", "sb", 2_000);
    a.engine.set_retention(limit(0), 9 * DAY).unwrap();
    clean(&mut a.engine, 9 * DAY);
    let empty = a.engine.storage().unwrap().bytes;
    assert_eq!(empty, 0);
    // A decision that arrives long after its message was deleted.
    let decision = Event::Decision {
        message: id,
        allow: true,
    };
    let next = a.engine.versions().seen(key(2).id()) + 1;
    let late = forge(2, next, 3_000, &decision);
    a.engine.receive(vec![late], 9 * DAY).unwrap();
    assert!(a.engine.storage().unwrap().bytes > 0);
    clean(&mut a.engine, 18 * DAY);
    assert_eq!(a.engine.storage().unwrap().bytes, 0);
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
