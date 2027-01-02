//! Only the lead and the Human write tasks. All others propose, and take what nobody has.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forge, machine, shop::*, sync};
use murmur_engine::{Engine, EngineError, Judging};
use murmur_proto::{
    Author, EntryId, Event, Held, Judged, MAX_PROPOSALS, Packed, Refused, TaskAct, TaskId,
    TaskPart, TaskState,
};

const HUMAN: Author = Author::Human;
const TITLE: &str = "Customers can pay by card";

fn propose(title: &str, about: Option<TaskId>) -> TaskAct {
    TaskAct::Propose {
        project: None,
        draft: draft(title),
        about,
    }
}

fn judging(proposal: EntryId, verdict: Judged) -> Judging {
    Judging {
        proposal,
        verdict,
        task: None,
        note: match verdict {
            Judged::Refused => "We have it already.".into(),
            _ => String::new(),
        },
    }
}

fn judge(engine: &mut Engine, who: &Author, how: Judging) -> Result<EntryId, EngineError> {
    engine.judge(who, how, false, 2_000)
}

fn held(result: Result<EntryId, EngineError>) -> Held {
    match result {
        Err(EngineError::Refused(Refused::Held(held))) => held,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_proposal_is_no_task_until_the_lead_says_so() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let asked = act(b, by("two"), propose(TITLE, None));
    sync(a, b);
    for engine in [&*a, &*b] {
        assert!(engine.tasks().is_empty());
        let all = engine.proposals(false);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].1.by.as_ref().unwrap().to_string(), "two@beta");
    }
    judge(a, &by("one"), judging(asked, Judged::Added)).unwrap();
    sync(a, b);
    assert_eq!(only(b).info.title, TITLE);
    assert!(b.proposals(false).is_empty());
    let me = "two@beta".parse().unwrap();
    let answers = b.proposals_answered(&me);
    let answer = answers[0].1.answer.as_ref().unwrap();
    assert_eq!(answer.verdict, Judged::Added);
    assert_eq!(answer.task.as_ref(), Some(&only(b).info.key));
}

#[test]
fn a_proposal_changes_a_task_or_is_joined_or_refused() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = TaskId::New(act(a, by("one"), new(TITLE)));
    sync(a, b);
    let other = "Customers can pay by card or invoice";
    let change = act(b, by("two"), propose(other, Some(task.clone())));
    let joined = act(b, by("two"), propose("A receipt arrives", None));
    let no = act(b, by("eye"), propose("The page is purple", None));
    sync(a, b);
    judge(a, &by("one"), judging(change, Judged::Changed)).unwrap();
    // Without the other task or a reason the proposer learns nothing.
    assert!(matches!(
        held(judge(a, &by("one"), judging(joined, Judged::Joined))),
        Held::Proposal(_)
    ));
    let mut silent = judging(no, Judged::Refused);
    silent.note = " ".into();
    assert!(matches!(
        held(judge(a, &by("one"), silent)),
        Held::Proposal(_)
    ));
    let mut with = judging(joined, Judged::Joined);
    with.task = Some(task);
    judge(a, &by("one"), with).unwrap();
    judge(a, &HUMAN, judging(no, Judged::Refused)).unwrap();
    sync(a, b);
    assert_eq!(only(b).info.title, other);
    assert!(b.proposals(false).is_empty());
    assert_eq!(b.proposals(true).len(), 3);
}

#[test]
fn nobody_but_the_lead_and_the_human_answers() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let asked = act(b, by("two"), propose(TITLE, None));
    for who in ["two", "eye"] {
        let refusal = held(judge(b, &by(who), judging(asked, Judged::Added)));
        assert_eq!(refusal, Held::LeadOnly);
    }
    assert!(b.tasks().is_empty());
    sync(a, b);
    // A machine that says so all the same is not believed.
    let act = TaskAct::Judge {
        proposal: TaskId::New(asked),
        verdict: Judged::Added,
        task: None,
        note: String::new(),
    };
    let sequence = b.versions().seen(b.id()) + 1;
    let forged = Packed::new(&entry(by("two"), act)).unwrap();
    let forged = forge(2, sequence, 5_000, &Event::Task(forged));
    a.receive(vec![forged], 5_000).unwrap();
    assert_eq!(a.proposals(false).len(), 1);
    // Nor one that writes the task itself.
    let forged = Packed::new(&entry(by("two"), new(TITLE))).unwrap();
    let forged = forge(2, sequence + 1, 5_000, &Event::Task(forged));
    a.receive(vec![forged], 5_000).unwrap();
    assert!(a.tasks().is_empty());
}

#[test]
fn the_first_answer_counts_also_from_two_machines() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let asked = act(b, by("two"), propose(TITLE, None));
    sync(a, b);
    a.judge(&HUMAN, judging(asked, Judged::Refused), false, 3_000)
        .unwrap();
    b.judge(&HUMAN, judging(asked, Judged::Added), false, 4_000)
        .unwrap();
    sync(a, b);
    assert_eq!(a.proposals(true), b.proposals(true));
    let answer = a.proposals(true).remove(0).1.answer.unwrap();
    assert_eq!(answer.verdict, Judged::Refused);
    let late = held(judge(a, &by("one"), judging(asked, Judged::Added)));
    assert!(matches!(late, Held::Proposal(_)));
}

#[test]
fn it_waits_for_the_next_lead_and_outlasts_a_restart() {
    let (mut a, mut b) = shop();
    let asked = act(&mut b.engine, by("two"), propose(TITLE, None));
    sync(&mut a.engine, &mut b.engine);
    let next = "eye@beta".parse().unwrap();
    a.engine.set_lead(&next, 2_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    let mut b = b.restart().engine;
    assert_eq!(b.proposals(false).len(), 1);
    let old = held(judge(
        &mut a.engine,
        &by("one"),
        judging(asked, Judged::Added),
    ));
    assert_eq!(old, Held::LeadOnly);
    judge(&mut b, &by("eye"), judging(asked, Judged::Added)).unwrap();
    assert_eq!(only(&b).info.title, TITLE);
}

#[test]
fn a_stuck_agent_cannot_flood_the_lead() {
    let (_a, mut b) = shop();
    let b = &mut b.engine;
    for number in 0..MAX_PROPOSALS {
        act(
            b,
            by("two"),
            propose(&format!("Wish of number {number}"), None),
        );
    }
    let more = refused(b, by("two"), propose("One more of them", None));
    assert_eq!(more, Refused::Held(Held::Proposals(MAX_PROPOSALS)));
    // The others still can.
    act(b, by("eye"), propose("One more of them", None));
}

#[test]
fn others_neither_create_nor_change_what_a_task_says() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    let edit = TaskAct::Edit {
        task: task.clone(),
        draft: draft("Customers can pay by letter"),
    };
    // Also not the agent that works on it.
    for what in [new("Something of my own"), edit] {
        let refusal = refused(b, by("two"), what.clone());
        match what {
            TaskAct::New { .. } => assert_eq!(refusal, Refused::Held(Held::LeadOnly)),
            _ => assert!(
                matches!(&refusal, Refused::TaskNotAllowed { who, .. } if *who == [TaskPart::Human, TaskPart::Lead]),
                "{refusal:?}"
            ),
        }
    }
    let text = "The bank is closed on Friday.".to_owned();
    act(b, by("eye"), TaskAct::Comment { task, text });
    assert_eq!(only(b).info.title, TITLE);
}

#[test]
fn a_worker_takes_what_nobody_has() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = TaskId::New(act(a, by("one"), new(TITLE)));
    sync(a, b);
    let to_two = give(&task, agent(2, "two"));
    b.claim_task(&by("two"), to_two, false, 2_000).unwrap();
    assert_eq!(only(b).info.state, TaskState::InWork);
    let other = b.claim_task(&by("eye"), give(&task, agent(2, "eye")), false, 2_000);
    assert!(other.is_err());
    assert_eq!(only(b).info.worker.unwrap().agent.as_str(), "two");
}

#[test]
fn two_that_take_it_at_once_end_with_one_worker() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let next = "eye@beta".parse().unwrap();
    a.set_lead(&next, 1_500).unwrap();
    sync(a, b);
    let task = TaskId::New(act(b, by("eye"), new(TITLE)));
    sync(a, b);
    let to_one = give(&task, agent(1, "one"));
    a.claim_task(&by("one"), to_one, false, 3_000).unwrap();
    let to_two = give(&task, agent(2, "two"));
    b.claim_task(&by("two"), to_two, false, 4_000).unwrap();
    sync(a, b);
    assert_eq!(only(a), only(b));
    assert_eq!(only(a).info.worker.unwrap().to_string(), "one@alpha");
}

#[test]
fn the_lead_holds_no_task() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = TaskId::New(act(a, by("one"), new(TITLE)));
    for who in [by("one"), HUMAN] {
        let refusal = refused(a, who, give(&task, agent(1, "one")));
        assert_eq!(refusal, Refused::Held(Held::LeadFree));
    }
    act(a, by("one"), give(&task, agent(2, "two")));
    sync(a, b);
    // Nobody is told apart from before, so what it had must not stay with it.
    a.set_lead(&"two@beta".parse().unwrap(), 2_000).unwrap();
    sync(a, b);
    let refusal = refused(b, by("two"), give(&task, agent(2, "two")));
    assert!(matches!(refusal, Refused::Held(_)), "{refusal:?}");
}

#[test]
fn an_agent_alone_in_its_room_plans_and_works() {
    let mut a = machine(1);
    let a = &mut a.engine;
    a.found("alpha".parse().unwrap(), 1_000).unwrap();
    let name = Some("one".parse().unwrap());
    let folder = std::path::Path::new("/a");
    a.enable_agent("sa", name, None, folder, 1_000).unwrap();
    change(a, works(agent(1, "one"), true));
    change(a, tasks(true));
    assert!(a.is_alone());
    let task = TaskId::New(act(a, by("one"), new(TITLE)));
    a.claim_task(&by("one"), give(&task, agent(1, "one")), false, 2_000)
        .unwrap();
    assert_eq!(only(a).info.state, TaskState::InWork);
}
