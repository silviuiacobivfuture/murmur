//! Entries that are too large, wrongly dated, out of order or badly signed.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::Entry;
use murmur_engine::{Draft, EngineError, MAX_FILES};
use murmur_proto::{Attachment, Event, Sender};

const FAR: u64 = 4_000_000_000_000;
const DAY: u64 = 24 * 60 * 60 * 1000;

fn files(count: usize, name: usize) -> Vec<Attachment> {
    let file = |n: usize| Attachment {
        hash: [n as u8; 32],
        size: 1,
        media_type: "text/plain".into(),
        name: "x".repeat(name),
    };
    (0..count).map(file).collect()
}

#[test]
fn what_cannot_be_sent_is_refused_before_it_is_stored() {
    let (mut a, mut b) = pair();
    let before = a.engine.versions().clone();
    let too_many = a.engine.copy_files(files(MAX_FILES + 1, 1), 1_000);
    assert_eq!(too_many, Err(EngineError::TooManyFiles(MAX_FILES + 1)));
    let large = a.engine.copy_files(files(MAX_FILES, 8_000), 1_000);
    assert!(matches!(large, Err(EngineError::EventTooLarge(_))));
    let draft = Draft {
        attachments: files(MAX_FILES + 1, 1),
        ..Draft::default()
    };
    let to = "two@beta".parse().unwrap();
    let too_many = a.engine.send(Sender::User, &to, draft, 1_000);
    assert_eq!(too_many, Err(EngineError::TooManyFiles(MAX_FILES + 1)));
    assert_eq!(*a.engine.versions(), before);

    // Everything after it still reaches the other machine.
    a.engine.copy_files(files(MAX_FILES, 255), 1_000).unwrap();
    a.engine.copy_text("after".into(), 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(pages(&b.engine, 5).len(), 2);
}

#[test]
fn a_new_machine_can_join_whatever_the_clocks_said() {
    // Beta was admitted by a machine whose clock was far ahead, and then wrote
    // more than fits into one batch.
    let mut a = machine(1);
    a.engine.found("alpha".parse().unwrap(), FAR).unwrap();
    let beta = "beta".parse().unwrap();
    a.engine.admit(key(2).id(), beta, FAR).unwrap();
    let entries: Vec<_> = (1..=600)
        .map(|n| forge(2, n, 1_000 + n, &clip("x")))
        .collect();
    assert_eq!(a.engine.receive(entries, 2_000).unwrap(), 600);
    let gamma = "gamma".parse().unwrap();
    a.engine.admit(key(3).id(), gamma, 2_000).unwrap();

    let mut c = machine(3);
    let mut batches = 0;
    loop {
        let batch = a.engine.missing_from(c.engine.versions(), 256).unwrap();
        if batch.is_empty() {
            break;
        }
        let sent = batch.len();
        // Every entry of every batch can be used at once.
        assert_eq!(c.engine.receive(batch, 2_000).unwrap(), sent);
        batches += 1;
    }
    assert!(batches >= 3);
    assert_eq!(c.engine.versions(), a.engine.versions());
}

#[test]
fn a_clock_that_was_ahead_spoils_nothing_even_after_a_restart() {
    let (mut a, mut b, mut c) = trio();
    b.engine.copy_text("bad clock".into(), FAR).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 2_000);
    let mut a = a.restart();
    a.engine.copy_text("after".into(), 3_000).unwrap();
    let newest = &a.engine.history(None, 1).unwrap()[0];
    assert_eq!(newest.event, clip("after"));
    assert_eq!(newest.timestamp.millis, 3_000);
    // Nothing of it was lost or refused.
    sync_at(&mut a.engine, &mut c.engine, 3_000);
    assert_eq!(pages(&c.engine, 1).len(), 2);

    // A name given by the wrong clock can still be changed by the others.
    let (beta, x) = ("beta".parse().unwrap(), || "x".parse().unwrap());
    b.engine.rename_machine(&beta, x(), FAR).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 4_000);
    let y = || "y".parse().unwrap();
    a.engine.rename_machine(&x(), y(), 5_000).unwrap();
    for _ in 0..2 {
        sync_at(&mut a.engine, &mut b.engine, 6_000);
        sync_at(&mut a.engine, &mut c.engine, 6_000);
    }
    for engine in [&a.engine, &b.engine, &c.engine] {
        let id = key(2).id();
        let name = engine.machines().into_iter().find(|m| m.0 == id).unwrap().1;
        assert_eq!(name, y());
    }
    a.engine.copy_text("still right".into(), 7_000).unwrap();
    assert_eq!(
        a.engine.history(None, 1).unwrap()[0].timestamp.millis,
        7_000
    );
}

#[test]
fn removing_a_machine_undoes_what_its_clock_made_final() {
    let (mut a, _b, _c) = trio();
    let (gamma, x) = (|| "gamma".parse().unwrap(), || "x".parse().unwrap());
    let rename = Event::MachineRenamed {
        machine: key(3).id(),
        name: x(),
    };
    let mut last = forge(2, 1, u64::MAX, &rename);
    last.timestamp.counter = u32::MAX;
    sign(2, &mut last);
    assert_eq!(a.engine.receive(vec![last], 2_000).unwrap(), 1);
    let overruled = a.engine.rename_machine(&x(), gamma(), 3_000);
    assert_eq!(overruled, Err(EngineError::Overruled));
    let beta = "beta".parse().unwrap();
    a.engine.remove(&beta, 4_000).unwrap();
    a.engine.rename_machine(&x(), gamma(), 5_000).unwrap();
    let names = |engine: &murmur_engine::Engine| engine.machines()[0..2].to_vec();
    let after = names(&a.engine);
    assert!(after.iter().any(|(_, name)| *name == gamma()));
    assert_eq!(names(&a.restart().engine), after);
}

#[test]
fn the_own_clock_is_put_back_after_it_was_wrong() {
    let (mut a, _b) = pair();
    a.engine.copy_text("wrong".into(), FAR).unwrap();
    let mut a = a.restart();
    let minute = 60_000;
    // At first it may be the present time that is wrong.
    a.engine.copy_text("one".into(), 100 * minute).unwrap();
    assert!(a.engine.history(None, 1).unwrap()[0].timestamp.millis >= FAR);
    a.engine.copy_text("two".into(), 111 * minute).unwrap();
    a.engine.copy_text("three".into(), 112 * minute).unwrap();
    let texts: Vec<_> = pages(&a.engine, 1).into_iter().map(|i| i.event).collect();
    assert_eq!(texts, ["three", "two", "one", "wrong"].map(clip));
    let newest = a.engine.history(None, 1).unwrap()[0].timestamp;
    assert_eq!(newest.millis, 112 * minute);
}

#[test]
fn pages_skip_nothing_when_machines_write_at_the_same_time() {
    let (mut a, _b, _c) = trio();
    let same = |n| {
        [
            forge(2, n, 9_000, &clip("b")),
            forge(3, n, 9_000, &clip("c")),
        ]
    };
    let entries = (1..=4).flat_map(same).collect();
    assert_eq!(a.engine.receive(entries, 9_000).unwrap(), 8);
    for size in 1..=5 {
        let mut ids: Vec<_> = pages(&a.engine, size).iter().map(|i| i.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 8, "pages of {size}");
    }
}

/// Without its body, as another machine would relay it after a cleanup.
fn short(mut entry: Entry) -> Entry {
    entry.body.clear();
    entry
}

#[test]
fn only_old_passing_entries_may_come_without_a_body() {
    let (mut a, mut b, _c) = trio();
    let now = 100 * DAY;
    let young = forge(2, 1, now - 6 * DAY, &clip("young"));
    let mut receive = |entries: Vec<Entry>| a.engine.receive(entries, now).unwrap();
    // It blocks neither other authors nor its own full form.
    let other = forge(3, 1, now, &clip("other"));
    assert_eq!(receive(vec![short(young.clone()), other]), 1);
    assert_eq!(receive(vec![young]), 1);

    let name = "evil".parse().unwrap();
    let id = key(9).id();
    let join = forge(2, 2, DAY, &Event::MachineJoined { machine: id, name });
    assert_eq!(receive(vec![short(join.clone())]), 0);
    // One that claims to be passing would let its body be deleted.
    let mut lie = join;
    lie.lasting = false;
    sign(2, &mut lie);
    assert_eq!(receive(vec![lie.clone()]), 0);
    let mut lie = forge(2, 2, DAY, &clip("kept for ever"));
    lie.lasting = true;
    sign(2, &mut lie);
    assert_eq!(receive(vec![lie]), 0);

    let old = short(forge(2, 2, now - 8 * DAY, &clip("old")));
    assert_eq!(receive(vec![old]), 1);
    assert_eq!(pages(&a.engine, 1).len(), 2);
    // It is passed on as it is, and still verifies.
    sync_at(&mut a.engine, &mut b.engine, now);
    assert_eq!(a.engine.versions(), b.engine.versions());
}

#[test]
fn a_signature_covers_the_body_through_its_hash() {
    let (mut a, _b) = pair();
    let good = forge(2, 1, 1_000, &clip("good"));
    let other = forge(2, 1, 1_000, &clip("evil"));
    let mut swapped = good.clone();
    swapped.body = other.body.clone();
    let mut rehashed = swapped.clone();
    rehashed.hash = other.hash;
    let mut redated = good.clone();
    redated.timestamp.millis = 1;
    for bad in [swapped, rehashed, redated] {
        assert_eq!(a.engine.receive(vec![bad], 1_000).unwrap(), 0);
    }
    assert_eq!(a.engine.receive(vec![good], 1_000).unwrap(), 1);
}
