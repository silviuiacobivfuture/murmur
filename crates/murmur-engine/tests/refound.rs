//! A room that goes on from a backup: what stays, and that nobody of before gets in again.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::*;
use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, Former, LeftBehind, RoomId};
use murmur_proto::{EntryId, Event};
use murmur_store::{Store, StoreError};
use tempfile::TempDir;

const LATER: u64 = 50_000;

fn name(text: &str) -> Label {
    text.parse().unwrap()
}

struct Backup {
    former: Former,
    folder: TempDir,
}

/// The data of a machine as a backup has it, in a new store under another key.
fn backup(engine: &Engine, seed: u8) -> Backup {
    let (former, snapshot) = engine.for_backup().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let mut all = Vec::new();
    snapshot
        .read(|kept| {
            all.push(Ok(kept));
            Ok::<_, StoreError>(())
        })
        .unwrap();
    store(&folder, seed).fill(all.into_iter()).unwrap();
    Backup { former, folder }
}

/// Opens it with a new key, as a machine that restores does.
fn restore(backup: Backup, seed: u8, folders: &[&str]) -> (Machine, Vec<LeftBehind>) {
    let Backup { former, folder } = backup;
    let mut engine = reopen(&folder, seed);
    let said = engine.refound(name("alpha"), &former, LATER).unwrap();
    let is_here = |folder: &Path| folders.iter().any(|one| Path::new(one) == folder);
    let gone = engine.keep_agents((&former, said), is_here, LATER).unwrap();
    let machine = Machine {
        engine,
        folder,
        seed,
    };
    (machine, gone)
}

fn reopen(folder: &TempDir, seed: u8) -> Engine {
    let room = RoomId {
        id: [7; 16],
        founder: key(seed).id(),
    };
    Engine::open(store(folder, seed), key(seed), room).unwrap()
}

fn machines(engine: &Engine) -> Vec<MachineId> {
    engine.machines().into_iter().map(|(id, _)| id).collect()
}

#[test]
fn the_log_stays_and_only_the_new_machine_is_in_the_room() {
    let (mut a, mut b, _c) = trio();
    send(&mut a.engine, None, "one@alpha");
    a.engine.copy_text("kept".into(), 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    a.engine.rename_room(name("office"), 1_000).unwrap();
    let before = pages(&a.engine, 10);
    let (c, gone) = restore(backup(&a.engine, 9), 9, &["/a"]);
    assert_eq!(gone, []);
    assert_eq!(machines(&c.engine), [key(9).id()]);
    assert!(c.engine.is_owners());
    assert_eq!(c.engine.room_name(), Some(name("office")));
    let after = pages(&c.engine, 10);
    let ids = |items: &[murmur_proto::Item]| items.iter().map(|one| one.id).collect::<Vec<_>>();
    assert_eq!(ids(&after), ids(&before));
    // The agent is here again, and still leads.
    assert_eq!(c.engine.lead().unwrap().to_string(), "one@alpha");
}

#[test]
fn nothing_changes_when_it_is_opened_again() {
    let (a, _b) = pair();
    let (c, _) = restore(backup(&a.engine, 9), 9, &["/a"]);
    let (versions, lead) = (c.engine.versions().clone(), c.engine.lead());
    let Machine { engine, folder, .. } = c;
    drop(engine);
    let again = reopen(&folder, 9);
    assert_eq!(machines(&again), [key(9).id()]);
    assert_eq!((again.versions().clone(), again.lead()), (versions, lead));
}

#[test]
fn an_agent_whose_folder_is_not_here_is_named_and_left() {
    let (a, _b) = pair();
    let (c, gone) = restore(backup(&a.engine, 9), 9, &[]);
    let left = LeftBehind {
        agent: name("one"),
        folder: "/a".into(),
    };
    assert_eq!(gone, [left]);
    assert!(c.engine.agents().is_empty() && c.engine.lead().is_none());
}

/// The lost machine goes on writing with its own key, and a machine of before too.
#[test]
fn what_a_machine_of_before_writes_later_counts_nowhere() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let (mut c, _) = restore(backup(&a.engine, 9), 9, &["/a"]);
    let before = pages(&c.engine, 10).len();
    // Each of them admits a friend, and removes the new machine.
    for (old, friend) in [(&mut a, 20), (&mut b, 21)] {
        old.engine.copy_text("late".into(), LATER + 1).unwrap();
        old.engine
            .admit(key(friend).id(), name("friend"), LATER + 1)
            .unwrap();
        let all = old
            .engine
            .missing_from(c.engine.versions(), usize::MAX)
            .unwrap();
        c.engine.receive(all, LATER + 2).unwrap();
        let last = c.engine.versions().seen(old.engine.id());
        let gone = Event::MachineRemoved {
            machine: key(9).id(),
            last: 0,
        };
        let forged = forge(old.seed, last + 1, LATER + 3, &gone);
        c.engine.receive(vec![forged], LATER + 3).unwrap();
    }
    assert_eq!(machines(&c.engine), [key(9).id()]);
    assert_eq!(pages(&c.engine, 10).len(), before);
}

/// Those who are left never take the new machine for one of the room.
#[test]
fn a_machine_of_before_does_not_believe_the_new_one() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let (c, _) = restore(backup(&a.engine, 9), 9, &["/a"]);
    let all = c
        .engine
        .missing_from(b.engine.versions(), usize::MAX)
        .unwrap();
    assert!(!all.is_empty());
    assert_eq!(b.engine.receive(all, LATER).unwrap(), 0);
    assert!(!b.engine.is_member(key(9).id()));
    assert!(b.engine.is_member(key(1).id()));
}

/// Two computers that restore the same file are two machines, and do not mix.
#[test]
fn a_backup_that_is_restored_twice_gives_two_rooms_that_do_not_mix() {
    let (a, _b) = pair();
    let (mut c, _) = restore(backup(&a.engine, 9), 9, &["/a"]);
    let (mut d, _) = restore(backup(&a.engine, 10), 10, &["/a"]);
    c.engine.copy_text("of c".into(), LATER).unwrap();
    d.engine.copy_text("of d".into(), LATER).unwrap();
    let to_d = c.engine.missing_from(d.engine.versions(), 100).unwrap();
    let to_c = d.engine.missing_from(c.engine.versions(), 100).unwrap();
    assert_eq!(d.engine.receive(to_d, LATER).unwrap(), 0);
    assert_eq!(c.engine.receive(to_c, LATER).unwrap(), 0);
}

/// One that was removed before the backup stays out, and what it wrote after that too.
#[test]
fn a_removal_from_before_the_backup_still_counts() {
    let (mut a, mut b, _c) = trio();
    a.engine.remove(&name("beta"), 2_000).unwrap();
    b.engine.copy_text("too late".into(), 3_000).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 3_000);
    let (c, _) = restore(backup(&a.engine, 9), 9, &["/a"]);
    assert!(!c.engine.is_member(key(2).id()));
    let late = |item: &murmur_proto::Item| matches!(&item.event, Event::ClipText(text) if text == "too late");
    assert!(!pages(&c.engine, 10).iter().any(late));
}

/// The founder was removed before, and the backup is from another machine.
#[test]
fn a_room_goes_on_without_its_founder() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    b.engine.remove(&name("alpha"), 2_000).unwrap();
    b.engine.copy_text("kept".into(), 2_000).unwrap();
    let (c, _) = restore(backup(&b.engine, 9), 9, &["/b"]);
    assert_eq!(machines(&c.engine), [key(9).id()]);
    let kept =
        |item: &murmur_proto::Item| matches!(&item.event, Event::ClipText(text) if text == "kept");
    assert!(pages(&c.engine, 10).iter().any(kept));
    assert_eq!(c.engine.agents().len(), 1);
}

/// A machine that joins through the new one gets the whole log, and agrees.
#[test]
fn another_machine_can_join_afterwards() {
    let (mut a, _b) = pair();
    a.engine.copy_text("kept".into(), 1_000).unwrap();
    let (mut c, _) = restore(backup(&a.engine, 9), 9, &["/a"]);
    c.engine.admit(key(11).id(), name("beta"), LATER).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let room = RoomId {
        id: [7; 16],
        founder: key(9).id(),
    };
    let mut d = Engine::open(store(&folder, 11), key(11), room).unwrap();
    sync_at(&mut c.engine, &mut d, LATER);
    assert_eq!(machines(&d), machines(&c.engine));
    assert_eq!(pages(&d, 10).len(), pages(&c.engine, 10).len());
}

#[test]
fn a_part_of_the_log_that_is_missing_is_noticed() {
    let (a, _b) = pair();
    let (_, snapshot) = a.engine.for_backup().unwrap();
    let mut all = Vec::new();
    snapshot
        .read(|kept| {
            let first = EntryId {
                author: key(1).id(),
                sequence: 1,
            };
            let is_first = matches!(&kept, murmur_store::Kept::Entry(one)
                if one.entry.author == first.author && one.entry.sequence == first.sequence);
            if !is_first {
                all.push(Ok(kept));
            }
            Ok::<_, StoreError>(())
        })
        .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("db"), &[9; 32]).unwrap();
    assert!(matches!(
        store.fill(all.into_iter()),
        Err(StoreError::Damaged(_))
    ));
}
