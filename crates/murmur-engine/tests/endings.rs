//! How messages end: crashes, dismissals, removals and expiry.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{memory::Memory, *};
use murmur_core::Policy;
use murmur_engine::{EngineError, MESSAGE_LIFETIME_MILLIS as WEEK};
use murmur_proto::{Delivery, Event, Scope};

fn set_policy(machine: &mut Machine, policy: Policy) {
    let name = machine.engine.machines();
    let own = machine.engine.id();
    let name = name.into_iter().find(|m| m.0 == own).unwrap().1;
    let scope = Scope::Machine(name);
    machine
        .engine
        .set_policy(&scope, Some(policy), 1_000)
        .unwrap();
}

#[test]
fn an_accomplice_of_a_removed_machine_is_never_trusted() {
    let (mut a, mut b, mut c) = trio();
    a.engine.remove(&"beta".parse().unwrap(), 2_000).unwrap();
    let (evil, name) = (key(4).id(), "evil".parse().unwrap());
    b.engine.admit(evil, name, 1_500).unwrap();
    // Gamma hears of the accomplice before it hears of the removal.
    sync_at(&mut b.engine, &mut c.engine, 2_002);
    assert!(c.engine.is_member(evil));
    sync_at(&mut a.engine, &mut c.engine, 2_003);
    let c = c.restart();
    for engine in [&a.engine, &c.engine] {
        assert!(!engine.is_member(key(2).id()) && !engine.is_member(evil));
        assert_eq!(engine.machines().len(), 2);
    }
    assert_eq!(a.engine.versions(), c.engine.versions());
}

#[test]
fn a_crash_after_storing_loses_no_effect() {
    let (mut a, mut b) = pair();
    allow_all(&mut b.engine);
    let earlier = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    let scope = Scope::Machine("beta".parse().unwrap());
    a.engine
        .set_policy(&scope, Some(Policy::Block), 2_000)
        .unwrap();
    let id = send(&mut a.engine, Some("one"), "two@beta");
    let entries = a.engine.missing_from(b.engine.versions(), 100).unwrap();

    // What an older version, or a crash, may have left on the disk.
    let Machine {
        engine,
        folder,
        seed,
    } = b;
    drop(engine);
    store(&folder, seed).append(&entries).unwrap();
    let mut b = open(&folder, seed);
    assert_eq!(b.state(id), Some(Delivery::Rejected));
    assert_eq!(b.state(earlier), Some(Delivery::Ready));

    // It was carried out once, and does not undo what the Human does later.
    b.set_policy(&scope, Some(Policy::Auto), 3_000).unwrap();
    drop(b);
    let mut b = open(&folder, seed);
    let later = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b);
    assert_eq!(a.engine.state(later), Some(Delivery::Ready));
}

#[test]
fn messages_end_with_the_agent_they_were_for() {
    let (mut a, mut b) = pair();
    let waiting = send(&mut a.engine, Some("one"), "two@beta");
    let by_user = send(&mut a.engine, None, "two@beta");
    sync(&mut a.engine, &mut b.engine);
    let renamed = Some("critic".parse().unwrap());
    b.engine
        .enable_agent("sb", renamed, None, Path::new("/b"), 1_000)
        .unwrap();
    b.engine.disable_agent("sb", 2_000).unwrap();
    assert!(b.engine.approvals().is_empty());
    let late = b.engine.decide(waiting, true, 2_000);
    assert_eq!(late, Err(EngineError::AlreadyDecided));
    let name = Some("two".parse().unwrap());
    b.engine
        .enable_agent("other", name, None, Path::new("/b"), 2_000)
        .unwrap();
    assert!(b.engine.ready("other", false).unwrap().is_empty());
    sync(&mut a.engine, &mut b.engine);
    for id in [waiting, by_user] {
        assert_eq!(a.engine.state(id), Some(Delivery::Rejected));
    }
}

/// The window and the page tell by this order that an agent was removed before it got a
/// message, and that nobody denied it.
#[test]
fn a_removal_is_noted_before_the_messages_that_it_rejects() {
    let (mut a, mut b) = pair();
    let denied = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    b.engine.decide(denied, false, 1_500).unwrap();
    let open = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    b.engine.disable_agent("sb", 2_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        let newest_first = engine.history(None, 100).unwrap();
        let place = |is_it: &dyn Fn(&Event) -> bool| {
            let found = newest_first.iter().position(|item| is_it(&item.event));
            let place = found.expect("it is in the history");
            assert_eq!(newest_first[place].id.author, b.engine.id());
            place
        };
        let rejects = |id| {
            move |event: &Event| {
                let state = Delivery::Rejected;
                *event == Event::Progress { message: id, state }
            }
        };
        let removal = place(
            &|event| matches!(event, Event::AgentDismissed { agent, .. } if agent.as_str() == "two"),
        );
        assert!(place(&rejects(open)) < removal);
        assert!(place(&rejects(denied)) > removal);
    }
}

#[test]
fn an_inbox_has_the_same_limits_but_never_wakes_the_agent() {
    let (mut a, mut b) = pair();
    set_policy(&mut b, Policy::Inbox);
    let ids: Vec<_> = (0..31)
        .map(|_| send(&mut a.engine, Some("one"), "two@beta"))
        .collect();
    sync(&mut a.engine, &mut b.engine);
    let states: Vec<_> = ids.iter().map(|id| a.engine.state(*id).unwrap()).collect();
    assert!(states[..30].iter().all(|s| *s == Delivery::Received));
    assert_eq!(states[30], Delivery::AwaitingApproval);
    b.engine.decide(ids[30], true, 1_000).unwrap();
    assert_eq!(b.engine.state(ids[30]), Some(Delivery::Received));
    assert!(b.engine.ready("sb", true).unwrap().is_empty());
    assert_eq!(b.engine.ready("sb", false).unwrap().len(), 31);

    // Two agents that only read between turns must stop some time too.
    let (mut a, mut b) = pair();
    set_policy(&mut a, Policy::Inbox);
    set_policy(&mut b, Policy::Inbox);
    let mut hops = 0;
    loop {
        let (from, to) = match hops % 2 {
            0 => ((&mut a, "one", "sa"), (&mut b, "two@beta", "sb")),
            _ => ((&mut b, "two", "sb"), (&mut a, "one@alpha", "sa")),
        };
        let id = send(&mut from.0.engine, Some(from.1), to.1);
        sync(&mut from.0.engine, &mut to.0.engine);
        if to.0.engine.state(id) == Some(Delivery::AwaitingApproval) {
            break;
        }
        to.0.engine.delivered(to.2, &[id], 1_000).unwrap();
        hops += 1;
        assert!(hops < 25, "the loop was never stopped");
    }
}

#[test]
fn messages_that_nobody_takes_expire_and_the_sender_learns_it() {
    let (mut a, mut b, _c) = trio();
    // Gamma never comes back, and beta's agent never reads.
    let to_gone = {
        let event = Event::Message(murmur_proto::Message {
            from: murmur_proto::Sender::User,
            to: "x@gamma".parse().unwrap(),
            machine: key(3).id(),
            group: None,
            text: "hi".into(),
            attachments: vec![],
            reply_to: None,
            hops: 0,
        });
        let next = b.engine.versions().seen(key(2).id()) + 1;
        let entry = forge(2, next, 1_000, &event);
        a.engine.receive(vec![entry], 1_000).unwrap();
        murmur_proto::EntryId {
            author: key(2).id(),
            sequence: next,
        }
    };
    sync(&mut a.engine, &mut b.engine);
    let unread = send(&mut a.engine, None, "two@beta");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(unread), Some(Delivery::Ready));

    let early = 1_000 + WEEK - 1;
    for engine in [&mut a.engine, &mut b.engine] {
        while engine.clean(early).unwrap() {}
    }
    assert_eq!(b.engine.state(unread), Some(Delivery::Ready));
    let late = 1_000 + WEEK;
    while b.engine.clean(late).unwrap() {}
    sync_at(&mut a.engine, &mut b.engine, late);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.state(unread), Some(Delivery::Expired));
        assert_eq!(engine.state(to_gone), Some(Delivery::Expired));
    }
    let b = b.restart();
    assert_eq!(b.engine.state(unread), Some(Delivery::Expired));
}

#[test]
fn a_message_that_was_read_after_all_did_not_expire() {
    for heard_first in [false, true] {
        let (mut a, mut b) = pair();
        let id = send(&mut a.engine, None, "two@beta");
        sync(&mut a.engine, &mut b.engine);
        assert_eq!(b.engine.ready("sb", true).unwrap().len(), 1);
        // The sender gives up while the receiver hands it over.
        let late = 1_000 + WEEK;
        a.engine.clean(late).unwrap();
        assert_eq!(a.engine.state(id), Some(Delivery::Expired));
        if heard_first {
            sync_at(&mut a.engine, &mut b.engine, late);
            assert_eq!(b.engine.state(id), Some(Delivery::Expired));
        }
        b.engine.delivered("sb", &[id], late - 5).unwrap();
        sync_at(&mut a.engine, &mut b.engine, late);
        let (a, b) = (a.restart(), b.restart());
        assert_eq!(a.engine.state(id), Some(Delivery::Delivered));
        assert_eq!(b.engine.state(id), Some(Delivery::Delivered));
    }
}

#[test]
fn messages_to_a_removed_machine_are_closed() {
    let (mut a, _b, mut c) = trio();
    let id = send(&mut a.engine, None, "two@beta");
    sync(&mut a.engine, &mut c.engine);
    assert_eq!(a.engine.queued().get(&key(2).id()), Some(&1));
    c.engine.remove(&"beta".parse().unwrap(), 2_000).unwrap();
    assert_eq!(c.engine.state(id), Some(Delivery::Expired));
    sync(&mut a.engine, &mut c.engine);
    let a = a.restart();
    assert_eq!(a.engine.state(id), Some(Delivery::Expired));
    assert_eq!(a.engine.queued().get(&key(2).id()), None);
}

#[test]
fn a_batch_and_its_answers_wait_for_the_disk_once() {
    let (mut a, _b) = pair();
    let disk = Memory::new();
    let mut b = disk.engine(2);
    sync(&mut a.engine, &mut b);
    let name = Some("two".parse().unwrap());
    b.enable_agent("sb", name, None, Path::new("/b"), 1_000)
        .unwrap();
    let ids: Vec<_> = (0..40)
        .map(|_| send(&mut a.engine, None, "two@beta"))
        .collect();
    let entries = a.engine.missing_from(b.versions(), 100).unwrap();
    let syncs = |action: &mut dyn FnMut()| {
        let before = disk.state().syncs;
        action();
        disk.state().syncs - before
    };
    let one = syncs(&mut || b.receive(entries[..1].to_vec(), 1_000).map(drop).unwrap());
    let many = syncs(&mut || b.receive(entries[1..].to_vec(), 1_000).map(drop).unwrap());
    assert_eq!(b.ready("sb", true).unwrap().len(), 40);
    let handed = syncs(&mut || b.delivered("sb", &ids, 1_000).unwrap());
    // Sometimes the file has to grow first, which is one more.
    let all = [one, many, handed];
    assert!(all.iter().all(|syncs| *syncs <= 2), "{all:?}");
}
