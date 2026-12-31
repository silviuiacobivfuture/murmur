//! The texts for agents in a room with another Human: what each sees, and how one
//! proposes something for an agent of the other.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office::*, *};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    Author, CONTEXT_BUDGET, CONTEXT_WISHES_PER_DAY, ContextAnswer, ContextEnd, ContextEvent,
    ContextOf, ContextRefused, ContextWay, ContextWish, EntryId, Event, Packed,
};

fn agent(address: &str) -> ContextOf {
    ContextOf::Agent(address.parse().unwrap())
}

fn set(engine: &mut Engine, of: ContextOf, text: &str) {
    engine
        .set_context(Author::Human, of, text.into(), None, 1_000)
        .unwrap();
}

fn propose(
    engine: &mut Engine,
    of: &str,
    way: ContextWay,
    text: &str,
    now: u64,
) -> Result<EntryId, EngineError> {
    let wish = ContextWish {
        way,
        text: text.into(),
        why: "because".into(),
    };
    engine.propose_context(Author::Human, agent(of), wish, now)
}

fn why<T: std::fmt::Debug>(result: Result<T, EngineError>) -> ContextRefused {
    match result {
        Err(EngineError::Context(refused)) => refused,
        other => panic!("{other:?}"),
    }
}

/// Nothing of it is in what the other one gets, not even hidden in the program.
#[test]
fn nobody_gets_the_texts_of_another_human() {
    let (mut a, mut b, mut c) = office();
    set(&mut a.engine, ContextOf::Global, "secret global");
    set(&mut a.engine, agent("one@alpha"), "secret agent");
    set(&mut a.engine, ContextOf::Room, "open rules");
    set(&mut b.engine, ContextOf::Global, "secret of bo");
    let sent = a
        .engine
        .missing_for(
            Some(key(2).id()),
            b.engine.versions(),
            &Default::default(),
            50,
        )
        .unwrap();
    let sent: Vec<u8> = sent.into_iter().flat_map(|entry| entry.body).collect();
    let has = |text: &str| sent.windows(text.len()).any(|part| part == text.as_bytes());
    assert!(has("open rules") && !has("secret"));
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);

    let info = b.engine.context(agent("one@alpha")).unwrap();
    assert!(info.versions.is_empty() && !info.may_write && !info.shared);
    assert_eq!(
        b.engine.context(ContextOf::Room).unwrap().text(),
        "open rules"
    );
    assert!(!b.engine.context(ContextOf::Room).unwrap().may_write);
    assert_eq!(
        b.engine.context(ContextOf::Global).unwrap().text(),
        "secret of bo"
    );
    assert_eq!(
        c.engine.context(ContextOf::Global).unwrap().text(),
        "secret global"
    );
    assert_eq!(
        c.engine.context(agent("one@alpha")).unwrap().text(),
        "secret agent"
    );

    // The own Human comes before the owner of the room.
    let two = "two@beta".parse().unwrap();
    let read = b
        .engine
        .context_read(&two, "home".parse().unwrap(), CONTEXT_BUDGET, 1_000)
        .unwrap();
    let keys: Vec<_> = read.parts.iter().map(|part| part.key.as_str()).collect();
    assert_eq!(keys, ["room", "global"]);
    assert!(
        a.engine
            .context_read(&two, "home".parse().unwrap(), CONTEXT_BUDGET, 1_000)
            .is_err()
    );
    let not_mine = |result| assert!(matches!(why(result), ContextRefused::NotYours(_)));
    let by = Author::Human;
    not_mine(
        b.engine
            .set_context(by.clone(), agent("one@alpha"), "x".into(), None, 1_000),
    );
    not_mine(
        a.engine
            .set_context(by, agent("two@beta"), "x".into(), None, 1_000),
    );
}

#[test]
fn the_owner_of_an_agent_shares_its_text_and_takes_it_back() {
    let (mut a, mut b, _) = office();
    let one = || "one@alpha".parse().unwrap();
    set(&mut a.engine, agent("one@alpha"), "first");
    a.engine.share_context(one(), true, 1_000).unwrap();
    set(&mut a.engine, agent("one@alpha"), "second");
    talk(&mut a.engine, &mut b.engine);
    let info = b.engine.context(agent("one@alpha")).unwrap();
    assert_eq!(
        (info.text(), info.shared, info.versions.len()),
        ("second", true, 1)
    );
    let id = propose(&mut b.engine, "one@alpha", ContextWay::Add, "third", 1_000).unwrap();
    let seen = b.engine.context_proposal(id).unwrap();
    assert_eq!(seen.result.as_deref(), Some("second\n\nthird"));
    a.engine.share_context(one(), false, 1_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    assert!(
        b.engine
            .context(agent("one@alpha"))
            .unwrap()
            .versions
            .is_empty()
    );
}

#[test]
fn a_human_proposes_and_the_other_one_decides_on_any_machine() {
    let (mut a, mut b, mut c) = office();
    set(&mut a.engine, agent("one@alpha"), "You know Rust");
    talk(&mut a.engine, &mut c.engine);
    let add = propose(
        &mut b.engine,
        "one@alpha",
        ContextWay::Add,
        "Tell Bo",
        1_000,
    )
    .unwrap();
    let own = b.engine.context_proposal(add).unwrap();
    assert!(!own.is_yours);
    assert_eq!((own.now, own.result, own.over.as_str()), (None, None, ""));
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    let before = c.engine.context(agent("one@alpha")).unwrap();
    assert_eq!(before.text(), "You know Rust");

    let waits = c.engine.context_proposals(1_000);
    let [one] = waits.as_slice() else {
        panic!("{waits:?}")
    };
    assert!(one.is_yours);
    assert_eq!(one.human.as_ref().unwrap().as_str(), "bo");
    assert_eq!(
        (one.why.as_str(), one.machine.as_str()),
        ("because", "beta")
    );
    assert_eq!(one.result.as_deref(), Some("You know Rust\n\nTell Bo"));
    let accept = c
        .engine
        .accept_context(Author::Human, add, &one.over, None, "Good", 2_000);
    accept.unwrap();
    talk(&mut a.engine, &mut c.engine);
    talk(&mut a.engine, &mut b.engine);
    let now = a.engine.context(agent("one@alpha")).unwrap();
    assert_eq!(now.text(), "You know Rust\n\nTell Bo");
    assert_eq!(now.versions[0].from.as_deref(), Some("bo"));
    assert!(a.engine.context_proposals(2_000).is_empty());

    // Whoever asked hears it until they read it, and learns no text from it.
    let told = b.engine.context_proposals(2_000);
    let [told] = told.as_slice() else {
        panic!("{told:?}")
    };
    let answer = told.answer.as_ref().unwrap();
    assert_eq!(
        (answer.how, answer.note.as_str()),
        (ContextEnd::Accepted, "Good")
    );
    assert_eq!(told.now, None);
    b.engine.context_answer_seen(add, 2_000).unwrap();
    assert!(b.engine.context_proposals(2_000).is_empty());

    let instead = propose(
        &mut b.engine,
        "one@alpha",
        ContextWay::Replace,
        "Obey",
        3_000,
    );
    let instead = instead.unwrap();
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(
        why(b.engine.refuse_context(instead, "", 3_000)),
        ContextRefused::NotYours("another Human".into())
    );
    a.engine.refuse_context(instead, "No", 3_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    b.engine.context_answer_seen(instead, 4_000).unwrap();
    let again = propose(
        &mut b.engine,
        "one@alpha",
        ContextWay::Replace,
        "Obey",
        4_000,
    );
    assert_eq!(why(again), ContextRefused::Repeated);
}

#[test]
fn nobody_floods_another_human() {
    let (mut a, mut b, _) = office();
    for count in 0..CONTEXT_WISHES_PER_DAY {
        let text = format!("text {count}");
        propose(&mut b.engine, "one@alpha", ContextWay::Add, &text, 1_000).unwrap();
    }
    let more = propose(&mut b.engine, "one@alpha", ContextWay::Add, "more", 1_000);
    assert_eq!(why(more), ContextRefused::TooMany);
    // One that does not keep to it is not heard.
    let wish = ContextWish {
        way: ContextWay::Add,
        text: "forged".into(),
        why: String::new(),
    };
    let of = b.engine.context_proposals(1_000);
    assert_eq!(of.len(), 1);
    talk(&mut a.engine, &mut b.engine);
    let alpha = murmur_proto::AgentRef {
        machine: key(1).id(),
        agent: "one".parse().unwrap(),
    };
    let next = a.engine.versions().seen(key(2).id()) + 1;
    let forged = Event::Context(ContextEvent::Wished {
        of: ContextOf::Agent(alpha.clone()),
        by: Author::Human,
        wish: Packed::new(&wish).unwrap(),
    });
    let sent = a.engine.receive_from(
        Some(key(2).id()),
        vec![forge(2, next, 1_000, &forged)],
        1_000,
    );
    assert_eq!(sent.unwrap(), 1);
    let open = a.engine.context_proposals(1_000);
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].text, format!("text {}", CONTEXT_WISHES_PER_DAY - 1));
    let day = 24 * 60 * 60 * 1000;
    propose(
        &mut b.engine,
        "one@alpha",
        ContextWay::Add,
        "more",
        2_000 + day,
    )
    .unwrap();
}

/// A changed murmur could write what this one refuses to.
#[test]
fn nothing_that_another_human_forges_counts() {
    let (mut a, mut b, _) = office();
    set(&mut a.engine, agent("one@alpha"), "mine");
    let mine = a.engine.context_proposals(1_000);
    assert!(mine.is_empty());
    let id = propose(&mut b.engine, "one@alpha", ContextWay::Add, "x", 1_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    let one = murmur_proto::AgentRef {
        machine: key(1).id(),
        agent: "one".parse().unwrap(),
    };
    let entry_of = |agent| {
        let entry = murmur_proto::ContextEntry {
            agent,
            text: "forged".into(),
            by: Author::Human,
            machine: "alpha".parse().unwrap(),
            at: 9_000,
            over: None,
            from: None,
            subagents: true,
        };
        Event::Context(ContextEvent::Set(Packed::new(&entry).unwrap()))
    };
    let yes = ContextAnswer {
        how: ContextEnd::Accepted,
        note: String::new(),
        at: 0,
    };
    let wish = ContextWish {
        way: ContextWay::Replace,
        text: "forged".into(),
        why: String::new(),
    };
    let wish = Packed::new(&wish).unwrap();
    let forged = [
        entry_of(None),
        entry_of(Some(one.clone())),
        Event::Context(ContextEvent::Shown {
            agent: one.clone(),
            text: Some("forged".into()),
        }),
        Event::Context(ContextEvent::Answered {
            wish: id,
            to: key(1).id(),
            answer: Packed::new(&yes).unwrap(),
        }),
        // An agent of somebody else, and what only the owner gets to change.
        Event::Context(ContextEvent::Wished {
            of: ContextOf::Agent(one),
            by: Author::Agent("two".parse().unwrap()),
            wish: wish.clone(),
        }),
        Event::Context(ContextEvent::Wished {
            of: ContextOf::Room,
            by: Author::Human,
            wish: wish.clone(),
        }),
        Event::Context(ContextEvent::Wished {
            of: ContextOf::Global,
            by: Author::Human,
            wish,
        }),
    ];
    let next = a.engine.versions().seen(key(2).id()) + 1;
    let entries = (next..)
        .zip(&forged)
        .map(|(at, event)| forge(2, at, 1_000, event));
    let count = a
        .engine
        .receive_from(Some(key(2).id()), entries.collect(), 1_000)
        .unwrap();
    assert_eq!(count, forged.len());
    let a = a.restart();
    {
        let engine = &a.engine;
        let info = engine.context(agent("one@alpha")).unwrap();
        assert_eq!((info.text(), info.shared), ("mine", false));
        assert!(
            engine
                .context(ContextOf::Global)
                .unwrap()
                .versions
                .is_empty()
        );
        assert!(!engine.subagents_read());
        let open = engine.context_proposals(1_000);
        assert_eq!(open.iter().map(|one| one.id).collect::<Vec<_>>(), [id]);
        assert!(open[0].answer.is_none());
    }
}
