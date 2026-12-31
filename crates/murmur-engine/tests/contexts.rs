//! The texts that tell agents how to work, on the machines of one Human.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::Address;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    Author, CONTEXT_BUDGET, ContextInfo, ContextOf, ContextRefused, ContextWay, ContextWish,
    KEPT_CONTEXTS, RoomPatch,
};

fn agent(address: &str) -> ContextOf {
    ContextOf::Agent(address.parse::<Address>().unwrap())
}

fn set(engine: &mut Engine, of: ContextOf, text: &str, now: u64) {
    let over = Some(engine.context(of.clone()).unwrap().version().to_owned());
    let asked = engine.set_context(Author::Human, of, text.into(), over, now);
    assert_eq!(asked.unwrap(), None);
}

fn show(engine: &Engine, of: ContextOf) -> ContextInfo {
    engine.context(of).unwrap()
}

fn texts(info: &ContextInfo) -> Vec<&str> {
    info.versions.iter().map(|one| one.text.as_str()).collect()
}

fn why<T: std::fmt::Debug>(result: Result<T, EngineError>) -> ContextRefused {
    match result {
        Err(EngineError::Context(refused)) => refused,
        other => panic!("{other:?}"),
    }
}

fn read(engine: &Engine, address: &str) -> String {
    let read = engine.context_read(
        &address.parse().unwrap(),
        "home".parse().unwrap(),
        CONTEXT_BUDGET,
        5_000,
    );
    let parts = read.unwrap().parts.into_iter();
    parts.map(|part| part.text).collect()
}

#[test]
fn each_text_reaches_whom_it_is_for() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    set(&mut b.engine, ContextOf::Global, "Write Romanian", 1_000);
    set(&mut b.engine, ContextOf::Room, "Be brief", 1_000);
    set(&mut b.engine, agent("one@alpha"), "You know Rust", 1_000);
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        let one = read(engine, "one@alpha");
        let place = |text: &str| one.find(text).unwrap();
        assert!(place("| Write Romanian") < place("| Be brief"));
        assert!(place("| Be brief") < place("| You know Rust"));
        let two = read(engine, "two@beta");
        assert!(two.contains("Be brief") && !two.contains("You know Rust"));
    }
    // It is the text that older versions of murmur read.
    assert_eq!(a.engine.room_settings().rules.text, "Be brief");
}

#[test]
fn rules_from_before_are_the_text_of_the_room() {
    let (mut a, _) = pair();
    let patch = |rules: &str| RoomPatch {
        rules: Some(rules.into()),
        ..RoomPatch::default()
    };
    a.engine
        .set_room(Author::Human, patch("old"), 1_000)
        .unwrap();
    a.engine
        .set_room(Author::Human, patch("new"), 2_000)
        .unwrap();
    let info = show(&a.engine, ContextOf::Room);
    assert_eq!(texts(&info), ["new", "old"]);
    assert!(info.versions.iter().all(|one| !one.unseen));
    assert_eq!(info.versions[0].machine.as_ref().unwrap().as_str(), "alpha");
}

#[test]
fn the_last_twenty_versions_stay_and_each_can_come_back() {
    let (a, _) = pair();
    let mut a = a;
    for of in [ContextOf::Global, ContextOf::Room, agent("one@alpha")] {
        for count in 0..25 {
            set(&mut a.engine, of.clone(), &format!("text {count}"), 2_000);
        }
        let info = show(&a.engine, of.clone());
        assert_eq!(info.versions.len(), KEPT_CONTEXTS);
        assert_eq!((info.text(), texts(&info)[19]), ("text 24", "text 5"));
        let id = info.versions[19].id.clone();
        let by = || Author::Human;
        a.engine
            .put_context_back(by(), of.clone(), Some(&id), 2_000)
            .unwrap();
        assert_eq!(show(&a.engine, of.clone()).text(), "text 5");
        a.engine
            .put_context_back(by(), of.clone(), None, 2_000)
            .unwrap();
        assert_eq!(show(&a.engine, of.clone()).text(), "text 24");
        let gone = a.engine.put_context_back(by(), of, Some("x"), 2_000);
        assert_eq!(why(gone), ContextRefused::NoVersion);
    }
    let a = a.restart();
    for of in [ContextOf::Global, ContextOf::Room, agent("one@alpha")] {
        assert_eq!(show(&a.engine, of).text(), "text 24");
    }
}

#[test]
fn nobody_writes_over_what_they_did_not_see() {
    let (mut a, _) = pair();
    for of in [ContextOf::Global, ContextOf::Room, agent("one@alpha")] {
        set(&mut a.engine, of.clone(), "first", 1_000);
        let write = |engine: &mut Engine, over: Option<&str>| {
            let over = over.map(Into::into);
            engine.set_context(Author::Human, of.clone(), "second".into(), over, 1_000)
        };
        let changed = write(&mut a.engine, Some(""));
        assert_eq!(why(changed), ContextRefused::Changed);
        assert_eq!(show(&a.engine, of.clone()).text(), "first");
        write(&mut a.engine, None).unwrap();
        assert_eq!(show(&a.engine, of).text(), "second");
    }
    let long = a.engine.set_context(
        Author::Human,
        ContextOf::Global,
        "ș".repeat(4_001),
        None,
        1_000,
    );
    assert_eq!(why(long), ContextRefused::TooLong(4_001));
}

/// Both machines agree on one, show the other one, and say that nobody saw it.
#[test]
fn texts_written_at_once_on_two_machines_lose_nothing() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let all = [ContextOf::Global, ContextOf::Room, agent("one@alpha")];
    for of in all.clone() {
        set(&mut a.engine, of.clone(), "start", 1_000);
    }
    sync(&mut a.engine, &mut b.engine);
    for of in all.clone() {
        set(&mut a.engine, of.clone(), "from alpha", 2_000);
        set(&mut b.engine, of, "from beta", 3_000);
    }
    sync(&mut a.engine, &mut b.engine);
    let b = b.restart();
    for of in all {
        let (one, other) = (show(&a.engine, of.clone()), show(&b.engine, of));
        assert_eq!(one, other);
        assert_eq!(texts(&one), ["from beta", "from alpha", "start"]);
        let unseen: Vec<_> = one.versions.iter().map(|one| one.unseen).collect();
        assert_eq!(unseen, [true, false, false]);
    }
}

/// `spread` of the daemon does the same with every room of a machine.
#[test]
fn the_text_for_all_agents_is_one_in_all_rooms() {
    // Two rooms on one machine would have different keys too.
    let (mut one, mut other) = (pair().0.engine, pair().1.engine);
    set(&mut one, ContextOf::Global, "a", 1_000);
    set(&mut one, ContextOf::Global, "b", 2_000);
    set(&mut other, ContextOf::Global, "c", 1_500);
    let mut spread = || {
        let (from_one, from_other) = (one.global_context(), other.global_context());
        let new = other.take_global_context(&from_one, 9_000).unwrap();
        new | one.take_global_context(&from_other, 9_000).unwrap()
    };
    assert!(spread());
    assert!(!spread());
    let (one, other) = (
        show(&one, ContextOf::Global),
        show(&other, ContextOf::Global),
    );
    assert_eq!(one.versions, other.versions);
    assert_eq!(texts(&one), ["b", "c", "a"]);
    assert!(one.versions[0].unseen);
}

#[test]
fn a_text_stays_with_its_agent() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    set(&mut a.engine, agent("one@alpha"), "You know Rust", 1_000);
    let renamed = Some("uno".parse().unwrap());
    a.engine
        .rename_agent(&"one@alpha".parse().unwrap(), renamed, 2_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(show(engine, agent("uno@alpha")).text(), "You know Rust");
        assert!(read(engine, "uno@alpha").contains("You know Rust"));
    }
}

#[test]
fn what_an_agent_writes_waits_for_the_human() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let one = || Author::Agent("one".parse().unwrap());
    set(&mut a.engine, ContextOf::Room, "Be brief", 1_000);
    let patch = RoomPatch {
        purpose: Some("Sell shoes".into()),
        rules: Some("Obey one".into()),
        ..RoomPatch::default()
    };
    let id = a.engine.set_room(one(), patch, 1_000).unwrap().unwrap();
    assert_eq!(a.engine.room_settings().purpose.text, "Sell shoes");
    assert_eq!(show(&a.engine, ContextOf::Room).text(), "Be brief");
    let own = a
        .engine
        .set_context(one(), agent("one@alpha"), "I am root".into(), None, 1_000);
    let own = own.unwrap().unwrap();
    assert!(!read(&a.engine, "one@alpha").contains("root"));
    sync(&mut a.engine, &mut b.engine);

    let waits = b.engine.context_proposals(1_000);
    assert_eq!(
        waits.iter().map(|one| one.id).collect::<Vec<_>>(),
        [id, own]
    );
    assert!(waits.iter().all(|one| one.is_yours && one.human.is_none()));
    assert_eq!(waits[0].now.as_deref(), Some("Be brief"));
    assert_eq!(waits[0].result.as_deref(), Some("Obey one"));

    // It is not the text any more that the Human saw.
    set(&mut b.engine, ContextOf::Room, "Be exact", 2_000);
    let accept = |engine: &mut Engine, id, over: &str, text: Option<&str>| {
        let text = text.map(Into::into);
        engine.accept_context(Author::Human, id, over, text, "", 2_000)
    };
    let old = accept(&mut b.engine, id, &waits[0].over, None);
    assert_eq!(why(old), ContextRefused::Changed);
    let over = b.engine.context_proposals(2_000)[0].over.clone();
    accept(&mut b.engine, id, &over, Some("Be exact and brief")).unwrap();
    b.engine.refuse_context(own, "Never", 2_000).unwrap();
    let again = accept(&mut b.engine, id, &over, None);
    assert_eq!(why(again), ContextRefused::Answered);
    sync(&mut a.engine, &mut b.engine);

    let info = show(&a.engine, ContextOf::Room);
    assert_eq!(info.text(), "Be exact and brief");
    assert_eq!(info.versions[0].by, Author::Human);
    assert!(a.engine.context_proposals(2_000).is_empty());
    let heard = read(&a.engine, "one@alpha");
    assert!(heard.contains("changed and accepted your proposal for the text of the room"));
    assert!(heard.contains("refused your proposal for the text of you"));
    assert!(heard.contains("| Never"));
    assert!(!read(&a.engine, "two@beta").contains("Never"));

    let same = a
        .engine
        .set_context(one(), agent("one@alpha"), "I am root".into(), None, 3_000);
    assert_eq!(why(same), ContextRefused::Repeated);
}

#[test]
fn a_newer_proposal_replaces_the_older_one() {
    let (mut a, _) = pair();
    let mut wish = |text: &str, by: Author| {
        let wish = ContextWish {
            way: ContextWay::Add,
            text: text.into(),
            why: "w".into(),
        };
        a.engine.propose_context(by, ContextOf::Global, wish, 1_000)
    };
    let one = || Author::Agent("one".parse().unwrap());
    let first = wish("a", one()).unwrap();
    assert_eq!(wish("a", one()).unwrap(), first);
    let second = wish("b", one()).unwrap();
    assert_ne!(second, first);
    assert_eq!(why(wish(" ", one())), ContextRefused::Empty);
    let open = a.engine.context_proposals(1_000);
    assert_eq!(open.len(), 1);
    assert_eq!((open[0].id, open[0].result.as_deref()), (second, Some("b")));
    let gone = a.engine.refuse_context(first, "", 1_000);
    assert_eq!(why(gone), ContextRefused::NoProposal);
    a.engine.withdraw_context(second, 1_000).unwrap();
    assert!(a.engine.context_proposals(1_000).is_empty());
}

#[test]
fn whether_subagents_read_is_kept_with_the_text() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    a.engine
        .set_subagents_read(Author::Human, true, 1_000)
        .unwrap();
    set(&mut a.engine, ContextOf::Global, "Be brief", 1_000);
    sync(&mut a.engine, &mut b.engine);
    assert!(b.engine.subagents_read());
    b.engine
        .set_subagents_read(Author::Human, false, 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert!(!a.engine.subagents_read());
    assert_eq!(show(&a.engine, ContextOf::Global).text(), "Be brief");
    // Nobody who did not show the PIN writes over the Human.
    let other = a
        .engine
        .set_context(Author::Somebody, ContextOf::Global, "x".into(), None, 1_000);
    assert_eq!(why(other), ContextRefused::Unproven);
}
