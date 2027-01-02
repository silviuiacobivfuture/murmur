//! What people write to each other, and that nobody else gets it.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office::*, *};
use murmur_core::Label;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    Attachment, EntryId, Event, HumanId, Packed, PersonBond, PersonNote, PersonState,
};

const NOW: u64 = 1_000;

fn name(text: &str) -> Label {
    text.parse().unwrap()
}

/// The office, where the owner has a name.
fn named() -> (Machine, Machine, Machine) {
    let (mut a, mut b, mut c) = office();
    a.engine.name_human(None, name("ann"), NOW).unwrap();
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    (a, b, c)
}

fn write(engine: &mut Engine, to: &str, text: &str) -> EntryId {
    engine
        .tell_person(&name(to), text.into(), Vec::new(), None, NOW)
        .unwrap()
}

fn texts(engine: &Engine, with: &str) -> Vec<(String, bool, PersonState)> {
    let (lines, _) = engine.person_page(&name(with), None, 100).unwrap();
    let lines = lines.into_iter();
    lines
        .map(|line| (line.text, line.is_yours, line.state))
        .collect()
}

fn unread(engine: &Engine, human: Option<HumanId>) -> usize {
    engine.person_chats(NOW)[&human].unread
}

fn said(to: Option<HumanId>, text: &str) -> Event {
    let note = PersonNote::Said {
        text: text.into(),
        attachments: Vec::new(),
        reply_to: None,
    };
    Event::Personal {
        to,
        note: Packed::new(&note).unwrap(),
    }
}

#[test]
fn a_message_arrives_and_is_read_on_all_machines_of_both() {
    let (mut a, mut b, mut c) = named();
    write(&mut a.engine, "bo", "lunch?");
    let waits = [("lunch?".to_owned(), true, PersonState::Waits)];
    assert_eq!(texts(&a.engine, "bo"), waits);

    talk(&mut a.engine, &mut b.engine);
    let arrived = ("lunch?".to_owned(), true, PersonState::Arrived);
    assert_eq!(texts(&a.engine, "bo"), [arrived]);
    assert_eq!(unread(&b.engine, None), 1);
    assert_eq!(texts(&b.engine, "ann")[0].0, "lunch?");

    assert!(b.engine.read_person(&name("ann"), NOW).unwrap());
    assert!(!b.engine.read_person(&name("ann"), NOW).unwrap());
    assert_eq!(unread(&b.engine, None), 0);
    write(&mut b.engine, "ann", "yes");
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    for engine in [&a.engine, &c.engine] {
        let all = texts(engine, "bo");
        assert_eq!(all[0].0, "yes");
        assert_eq!(all[1], ("lunch?".into(), true, PersonState::Read));
        assert_eq!(unread(engine, Some(bo())), 1);
    }
    // Reading it on one machine counts for both.
    c.engine.read_person(&name("bo"), NOW).unwrap();
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(unread(&a.engine, Some(bo())), 0);
    let before = texts(&a.engine, "bo");
    assert_eq!(texts(&a.restart().engine, "bo"), before);
}

#[test]
fn a_third_person_gets_nothing_of_it_whoever_passes_it_on() {
    let (mut a, mut b, _) = named();
    let mut d = machine(4);
    let (cy, delta) = (name("cy"), name("delta"));
    a.engine.admit_human(cy, key(4).id(), delta, NOW).unwrap();
    talk(&mut a.engine, &mut d.engine);
    talk(&mut a.engine, &mut b.engine);
    write(&mut a.engine, "bo", "between us");
    write(&mut b.engine, "ann", "also this");
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut d.engine);
    talk(&mut b.engine, &mut d.engine);
    for with in ["ann", "bo"] {
        assert!(texts(&d.engine, with).is_empty());
    }
    let asked = d.engine.versions().clone();
    assert!(asked.seen(key(1).id()) > 0);
    let nothing = murmur_core::VersionVector::default();
    let all = d.engine.missing_from(&nothing, 10_000).unwrap();
    for entry in all {
        let body = String::from_utf8_lossy(&entry.body);
        assert!(!body.contains("between us") && !body.contains("also this"));
    }
}

/// The history is what the tools of agents read.
#[test]
fn no_list_that_an_agent_can_read_has_it() {
    let (mut a, mut b, _) = named();
    let id = write(&mut a.engine, "bo", "a secret word");
    talk(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.entry(id).unwrap(), None);
        let all = format!("{:?}", engine.history(None, 10_000).unwrap());
        assert!(!all.contains("secret"), "{all}");
        let agents = format!("{:?}", engine.agents());
        assert!(!agents.contains("secret"), "{agents}");
    }
}

#[test]
fn nobody_can_write_or_confirm_in_the_name_of_somebody_else() {
    let (mut a, mut b, _) = named();
    let id = write(&mut a.engine, "bo", "first");
    // Bo's machine says that a message of its own is from the owner to Bo: it cannot,
    // since the author is who signed it.
    let next = a.engine.versions().seen(key(2).id()) + 1;
    let forged = forge(2, next, NOW, &said(Some(bo()), "from ann"));
    let sender = Some(key(2).id());
    a.engine.receive_from(sender, vec![forged], NOW).unwrap();
    assert_eq!(texts(&a.engine, "bo").len(), 1);

    // The owner cannot make their own message look read.
    let read = PersonNote::Read { upto: vec![id] };
    let note = Packed::new(&read).unwrap();
    let to = Some(bo());
    let next = a.engine.versions().seen(key(3).id()) + 1;
    let forged = forge(3, next, NOW, &Event::Personal { to, note });
    a.engine.receive(vec![forged], NOW).unwrap();
    assert_eq!(texts(&a.engine, "bo")[0].2, PersonState::Waits);
    talk(&mut a.engine, &mut b.engine);
}

#[test]
fn a_blocked_person_brings_nothing_and_is_not_told() {
    let (mut a, mut b, mut c) = named();
    write(&mut b.engine, "ann", "before");
    talk(&mut a.engine, &mut b.engine);
    a.engine.block_person(&name("bo"), true, NOW).unwrap();
    talk(&mut a.engine, &mut c.engine);
    let refused = a
        .engine
        .tell_person(&name("bo"), "x".into(), Vec::new(), None, NOW);
    assert_eq!(refused, Err(EngineError::PersonBlocked(name("bo"))));

    write(&mut b.engine, "ann", "after");
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    for engine in [&a.engine, &c.engine] {
        let all = texts(engine, "bo");
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(all[0].0, "before");
    }
    // Nothing says to them that they are blocked: it is as if nobody was there.
    assert_eq!(texts(&b.engine, "ann")[0].2, PersonState::Waits);
    assert!(!b.engine.is_person_blocked(None));

    a.engine.block_person(&name("bo"), false, NOW).unwrap();
    assert_eq!(texts(&a.engine, "bo")[0].0, "after");
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(texts(&b.engine, "ann")[0].2, PersonState::Arrived);
}

#[test]
fn nobody_can_block_for_somebody_else() {
    let (mut a, _, _) = named();
    let blocked = PersonBond::Blocked {
        who: Some(bo()),
        blocked: true,
    };
    let bond = Packed::new(&blocked).unwrap();
    let next = a.engine.versions().seen(key(2).id()) + 1;
    let forged = forge(2, next, NOW, &Event::Bond { to: None, bond });
    a.engine.receive(vec![forged], NOW).unwrap();
    assert!(!a.engine.is_person_blocked(Some(bo())));
}

#[test]
fn a_file_is_only_for_the_one_who_got_it() {
    let (mut a, mut b, _) = named();
    let mut d = machine(4);
    let (cy, delta) = (name("cy"), name("delta"));
    a.engine.admit_human(cy, key(4).id(), delta, NOW).unwrap();
    talk(&mut a.engine, &mut d.engine);
    let file = Attachment {
        hash: [7; 32],
        size: 3,
        media_type: "image/png".into(),
        name: "plan.png".into(),
    };
    let files = vec![file.clone()];
    a.engine
        .tell_person(&name("bo"), String::new(), files, None, NOW)
        .unwrap();
    talk(&mut a.engine, &mut b.engine);
    assert!(a.engine.may_fetch(&file.hash, key(2).id(), NOW));
    assert!(!a.engine.may_fetch(&file.hash, key(4).id(), NOW));
    // Who got it does not pass it on, and it is not said whether it is there.
    assert!(!b.engine.may_fetch(&file.hash, key(4).id(), NOW));
    assert!(a.engine.is_between_people(&file.hash));
    assert_eq!(b.engine.recent_person_files(10).unwrap(), [file]);
}

#[test]
fn only_others_who_are_in_the_room_can_be_written_to() {
    let (mut a, mut b, _) = named();
    let mut to = |who: &str| {
        a.engine
            .tell_person(&name(who), "x".into(), Vec::new(), None, NOW)
    };
    assert_eq!(to("ann"), Err(EngineError::OwnHuman));
    assert_eq!(to("cy"), Err(EngineError::UnknownHuman(name("cy"))));
    write(&mut b.engine, "ann", "x");
    talk(&mut a.engine, &mut b.engine);
    a.engine.remove_human(&name("bo"), NOW).unwrap();
    let gone = a
        .engine
        .tell_person(&name("bo"), "x".into(), Vec::new(), None, NOW);
    assert_eq!(gone, Err(EngineError::UnknownHuman(name("bo"))));
    // What a removed person writes after that does not count.
    write(&mut b.engine, "ann", "still here");
    let entries = b.engine.missing_from(a.engine.versions(), 100).unwrap();
    a.engine.receive(entries, NOW).unwrap();
    assert!(!a.engine.person_chats(NOW).contains_key(&Some(bo())));
}
