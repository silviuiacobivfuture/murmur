//! Entries that not every version knows: they are kept, passed on, hidden from
//! other Humans, and have no effect until a version that knows them reads them.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office::*, *};
use murmur_core::{Entry, Timestamp, VersionVector};
use murmur_engine::Engine;
use murmur_proto::{
    Ask, Closed, Dialog, DialogReply, EntryId, Event, Order, PhoneId, Role, RoleEnd, encode,
};

/// Every kind that came after 0.2.1, with whether it stays for good.
fn new_kinds() -> Vec<(Event, bool)> {
    let machine = key(1).id();
    let id = EntryId {
        author: machine,
        sequence: 1,
    };
    let phone = PhoneId([4; 16]);
    let start = Order::Start {
        folder: Some("/secret/project".into()),
        replaces: Some(id),
    };
    vec![
        (
            Event::Main {
                page: true,
                main: machine,
                order: vec![machine],
            },
            true,
        ),
        (Event::LeadPlace { machine }, true),
        (
            Event::RoleAsked {
                role: Role::Main,
                holder: machine,
                to: machine,
            },
            true,
        ),
        (
            Event::RoleAnswered {
                request: id,
                allow: true,
                page: true,
            },
            true,
        ),
        (
            Event::RoleClosed {
                request: id,
                how: RoleEnd::Expired,
            },
            true,
        ),
        (Event::LeadWait { chosen: id }, true),
        (Event::Phone { phone, name: None }, true),
        (
            Event::PhonePass {
                phone,
                machine,
                hash: [5; 32],
                pairs: true,
            },
            true,
        ),
        (
            Event::Dialog(Dialog {
                from: "one".parse().unwrap(),
                ask: Ask::Questions(vec![]),
            }),
            false,
        ),
        (
            Event::DialogAnswer {
                dialog: id,
                reply: DialogReply::Allow(true),
            },
            false,
        ),
        (
            Event::DialogClosed {
                dialog: id,
                how: Closed::Terminal,
            },
            false,
        ),
        (
            Event::Order {
                machine,
                order: start,
            },
            false,
        ),
    ]
}

/// An entry of `seed`'s machine whose body is `body`.
fn raw(seed: u8, sequence: u64, lasting: bool, body: Vec<u8>) -> Entry {
    let mut entry = Entry {
        author: key(seed).id(),
        sequence,
        timestamp: Timestamp {
            millis: 1_000,
            counter: 0,
        },
        lasting,
        hash: *blake3::hash(&body).as_bytes(),
        signature: [0; 64],
        body,
    };
    sign(seed, &mut entry);
    entry
}

/// The entries that `seed`'s machine writes next.
fn next(engine: &Engine, seed: u8, bodies: Vec<(Vec<u8>, bool)>) -> Vec<Entry> {
    let first = engine.versions().seen(key(seed).id()) + 1;
    (first..)
        .zip(bodies)
        .map(|(sequence, (body, lasting))| raw(seed, sequence, lasting, body))
        .collect()
}

fn all(engine: &Engine) -> Vec<Entry> {
    engine
        .missing_from(&VersionVector::default(), 10_000)
        .unwrap()
}

/// A kind that no version has yet, as an older one sees a new kind.
fn unknown() -> Vec<(Vec<u8>, bool)> {
    vec![(vec![120, 1, 2, 3], true), (vec![121, 9], false)]
}

#[test]
fn an_unknown_kind_is_kept_and_passed_on_without_effect() {
    let (mut a, mut b, mut c) = trio();
    let before = (a.engine.machines(), changes::view(&a.engine));
    let entries = next(&a.engine, 2, unknown());
    assert_eq!(a.engine.receive(entries.clone(), 1_000).unwrap(), 2);
    // What comes after it still arrives.
    let after = next(&a.engine, 2, vec![(encode(&clip("later")).unwrap(), false)]);
    assert_eq!(a.engine.receive(after, 1_000).unwrap(), 1);
    sync(&mut a.engine, &mut c.engine);

    let c = c.restart();
    for engine in [&a.engine, &c.engine] {
        let kept = all(engine);
        assert!(entries.iter().all(|entry| kept.contains(entry)));
        assert_eq!((engine.machines(), changes::view(engine)), before);
        assert_eq!(pages(engine, 10).len(), 1);
    }
    b.engine.clean(1_000).unwrap();
}

#[test]
fn a_new_kind_says_rightly_whether_it_stays() {
    for (event, lasting) in new_kinds() {
        let (mut a, _b) = pair();
        let body = encode(&event).unwrap();
        let wrong = next(&a.engine, 2, vec![(body.clone(), !lasting)]);
        assert_eq!(a.engine.receive(wrong, 1_000).unwrap(), 0, "{event:?}");
        let right = next(&a.engine, 2, vec![(body, lasting)]);
        assert_eq!(a.engine.receive(right, 1_000).unwrap(), 1, "{event:?}");
    }
}

#[test]
fn no_other_human_gets_a_new_or_unknown_kind() {
    let (mut a, mut b, mut c) = office();
    let mut bodies = unknown();
    for (event, lasting) in new_kinds() {
        bodies.push((encode(&event).unwrap(), lasting));
    }
    let entries = next(&a.engine, 3, bodies);
    let count = entries.len();
    assert_eq!(a.engine.receive(entries.clone(), 1_000).unwrap(), count);
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(a.engine.versions(), b.engine.versions());
    let (own, other) = (all(&c.engine), all(&b.engine));
    for entry in &entries {
        assert!(own.contains(entry));
        let id = (entry.author, entry.sequence);
        let found = other.iter().find(|e| (e.author, e.sequence) == id).unwrap();
        assert!(found.body.is_empty() && found.hash == [0; 32], "{entry:?}");
    }
}
