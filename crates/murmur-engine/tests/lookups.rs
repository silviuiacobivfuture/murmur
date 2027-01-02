//! Lists that are kept so that nothing goes through the whole log: they find the same as
//! the log read from the start, and a request reads only what it shows.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use murmur_engine::{Draft, Engine, Retention, Words};
use murmur_proto::{EntryId, Event, Item, READS, Sender};

const DAY: u64 = 24 * 60 * 60 * 1000;

fn text(item: &Item) -> &str {
    match &item.event {
        Event::Message(message) => &message.text,
        Event::ClipText(text) => text,
        other => panic!("unexpected {other:?}"),
    }
}

/// All that is found, in pages of `size`, newest first.
fn find(engine: &Engine, words: &str, size: usize) -> Vec<String> {
    let words = Words::new(words).unwrap();
    let (mut all, mut next) = (Vec::new(), None);
    loop {
        let (items, more) = engine.find(&words, READS, next, size).unwrap();
        all.extend(items.iter().map(|item| text(item).to_owned()));
        if more.is_none() {
            return all;
        }
        assert!(next.is_none_or(|before| more.unwrap() < before));
        next = more;
    }
}

fn cost<T>(engine: &Engine, act: impl FnOnce() -> T) -> (T, u64) {
    let before = engine.entries_read();
    let result = act();
    (result, engine.entries_read() - before)
}

fn reply(engine: &mut Engine, to: &str, question: EntryId) {
    let draft = Draft {
        text: "yes".into(),
        reply_to: Some(question),
        ..Draft::default()
    };
    let sent = engine.send(Sender::User, &to.parse().unwrap(), draft, 1_000);
    sent.unwrap();
}

#[test]
fn a_search_reads_only_what_can_have_the_words() {
    let (mut a, _) = pair();
    a.engine
        .copy_text("A zebra crossing".into(), 1_000)
        .unwrap();
    for n in 0..500 {
        let text = format!("The shop moved to house {n}");
        a.engine.copy_text(text, 1_000).unwrap();
    }
    for words in ["ZEBRA", "cross zeb", "ebr"] {
        let (found, read) = cost(&a.engine, || find(&a.engine, words, 30));
        assert_eq!(found, ["A zebra crossing"]);
        assert!(read < 50, "{read} entries were read for {words}");
    }
    let (found, read) = cost(&a.engine, || find(&a.engine, "zebra shop", 30));
    assert!(found.is_empty() && read < 50, "{read}");
    // A page of what is everywhere costs a page.
    let words = Words::new("shop").unwrap();
    let (page, read) = cost(&a.engine, || a.engine.find(&words, READS, None, 30));
    assert_eq!(page.unwrap().0.len(), 30);
    assert!(read <= 100, "{read}");
    let a = a.restart();
    assert_eq!(find(&a.engine, "zebra", 1), ["A zebra crossing"]);
}

#[test]
fn what_was_deleted_is_not_found() {
    let (mut a, _) = pair();
    a.engine.copy_text("an old zebra".into(), 1_000).unwrap();
    a.engine.copy_text("a new zebra".into(), 20 * DAY).unwrap();
    assert_eq!(find(&a.engine, "zebra", 9).len(), 2);
    let retention = Retention {
        messages: None,
        clips: Some(1),
        bytes: None,
    };
    let now = 21 * DAY;
    a.engine.set_retention(retention, now).unwrap();
    while a.engine.clean(now).unwrap() {}
    assert_eq!(find(&a.engine, "zebra", 9), ["a new zebra"]);
    assert_eq!(find(&a.restart().engine, "zebra", 9), ["a new zebra"]);
}

#[test]
fn a_page_with_one_agent_reads_a_page() {
    let (mut a, _) = pair();
    send(&mut a.engine, None, "one@alpha");
    for n in 0..500 {
        a.engine.copy_text(format!("noise {n}"), 1_000).unwrap();
    }
    let one = "one@alpha".parse().unwrap();
    let (page, read) = cost(&a.engine, || a.engine.history_with(&one, None, 50));
    assert_eq!(page.unwrap().len(), 1);
    assert!(read < 10, "{read}");
}

/// Above the number of entries that are looked up one by one.
#[test]
fn a_very_busy_agent_and_a_common_word_lose_nothing() {
    const MANY: u64 = 4_300;
    let (mut a, b) = pair();
    let first = b.engine.versions().seen(key(2).id()) + 1;
    a.engine
        .receive(
            b.engine.missing_from(a.engine.versions(), 50).unwrap(),
            1_000,
        )
        .unwrap();
    let said = |n: u64| {
        let message = murmur_proto::Message {
            from: Sender::User,
            to: "one@alpha".parse().unwrap(),
            machine: key(1).id(),
            group: None,
            text: format!("word {n}"),
            attachments: vec![],
            reply_to: None,
            hops: 0,
        };
        // Many have the same time, so that some are moved.
        forge(2, first + n, 2_000 + n / 3, &Event::Message(message))
    };
    for start in (0..MANY).step_by(430) {
        let entries: Vec<_> = (start..start + 430).map(said).collect();
        assert_eq!(a.engine.receive(entries, 4_000).unwrap(), 430);
    }
    let expected: Vec<_> = (0..MANY).rev().map(|n| format!("word {n}")).collect();
    assert_eq!(find(&a.engine, "word", 200), expected);
    let one = "one@alpha".parse().unwrap();
    let (mut all, mut before) = (Vec::new(), None);
    loop {
        let page = a.engine.history_with(&one, before, 200).unwrap();
        let Some(last) = page.last() else { break };
        before = Some(last.timestamp);
        all.extend(page.iter().map(|item| text(item).to_owned()));
    }
    assert_eq!(all, expected);
}

#[test]
fn an_answer_that_comes_before_its_question_closes_it() {
    let (mut a, mut b, mut c) = trio();
    sync(&mut a.engine, &mut b.engine);
    let ask = |engine: &mut Engine, text: &str| {
        let asked = engine.ask_human("sa", text, "it matters", vec![], 1_000);
        asked.unwrap()
    };
    let (first, second) = (ask(&mut a.engine, "first?"), ask(&mut a.engine, "second?"));
    sync(&mut a.engine, &mut b.engine);
    reply(&mut b.engine, "one@alpha", first);
    // Gamma hears of the answer first.
    let (own, versions) = (key(2).id(), c.engine.versions().clone());
    let mut of_b = b.engine.missing_from(&versions, 500).unwrap();
    of_b.sort_by_key(|entry| entry.author != own);
    let (answers, others): (Vec<_>, Vec<_>) =
        of_b.into_iter().partition(|entry| entry.author == own);
    c.engine.receive(answers, 1_000).unwrap();
    c.engine.receive(others, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    let open = |engine: &Engine| -> Vec<_> {
        let questions = engine.questions();
        questions.iter().map(|item| item.id).collect()
    };
    for engine in [&a.engine, &b.engine, &c.engine] {
        assert_eq!(open(engine), [second]);
    }
    assert_eq!(open(&c.restart().engine), [second]);
}

/// Only the Human closes a question, not another agent that replies to it.
#[test]
fn an_agent_cannot_close_the_question_of_another() {
    let (mut a, mut b) = pair();
    let asked = a
        .engine
        .ask_human("sa", "Delete it?", "it is old", vec![], 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    let message = murmur_proto::Message {
        from: Sender::Agent("two".parse().unwrap()),
        to: "one@alpha".parse().unwrap(),
        machine: key(1).id(),
        group: None,
        text: "yes".into(),
        attachments: vec![],
        reply_to: Some(asked),
        hops: 0,
    };
    let next = a.engine.versions().seen(key(2).id()) + 1;
    let forged = forge(2, next, 2_000, &Event::Message(message));
    a.engine.receive(vec![forged], 2_000).unwrap();
    assert_eq!(a.engine.questions().len(), 1);
    assert_eq!(a.restart().engine.questions().len(), 1);
}
