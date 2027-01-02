//! Search, and the history of what was decided.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{shop::*, *};
use murmur_engine::{Engine, Words};
use murmur_proto::{
    Change, Event, Level, PastBy, PastKind, PastLine, Preset, Priority, READS, Sender, TaskAct,
};

fn past(engine: &Engine, kind: Option<PastKind>) -> Vec<PastLine> {
    past_by(engine, kind, None)
}

fn past_by(engine: &Engine, kind: Option<PastKind>, agent: Option<&str>) -> Vec<PastLine> {
    let agent = agent.map(|agent| agent.parse().unwrap());
    let agent = agent.as_ref();
    let (mut lines, mut next) = engine.past(kind, agent, None, 2).unwrap();
    while let Some(before) = next {
        let (more, after) = engine.past(kind, agent, Some(before), 2).unwrap();
        lines.extend(more);
        next = after;
    }
    lines
}

fn told(lines: &[PastLine]) -> Vec<String> {
    let who = |line: &PastLine| match &line.by {
        PastBy::You => "you".to_owned(),
        PastBy::Agent { agent } => agent.to_string(),
        PastBy::Murmur => "murmur".into(),
        PastBy::Other { name } => name.clone(),
    };
    let lines = lines.iter();
    lines
        .map(|line| format!("{} on {}: {}", who(line), line.machine, line.what))
        .collect()
}

#[test]
fn words_are_found_in_pages_and_in_every_conversation() {
    let (mut a, _) = pair();
    let to = "two@beta".parse().unwrap();
    for n in 0..5 {
        let text = format!("Card number {n}");
        let sent = a
            .engine
            .send(Sender::User, &to, common::draft(text), 1_000 + n);
        sent.unwrap();
    }
    let sent = a
        .engine
        .send(Sender::User, &to, common::draft("Nothing".into()), 2_000);
    sent.unwrap();
    let words = Words::new("NUMBER card").unwrap();
    let mut texts = Vec::new();
    let mut next = None;
    loop {
        let (items, after) = a.engine.find(&words, READS, next, 2).unwrap();
        texts.extend(items.into_iter().map(|item| match item.event {
            Event::Message(message) => message.text,
            other => panic!("{other:?}"),
        }));
        next = after;
        if next.is_none() {
            break;
        }
    }
    let expected: Vec<_> = (0..5).rev().map(|n| format!("Card number {n}")).collect();
    assert_eq!(texts, expected);
}

#[test]
fn a_change_of_the_human_is_told_once_and_the_same_everywhere() {
    let (mut a, mut b) = shop();
    change(&mut a.engine, level(Level::of(Preset::Strict)));
    let program = Change::Program {
        project: project(),
        key: "SHOP".into(),
        command: Some("scripts/check.sh".into()),
    };
    change(&mut a.engine, program);
    sync(&mut a.engine, &mut b.engine);
    let lines = told(&past(&a.engine, Some(PastKind::Room)));
    assert_eq!(
        lines[..2],
        [
            "you on alpha: changed: check command of SHOP: scripts/check.sh",
            "you on alpha: changed: checks of SHOP: Strict"
        ]
    );
    assert_eq!(told(&past(&b.engine, Some(PastKind::Room))), lines);
}

#[test]
fn tasks_are_named_and_what_did_not_count_is_left_out() {
    let (mut a, _) = shop();
    act(
        &mut a.engine,
        murmur_proto::Author::Human,
        new("Customers can pay by card"),
    );
    let lines = past(&a.engine, Some(PastKind::Task));
    assert_eq!(
        told(&lines),
        ["you on alpha: wrote “Customers can pay by card”"]
    );
    assert!(lines[0].task.is_some());
}

/// Also the steps without a text. What another agent, murmur or the Human did is not there.
#[test]
fn one_list_says_what_one_agent_did_to_tasks() {
    let (mut a, mut b) = shop();
    let task = begun(&mut a.engine, &mut b.engine);
    let high = TaskAct::Priority {
        task: task.clone(),
        priority: Priority::High,
    };
    act(&mut a.engine, by("one"), high);
    sync(&mut a.engine, &mut b.engine);
    act(&mut b.engine, by("two"), finish(&task));
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        let did = |who| told(&past_by(engine, Some(PastKind::Task), Some(who)));
        let (lead, worker) = (did("one@alpha"), did("two@beta"));
        assert!(
            lead[0].starts_with("one@alpha on alpha: set the priority of"),
            "{lead:?}"
        );
        assert!(worker[0].contains("to review"), "{worker:?}");
        assert!(lead.iter().all(|line| line.starts_with("one@alpha ")));
        assert!(worker.iter().all(|line| line.starts_with("two@beta ")));
        // The same name on another machine is another agent.
        assert!(did("two@alpha").is_empty());
    }
}
