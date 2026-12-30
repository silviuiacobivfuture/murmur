//! The history of one agent, and which answers wait for the Human.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{office::*, *};
use murmur_core::Entry;
use murmur_engine::{Draft, Engine};
use murmur_net::MachineKey;
use murmur_proto::{
    Answer, Ask, Closed, Dialog, DialogReply, EntryId, Event, Item, MAX_READ, Message, Question,
    Sender,
};

const DAY: u64 = 24 * 60 * 60 * 1000;

/// Gives an agent what the Human wrote to it.
fn give(engine: &mut Engine, claude: &str) {
    let items = engine.ready(claude, false).unwrap();
    let ids: Vec<_> = items.iter().map(|item| item.id).collect();
    engine.delivered(claude, &ids, 1_000).unwrap();
}

fn answer(engine: &mut Engine, claude: &str, text: &str, now: u64) -> bool {
    engine.turn(claude, true, false, None, None, now).unwrap();
    engine.answer(claude, text, now).unwrap()
}

fn unread(engine: &Engine) -> Vec<String> {
    let items = engine.unread_answers(1_000).into_iter();
    items.map(text).collect()
}

fn text(item: Item) -> String {
    match item.event {
        Event::Message(Message { text, .. })
        | Event::Answer(Answer { text, .. })
        | Event::Question(Question { text, .. })
        | Event::ClipText(text) => text,
        Event::Dialog(_) => "dialog".into(),
        Event::DialogAnswer { .. } => "dialog answered".into(),
        Event::DialogClosed { .. } => "dialog closed".into(),
        other => panic!("unexpected {other:?}"),
    }
}

/// Oldest first, read in pages of `size`.
fn with(engine: &Engine, agent: &str, size: usize) -> Vec<String> {
    let agent = agent.parse().unwrap();
    let mut all: Vec<Item> = Vec::new();
    loop {
        let before = all.last().map(|item| item.timestamp);
        let page = engine.history_with(&agent, before, size).unwrap();
        let is_last = page.len() < size;
        all.extend(page);
        if is_last {
            return all.into_iter().rev().map(text).collect();
        }
    }
}

fn say(engine: &mut Engine, from: Option<&str>, to: &str, text: &str) -> EntryId {
    let from = from.map_or(Sender::User, |name| Sender::Agent(name.parse().unwrap()));
    let draft = Draft {
        text: text.into(),
        why: "so that it is known".into(),
        ..Draft::default()
    };
    let sent = engine.send(from, &to.parse().unwrap(), draft, 1_000);
    sent.unwrap()[0].id
}

/// As a changed murmur, or one that knows of dialogs already, would write it.
fn write(seed: u8, engine: &Engine, author: &MachineKey, event: &Event) -> Entry {
    let next = engine.versions().seen(author.id()) + 1;
    let mut entry = forge(seed, next, 1_000, event);
    entry.lasting = false;
    sign(seed, &mut entry);
    entry
}

#[test]
fn a_quiet_agent_is_found_among_much_else() {
    let (mut a, mut b) = pair();
    enable(&mut a.engine, "sq", "quiet");
    sync(&mut a.engine, &mut b.engine);
    say(&mut a.engine, None, "quiet@alpha", "first");
    give(&mut a.engine, "sq");
    for round in 0..60 {
        let noise = format!("noise {round}");
        a.engine.copy_text(noise.clone(), 1_000).unwrap();
        say(&mut a.engine, Some("one"), "two@beta", &noise);
    }
    answer(&mut a.engine, "sq", "done", 1_000);
    let why = "it matters";
    let asked = a.engine.ask_human("sq", "which?", why, vec![], 1_000);
    asked.unwrap();
    say(&mut a.engine, Some("quiet"), "two@beta", "look here");
    a.engine.copy_text("the end".into(), 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    let expected = ["first", "done", "which?", "look here"];
    for size in [1, 2, 3, 4, 100] {
        for engine in [&a.engine, &b.engine] {
            assert_eq!(with(engine, "quiet@alpha", size), expected, "{size}");
        }
    }
    let two = with(&b.engine, "two@beta", 7);
    assert_eq!(two.len(), 61);
    assert_eq!(two.last().unwrap(), "look here");
    let a = a.restart();
    assert_eq!(with(&a.engine, "quiet@alpha", 3), expected);
    assert!(with(&a.engine, "nobody@alpha", 3).is_empty());
    let unknown = "one@nowhere".parse().unwrap();
    assert!(a.engine.history_with(&unknown, None, 3).is_err());
}

/// An agent here keeps its history when its Claude session gets another name.
#[test]
fn an_agent_is_found_under_its_former_names() {
    let (mut a, _b) = pair();
    say(&mut a.engine, None, "one@alpha", "before");
    let title = Some("Better name");
    let turn = a.engine.turn("sa", true, true, None, title, 1_000);
    turn.unwrap();
    say(&mut a.engine, None, "better-name@alpha", "after");
    let both = ["before", "after"];
    assert_eq!(with(&a.engine, "better-name@alpha", 1), both);
    // The old name belongs to somebody else now.
    enable(&mut a.engine, "sn", "one");
    say(&mut a.engine, None, "one@alpha", "to the new one");
    assert_eq!(with(&a.engine, "better-name@alpha", 1), ["after"]);
}

#[test]
fn a_dialog_is_shown_with_how_it_ended() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let dialog = Event::Dialog(Dialog {
        from: "one".parse().unwrap(),
        ask: Ask::Questions(vec![]),
    });
    let dialog = write(1, &a.engine, &key(1), &dialog);
    let id = EntryId {
        author: dialog.author,
        sequence: dialog.sequence,
    };
    let reply = DialogReply::Allow(false);
    let answered = Event::DialogAnswer { dialog: id, reply };
    let how = Closed::Terminal;
    let mut closed = forge(
        1,
        id.sequence + 1,
        1_000,
        &Event::DialogClosed { dialog: id, how },
    );
    closed.lasting = false;
    sign(1, &mut closed);
    let mut c = machine(3);
    let name = "gamma".parse().unwrap();
    // The answer arrives before the dialog.
    b.engine.admit(key(3).id(), name, 1_000).unwrap();
    sync(&mut b.engine, &mut c.engine);
    let answered = write(2, &b.engine, &key(2), &answered);
    assert_eq!(c.engine.receive(vec![answered], 1_000).unwrap(), 1);
    assert!(with(&c.engine, "one@alpha", 5).is_empty());
    let rest = vec![dialog, closed];
    assert_eq!(c.engine.receive(rest, 1_000).unwrap(), 2);
    let mut shown = with(&c.engine, "one@alpha", 1);
    shown.sort();
    assert_eq!(shown, ["dialog", "dialog answered", "dialog closed"]);
    assert!(with(&c.engine, "two@beta", 1).is_empty());
}

#[test]
fn an_agent_that_answers_hundreds_of_times_is_one_thing_to_read() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    say(&mut a.engine, None, "two@beta", "go");
    sync(&mut a.engine, &mut b.engine);
    give(&mut b.engine, "sb");
    for n in 0..300 {
        assert!(answer(&mut b.engine, "sb", &n.to_string(), 1_000));
    }
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(unread(&a.engine), ["299"]);
    let newest = a.engine.unread(1_000)[0];
    // One that came while the Human read the one before.
    let earlier = EntryId {
        sequence: newest.sequence - 1,
        ..newest
    };
    assert!(a.engine.mark_read(&[earlier], 1_000).unwrap());
    assert_eq!(unread(&a.engine), ["299"]);
    assert!(a.engine.mark_read(&[newest], 1_000).unwrap());
    assert!(unread(&a.engine).is_empty());
    // An older mark changes nothing, and one mark is all that is kept.
    assert!(!a.engine.mark_read(&[earlier, newest], 1_000).unwrap());
    assert_eq!(a.engine.read_answers(), [newest]);
    let mut a = a.restart();
    assert!(unread(&a.engine).is_empty());

    assert!(answer(&mut b.engine, "sb", "more", 1_000));
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(unread(&a.engine), ["more"]);
    // Nobody has to read what is a month old.
    assert!(a.engine.unread(1_000 + 31 * DAY).is_empty());
}

#[test]
fn a_mark_can_arrive_before_its_answer() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    say(&mut a.engine, None, "two@beta", "go");
    sync(&mut a.engine, &mut b.engine);
    give(&mut b.engine, "sb");
    answer(&mut b.engine, "sb", "done", 1_000);
    let read = b.engine.unread(1_000);
    assert!(b.engine.mark_read(&read, 1_000).unwrap());
    let told = b.engine.read_answers();
    assert!(a.engine.learn_read(&told, 1_000).unwrap());
    // It says nothing about what it does not have.
    assert!(a.engine.read_answers().is_empty());
    let mut a = a.restart();
    sync(&mut a.engine, &mut b.engine);
    assert!(unread(&a.engine).is_empty());
    assert_eq!(a.engine.read_answers(), read);
    // What is not an answer is not kept, whoever names it.
    let other = EntryId {
        sequence: 1,
        ..read[0]
    };
    assert!(!a.engine.mark_read(&[other], 1_000).unwrap());
    assert!(!a.engine.learn_read(&[other], 1_000).unwrap());
}

/// The oldest marks are given up, without showing those answers again, and
/// machines that tell each other come to the same.
#[test]
fn marks_stay_bounded_and_agree() {
    let (mut a, mut b) = pair();
    let count = MAX_READ + 20;
    for n in 0..count {
        let folder = Path::new("/x");
        let name = Some(format!("a{n}").parse().unwrap());
        let claude = format!("s{n}");
        let now = 1_000 + n as u64;
        let enabled = b.engine.enable_agent(&claude, name, None, folder, now);
        enabled.unwrap();
        say(&mut b.engine, None, &format!("a{n}@beta"), "go");
        give(&mut b.engine, &claude);
        assert!(answer(&mut b.engine, &claude, &n.to_string(), now));
    }
    sync(&mut a.engine, &mut b.engine);
    let all = a.engine.unread(1_000);
    assert_eq!(all.len(), count);
    let (first, second) = all.split_at(count / 2);
    a.engine.mark_read(first, 1_000).unwrap();
    b.engine.mark_read(second, 1_000).unwrap();
    for _ in 0..2 {
        let (of_a, of_b) = (a.engine.read_answers(), b.engine.read_answers());
        a.engine.learn_read(&of_b, 1_000).unwrap();
        b.engine.learn_read(&of_a, 1_000).unwrap();
    }
    assert_eq!(a.engine.read_answers(), b.engine.read_answers());
    // Then they have nothing more to tell each other.
    let told = b.engine.read_answers();
    assert!(!a.engine.learn_read(&told, 1_000).unwrap());
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.read_answers().len(), MAX_READ);
        assert!(unread(engine).is_empty());
    }
}

#[test]
fn answers_wait_only_for_the_human_they_are_for() {
    let (mut a, mut b, mut c) = office();
    let asked = say(&mut a.engine, None, "two@beta", "from ann");
    talk(&mut a.engine, &mut b.engine);
    // Ann is not the Human of that agent, so Bo has to allow it.
    b.engine.decide(asked, true, 1_000).unwrap();
    give(&mut b.engine, "sb");
    assert!(answer(&mut b.engine, "sb", "for ann", 1_000));
    say(&mut b.engine, None, "two@beta", "from bo");
    give(&mut b.engine, "sb");
    assert!(answer(&mut b.engine, "sb", "for bo", 1_000));
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    // Beta has both answers, and the newer one is not for Ann.
    assert_eq!(unread(&a.engine), ["for ann"]);
    assert_eq!(unread(&c.engine), ["for ann"]);
    assert_eq!(unread(&b.engine), ["for bo"]);
    assert_eq!(with(&a.engine, "two@beta", 9), ["from ann", "for ann"]);

    // Bo's machine claims to answer what was written to somebody else.
    let other = say(&mut a.engine, None, "one@alpha", "to my own");
    talk(&mut a.engine, &mut b.engine);
    let forged = Event::Answer(Answer {
        from: "three".parse().unwrap(),
        to: other,
        group: None,
        text: "believe me".into(),
    });
    let forged = write(2, &a.engine, &key(2), &forged);
    assert_eq!(a.engine.receive(vec![forged], 1_000).unwrap(), 1);
    assert_eq!(unread(&a.engine), ["for ann"]);
}

#[test]
fn what_is_deleted_is_forgotten_here_too() {
    let (mut a, _b) = pair();
    say(&mut a.engine, None, "one@alpha", "go");
    give(&mut a.engine, "sa");
    answer(&mut a.engine, "sa", "done", 1_000);
    let read = a.engine.unread(1_000);
    a.engine.mark_read(&read, 1_000).unwrap();
    let nothing = murmur_engine::Retention {
        messages: Some(0),
        ..Default::default()
    };
    a.engine.set_retention(nothing, 1_000).unwrap();
    while a.engine.clean(1_000 + 40 * DAY).unwrap() {}
    assert!(with(&a.engine, "one@alpha", 5).is_empty());
    assert!(a.engine.read_answers().is_empty());
    assert!(unread(&a.engine).is_empty());
}
