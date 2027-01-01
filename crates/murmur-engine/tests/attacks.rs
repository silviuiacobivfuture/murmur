//! What a changed murmur of another Human in the room could try.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office::*, *};
use murmur_engine::Draft;
use murmur_proto::{
    Attachment, Change, Delivery, EntryId, Event, Message, Packed, PlaneId, ProjectRef, Sender,
};

/// Otherwise the owner could decide about the agents of somebody they invited.
#[test]
fn an_invited_machine_is_its_own_humans_or_not_in_the_room() {
    let (mut a, mut b) = (machine(1), machine(2));
    a.engine.found("alpha".parse().unwrap(), 1_000).unwrap();
    b.engine.declare(bo(), 1_000).unwrap();
    // Not as an invited Human's, which a changed murmur could do.
    let beta: murmur_core::Label = "beta".parse().unwrap();
    a.engine.admit(key(2).id(), beta.clone(), 1_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    assert!(!b.engine.is_member(key(2).id()));
    assert!(!b.engine.is_same_human(key(1).id()));
    let name = "bo".parse().unwrap();
    a.engine
        .admit_human(name, key(2).id(), beta, 1_000)
        .unwrap();
    talk(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.human_of(key(2).id()), Some(bo()));
        assert!(engine.is_member(key(2).id()));
    }
}

#[test]
fn a_guest_cannot_hand_the_owners_task_to_themselves() {
    let (mut a, mut b, _) = office();
    let task = Draft {
        text: "Together".into(),
        together: true,
        ..Draft::default()
    };
    let to = "one@alpha".parse().unwrap();
    let task = a.engine.send(Sender::User, &to, task, 1_000).unwrap()[0].id;
    talk(&mut a.engine, &mut b.engine);
    let (alpha, beta) = (key(1).id(), key(2).id());
    let first = a.engine.versions().seen(beta) + 1;
    let to_themselves = EntryId {
        author: beta,
        sequence: first + 1,
    };
    let to_one = EntryId {
        author: beta,
        sequence: first + 3,
    };
    let file = Attachment {
        name: "a".into(),
        size: 1,
        hash: [7; 32],
        media_type: "text/plain".into(),
    };
    let message = |machine, agent: &str, files: &[Attachment]| {
        Event::Message(Message {
            from: Sender::Agent("two".parse().unwrap()),
            machine,
            to: murmur_core::Address {
                agent: agent.parse().unwrap(),
                machine: "x".parse().unwrap(),
            },
            group: None,
            text: "do it".into(),
            attachments: files.to_vec(),
            reply_to: None,
            hops: 0,
        })
    };
    let because = |message| Event::Reason {
        message,
        reason: murmur_proto::Reason {
            task: Some(task),
            ..Default::default()
        },
    };
    let forged = [
        because(to_themselves),
        message(beta, "two", std::slice::from_ref(&file)),
        because(to_one),
        message(alpha, "one", &[file]),
    ];
    let entries = (first..)
        .zip(&forged)
        .map(|(n, event)| forge(2, n, 1_000, event))
        .collect();
    a.engine.receive_from(Some(beta), entries, 1_000).unwrap();
    assert_eq!(a.engine.state(to_one), Some(Delivery::AwaitingApproval));
    // Naming a file does not show whether this machine has it, nor get it.
    assert!(!a.engine.may_fetch(&[7; 32], beta, 0));
    assert!(a.engine.may_fetch(&[7; 32], key(3).id(), 0));
    // Nor with full access to the agents here: only files of the owner's messages count.
    let full = murmur_proto::Share {
        level: murmur_proto::ShareLevel::Full,
        machines: [alpha].into(),
        until: None,
        trusted: [].into(),
    };
    a.engine.share(Some(bo()), Some(full), 1_000).unwrap();
    assert!(a.engine.guest_share(beta, 1_000).is_ok());
    assert!(!a.engine.may_fetch(&[7; 32], beta, 1_000));
}

#[test]
fn a_guest_cannot_take_the_name_of_somebody_elses_machine() {
    let (mut a, mut b, _) = office();
    // The author chooses the time, so this looks older.
    let beta = key(2).id();
    let event = Event::MachineJoined {
        machine: key(4).id(),
        name: "alpha".parse().unwrap(),
    };
    let next = a.engine.versions().seen(beta) + 1;
    let entry = forge(2, next, 1, &event);
    for engine in [&mut a.engine, &mut b.engine] {
        let taken = engine.receive_from(None, vec![entry.clone()], 1_000);
        assert_eq!(taken.unwrap(), 1);
    }
    for engine in [&a.engine, &b.engine] {
        let names = engine.machines();
        let name = |id| {
            names
                .iter()
                .find(|(known, _)| *known == id)
                .unwrap()
                .1
                .as_str()
        };
        assert_eq!(name(key(1).id()), "alpha");
        assert_eq!(
            name(key(4).id()),
            format!("alpha-{:02x}{:02x}", key(4).id().0[0], key(4).id().0[1])
        );
    }
}

/// `@all` reaches everybody, and a project only those whom the owner gave it.
#[test]
fn a_guest_is_in_no_project() {
    let (mut a, mut b, _) = office();
    let refused = changes::ask(
        &mut b.engine,
        murmur_proto::Author::Human,
        changes::work("two@beta", Some("SHOP")),
    );
    assert!(refused.is_err());
    changes::yes(&mut a.engine, changes::work("one@alpha", Some("SHOP")));
    // As a changed murmur would.
    let change = Change::Work {
        agent: changes::at(2, "two"),
        project: Some(ProjectRef {
            id: PlaneId("id-SHOP".into()),
            key: "SHOP".into(),
            review: None,
        }),
    };
    let asked = Event::ChangeAsked {
        by: murmur_proto::Author::Human,
        why: String::new(),
        change: Packed::new(&change).unwrap(),
    };
    let request = forged::claim(&mut a.engine, 2, 2_000, &asked);
    let answered = Event::ChangeAnswered {
        request,
        allow: true,
        members: vec![changes::at(2, "two")],
    };
    forged::claim(&mut a.engine, 2, 2_001, &answered);
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(members(&a.engine, "shop"), ["one@alpha"]);
}
