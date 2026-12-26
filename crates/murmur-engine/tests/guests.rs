//! A session with an invited Human: who decides what, and who sees what.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office::*, *};
use murmur_core::Policy;
use murmur_engine::{Draft, Engine, EngineError};
use murmur_proto::{Delivery, Event, Scope, Sender};

fn texts(engine: &Engine) -> Vec<String> {
    let text = |event| match event {
        Event::Message(message) => Some(message.text),
        Event::ClipText(text) => Some(text),
        _ => None,
    };
    let items = pages(engine, 100).into_iter();
    items.filter_map(|item| text(item.event)).collect()
}

#[test]
fn everyone_knows_whose_machine_is_whose() {
    let (a, b, c) = office();
    for engine in [&a.engine, &b.engine, &c.engine] {
        assert_eq!(engine.machines().len(), 3);
        assert_eq!(engine.human_of(key(1).id()), None);
        assert_eq!(engine.human_of(key(2).id()), Some(bo()));
        assert_eq!(engine.human_of(key(3).id()), None);
        assert_eq!(engine.human_name(Some(bo())).unwrap().as_str(), "bo");
    }
    assert!(a.engine.is_owners() && !b.engine.is_owners());
}

#[test]
fn what_an_invited_human_admits_is_theirs() {
    let (mut a, mut b, _) = office();
    let delta = "delta".parse().unwrap();
    b.engine.admit(key(4).id(), delta, 1_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.human_of(key(4).id()), Some(bo()));
    }
}

#[test]
fn each_human_decides_only_about_their_own() {
    let (mut a, mut b, _) = office();
    let not_yours = |result| assert!(matches!(result, Err(EngineError::NotYours(_))));
    let on = |name: &str| Scope::Machine(name.parse().unwrap());
    let auto = Some(Policy::Auto);
    not_yours(a.engine.set_policy(&on("beta"), auto, 1_000));
    not_yours(b.engine.set_policy(&on("alpha"), auto, 1_000));
    not_yours(b.engine.remove(&"alpha".parse().unwrap(), 1_000).map(drop));
    b.engine.set_policy(&on("beta"), auto, 1_000).unwrap();

    let id = send(&mut b.engine, Some("two"), "one@alpha");
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(id), Some(Delivery::AwaitingApproval));
    assert!(b.engine.approvals().is_empty());
    assert_eq!(a.engine.approvals().len(), 1);
    not_yours(b.engine.decide(id, true, 1_000));
    a.engine.decide(id, true, 1_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(id), Some(Delivery::Ready));

    a.engine.remove(&"beta".parse().unwrap(), 1_000).unwrap();
    assert_eq!(a.engine.machines().len(), 2);
}

/// A changed murmur could write what this one refuses to.
#[test]
fn a_forged_decision_by_another_human_does_not_count() {
    let (mut a, mut b, _) = office();
    let id = send(&mut b.engine, Some("two"), "one@alpha");
    talk(&mut a.engine, &mut b.engine);
    let next = a.engine.versions().seen(key(2).id()) + 1;
    let alpha = key(1).id();
    let forged = [
        Event::Decision {
            message: id,
            allow: true,
        },
        Event::PolicySet {
            machine: alpha,
            agent: None,
            policy: Some(Policy::Auto),
        },
        Event::MachineRenamed {
            machine: alpha,
            name: "mine".parse().unwrap(),
        },
        Event::MachineRemoved {
            machine: alpha,
            last: 0,
        },
    ];
    let entries = (next..)
        .zip(&forged)
        .map(|(n, event)| forge(2, n, 1_000, event));
    let sender = Some(key(2).id());
    let entries = entries.collect();
    assert_eq!(a.engine.receive_from(sender, entries, 1_000).unwrap(), 4);
    assert_eq!(a.engine.state(id), Some(Delivery::AwaitingApproval));
    assert_eq!(a.engine.approvals().len(), 1);
    let names = a.engine.machines();
    assert!(names.iter().any(|(_, name)| name.as_str() == "alpha"));
}

/// What a Human writes goes straight to their own agents only.
#[test]
fn a_human_has_to_ask_before_steering_someone_elses_agent() {
    let (mut a, mut b, _) = office();
    let own = send(&mut a.engine, None, "one@alpha");
    let other = send(&mut a.engine, None, "two@beta");
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(own), Some(Delivery::Ready));
    assert_eq!(a.engine.state(other), Some(Delivery::AwaitingApproval));
    assert_eq!(b.engine.approvals().len(), 1);
}

#[test]
fn a_task_of_one_human_does_not_open_the_agents_of_another() {
    let (mut a, mut b, _) = office();
    let task = Draft {
        text: "Together".into(),
        together: true,
        ..Draft::default()
    };
    let to = "one@alpha".parse().unwrap();
    a.engine.send(Sender::User, &to, task, 1_000).unwrap();
    let items = a.engine.ready("sa", false).unwrap();
    a.engine.delivered("sa", &[items[0].id], 1_000).unwrap();
    let asked = send(&mut a.engine, Some("one"), "two@beta");
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(asked), Some(Delivery::AwaitingApproval));
}

#[test]
fn others_get_only_what_is_for_them() {
    let (mut a, mut b, mut c) = office();
    let write = |engine: &mut Engine, to: &str, text: &str| {
        let to = to.parse().unwrap();
        let draft = draft(text.into());
        engine.send(Sender::User, &to, draft, 1_000).unwrap();
    };
    a.engine.copy_text("password".into(), 1_000).unwrap();
    write(&mut a.engine, "three@gamma", "private");
    write(&mut a.engine, "two@beta", "for bo");
    b.engine.copy_text("mine".into(), 1_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(texts(&b.engine), ["for bo", "mine"]);
    for engine in [&a.engine, &c.engine] {
        let mut texts = texts(engine);
        texts.sort();
        assert_eq!(texts, ["for bo", "password", "private"]);
    }
    talk(&mut a.engine, &mut b.engine);
    // Nothing is left to ask for, although it did not get everything.
    assert_eq!(a.engine.versions(), b.engine.versions());

    // Not even the hash is there, and a restart changes nothing.
    let b = b.restart();
    let all = b.engine.missing_from(&Default::default(), 1_000).unwrap();
    let hidden = all.iter().filter(|entry| entry.hash == [0; 32]);
    assert!(hidden.count() >= 2);
    assert_eq!(texts(&b.engine), ["for bo", "mine"]);
    let agents = a.engine.agents_for(key(2).id());
    assert!(agents[0].folder.is_empty() && agents[0].title.is_empty());
}

/// Otherwise the guest could cut the owner's machines off from each other.
#[test]
fn a_guest_can_only_withhold_what_is_their_own() {
    let (mut a, mut b, mut c) = office();
    a.engine.copy_text("password".into(), 1_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    // Beta knows of the entry, but it leaves gamma to ask someone else.
    talk(&mut b.engine, &mut c.engine);
    assert!(texts(&c.engine).is_empty());
    let seen = c.engine.versions().clone();
    let held = b.engine.missing_from(&seen, 1_000).unwrap();
    assert!(held.iter().any(|entry| entry.author == key(1).id()));
    let sender = Some(key(2).id());
    assert_eq!(c.engine.receive_from(sender, held, 1_000).unwrap(), 0);
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(texts(&c.engine), ["password"]);
}

#[test]
fn the_owner_removes_a_human_with_all_their_machines() {
    let (mut a, mut b, _) = office();
    let delta = "delta".parse().unwrap();
    b.engine.admit(key(4).id(), delta, 1_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    let bo = "bo".parse().unwrap();
    assert_eq!(
        b.engine.remove_human(&bo, 1_000),
        Err(EngineError::OwnerOnly)
    );
    a.engine.remove_human(&bo, 1_000).unwrap();
    assert_eq!(a.engine.machines().len(), 2);
    let nobody = "cy".parse().unwrap();
    let unknown = a.engine.remove_human(&nobody, 1_000);
    assert_eq!(unknown, Err(EngineError::UnknownHuman(nobody)));
}
