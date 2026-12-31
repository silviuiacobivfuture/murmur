//! What a reviewer has to say before a task is done, and what comes before new work.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{shop::draft, shop::*, *};
use murmur_core::Policy;
use murmur_engine::{Engine, Telling};
use murmur_proto::{
    Author, Check, Finisher, Held, Level, Preset, Refused, Scope, Sender, TaskAct, TaskId,
    TaskPart, TaskState,
};

const HUMAN: Author = Author::Human;
const POINTS: &str = "- A customer pays by card.\n- A receipt comes by e-mail.";
const SAW: &str = "The receipt was in the mail box after a minute.";

fn code(refused: Refused) -> &'static str {
    use murmur_core::Diagnostic as _;
    refused.code()
}

/// A task with two points, finished by `two` and with `eye` for its review.
fn reviewed(a: &mut Engine, b: &mut Engine) -> TaskId {
    let mut act_new = new("Customers can pay by card");
    if let TaskAct::New { draft, .. } = &mut act_new {
        draft.done_when = POINTS.into();
    }
    let task = TaskId::New(act(a, by("one"), act_new));
    act(a, by("one"), give(&task, agent(2, "two")));
    sync(a, b);
    b.act_alone(
        by("two"),
        TaskAct::Begin { task: task.clone() },
        vec![],
        1_000,
    )
    .unwrap();
    act(b, by("two"), finish(&task));
    sync(a, b);
    let review = TaskAct::Review {
        task: task.clone(),
        by: agent(2, "eye"),
    };
    act(a, by("one"), review);
    sync(a, b);
    task
}

#[test]
fn nobody_accepts_without_proof_for_each_point() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    change(a, level(Level::of(Preset::Normal)));
    let task = reviewed(a, b);
    let plain = TaskAct::Accept { task: task.clone() };
    let missing = Refused::Held(Held::NoProof { points: 2, said: 0 });
    assert_eq!(refused(b, by("eye"), plain), missing);
    for lazy in [
        &[][..],
        &[TRIED],
        &[TRIED, TRIED],
        &[TRIED, "Works."],
        &[TRIED, "A receipt comes by e-mail."],
        &["Cards work, I looked.", "Paid with one."],
    ] {
        let refusal = refused(b, by("eye"), proof(&task, lazy));
        assert_eq!(code(refusal), "task.no_proof", "{lazy:?}");
    }
    // Only its reviewer can say so.
    let refusal = refused(a, by("one"), proof(&task, &[TRIED, SAW]));
    assert_eq!(code(refusal), "task.not_allowed");
    act(b, by("eye"), proof(&task, &[TRIED, SAW]));
    sync(a, b);
    let done = only(a);
    assert_eq!(done, only(b));
    assert_eq!(done.info.state, TaskState::Done);
    let shown: Vec<_> = done.proof.points.iter().collect();
    assert_eq!(shown[0].point, "A customer pays by card.");
    assert_eq!((shown.len(), shown[1].tried.as_str()), (2, SAW));
}

#[test]
fn in_light_one_line_is_enough_and_without_review_none() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    change(a, level(Level::of(Preset::Light)));
    let task = reviewed(a, b);
    let plain = TaskAct::Accept { task: task.clone() };
    assert_eq!(code(refused(b, by("eye"), plain)), "task.no_proof");
    act(b, by("eye"), proof(&task, &[TRIED]));
    assert_eq!(only(b).info.state, TaskState::Done);
}

#[test]
fn where_the_human_finishes_the_reviewer_looks_first() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    change(a, level(Level::of(Preset::Light)));
    change(a, finisher(Finisher::Human));
    let task = reviewed(a, b);
    act(b, by("eye"), proof(&task, &[TRIED]));
    sync(a, b);
    for engine in [&*a, &*b] {
        let task = only(engine);
        assert_eq!(task.info.state, TaskState::Review);
        assert_eq!(task.proof.points.len(), 1);
    }
    let accept = || TaskAct::Accept { task: task.clone() };
    let who = &[TaskPart::Human];
    let state = TaskState::Review;
    let only_human = Refused::TaskNotAllowed { state, who };
    assert_eq!(refused(b, by("eye"), accept()), only_human);
    // Back in work, what was tried is worth nothing any more.
    act(a, HUMAN, give_back(&task));
    assert!(only(a).proof.points.is_empty());
    sync(a, b);
    act(b, by("two"), finish(&task));
    assert!(only(b).proof.points.is_empty());
    act(b, by("eye"), proof(&task, &[SAW]));
    act(b, HUMAN, accept());
    let done = only(b);
    assert_eq!(done.info.state, TaskState::Done);
    assert_eq!(done.proof.points[0].tried, SAW);
}

#[test]
fn a_proof_is_only_for_the_text_that_was_tried() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    change(a, level(Level::of(Preset::Light)));
    change(a, finisher(Finisher::Human));
    let task = reviewed(a, b);
    act(b, by("eye"), proof(&task, &[TRIED]));
    sync(a, b);
    let again = TaskAct::Edit {
        task: task.clone(),
        draft: draft("Customers can pay by bank transfer"),
    };
    act(a, HUMAN, again);
    sync(a, b);
    assert!(only(a).proof.points.is_empty() && only(b).proof.points.is_empty());
}

#[test]
fn a_task_of_an_agent_has_five_points_at_most() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let mut large = new("Customers can pay by card");
    if let TaskAct::New { draft, .. } = &mut large {
        draft.done_when = (0..6).map(|n| format!("- Point {n}\n")).collect();
    }
    let refusal = refused(a, by("one"), large.clone());
    assert_eq!(refusal, Refused::Held(Held::TooBig(6)));
    act(a, HUMAN, large);
}

#[test]
fn a_review_comes_before_new_work() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    b.set_policy(
        &Scope::Machine("beta".parse().unwrap()),
        Some(Policy::Auto),
        1_000,
    )
    .unwrap();
    let first = reviewed(a, b);
    let key = b.tasks()[0].info.key.clone();
    let next = TaskId::New(act(a, by("one"), new("Another matter entirely")));
    let tell = Telling {
        from: Sender::Agent("one".parse().unwrap()),
        to: "eye@beta".parse().unwrap(),
        text: "Yours".into(),
    };
    a.act_telling(
        by("one"),
        give(&next, agent(2, "eye")),
        None,
        false,
        vec![tell],
        1_000,
    )
    .unwrap();
    sync(a, b);
    let begin = || TaskAct::Begin { task: next.clone() };
    let begun = |b: &mut Engine| b.act_alone(by("eye"), begin(), vec![], 1_000);
    let refusal = match begun(b) {
        Err(murmur_engine::EngineError::Refused(refused)) => refused,
        other => panic!("{other:?}"),
    };
    assert_eq!(refusal, Refused::Held(Held::ReviewFirst(key)));
    // Its message waits as long, and comes when nothing is in the way any more.
    let arrives = |b: &mut Engine| {
        let open = b.ready("sc", false).unwrap();
        open.iter()
            .any(|item| format!("{item:?}").contains("Yours"))
    };
    assert!(!arrives(b));
    let waits = TaskAct::Wait {
        task: first.clone(),
        what: "The test shop is closed.".into(),
    };
    act(b, by("eye"), waits);
    assert!(arrives(b));
    begun(b).unwrap();
}

#[test]
fn where_agents_are_free_nobody_has_to_prove_anything() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = reviewed(a, b);
    change(a, level(Level::of(Preset::Off)));
    sync(a, b);
    act(b, by("eye"), TaskAct::Accept { task });
    assert_eq!(only(b).info.state, TaskState::Done);
    // Each check can be off alone.
    let own = Level::of(Preset::Normal).with(Check::Proof, false);
    assert_eq!(own.preset, Preset::Own);
}
