//! Goals, the order of tasks, questions, and risky work.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{shop::*, *};
use murmur_core::Policy;
use murmur_engine::{Engine, EngineError, Telling};
use murmur_proto::{
    Author, Check, EntryId, Held, Level, Planned, Preset, Refused, Risk, Scope, Sender, TaskAct,
    TaskId, TaskPlace, TaskPlan, TaskQuestion, TaskState,
};

const HUMAN: Author = Author::Human;

fn risk(risk: Risk) -> TaskPlan<TaskId> {
    TaskPlan {
        risk: Some(risk),
        ..TaskPlan::default()
    }
}

fn in_goal(goal: &TaskId, after: &[&TaskId]) -> TaskPlan<TaskId> {
    TaskPlan {
        part_of: Some(goal.clone()),
        after: Some(after.iter().map(|one| (*one).clone()).collect()),
        ..TaskPlan::default()
    }
}

fn plan(engine: &mut Engine, title: &str, plan: TaskPlan<TaskId>) -> TaskId {
    let (one, task) = (by("one"), Planned::New(new(title)));
    engine.plan_task(&one, task, plan, false, 1_000).unwrap()
}

fn goal(engine: &mut Engine) -> TaskId {
    let place = TaskPlan {
        goal: true,
        ..TaskPlan::default()
    };
    plan(engine, "Customers can buy without calling us", place)
}

fn held(result: Result<impl std::fmt::Debug, EngineError>) -> Held {
    match result {
        Err(EngineError::Refused(Refused::Held(held))) => held,
        other => panic!("{other:?}"),
    }
}

fn told(engine: &mut Engine, task: &TaskId) {
    let tell = Telling {
        from: Sender::Agent("one".parse().unwrap()),
        to: "two@beta".parse().unwrap(),
        text: "This task is yours now.".into(),
    };
    let give = give(task, agent(2, "two"));
    let told = engine.act_telling(by("one"), give, None, false, vec![tell], 1_000);
    told.unwrap();
}

fn read(engine: &mut Engine) -> usize {
    let items = engine.ready("sb", false).unwrap();
    let ids: Vec<_> = items.iter().map(|item| item.id).collect();
    engine.delivered("sb", &ids, 1_000).unwrap();
    ids.len()
}

fn begin(engine: &mut Engine, task: &TaskId) -> Result<EntryId, EngineError> {
    let act = TaskAct::Begin { task: task.clone() };
    engine.act_alone(by("two"), act, vec![], 1_000)
}

fn state(engine: &Engine, task: &TaskId) -> TaskState {
    let id = engine.present_id(task);
    let mut all = engine.tasks().into_iter();
    let found = all.find(|one| one.id.as_ref() == Some(&id));
    found.unwrap().info.state
}

/// As the daemon does it.
fn follow(engine: &mut Engine) -> usize {
    let open = engine.open_tasks().into_iter();
    let steps: Vec<_> = open
        .filter_map(|(task, seats)| Some((task.id?, seats.parts?.follow?)))
        .collect();
    let count = steps.len();
    for (task, to) in steps {
        let act = TaskAct::Follow { task, to };
        engine.act_alone(by("one"), act, vec![], 1_000).unwrap();
    }
    count
}

/// Gives, begins, finishes, reviews and accepts one.
fn done(a: &mut Engine, b: &mut Engine, task: &TaskId) {
    act(a, by("one"), give(task, agent(2, "two")));
    sync(a, b);
    begin(b, task).unwrap();
    act(b, by("two"), finish(task));
    sync(a, b);
    let review = TaskAct::Review {
        task: task.clone(),
        by: agent(2, "eye"),
    };
    act(a, by("one"), review);
    sync(a, b);
    act(b, by("eye"), proof(task, &[TRIED]));
    sync(a, b);
}

#[test]
fn a_task_waits_for_what_comes_before_it_and_then_goes_by_itself() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let first = plan(a, "Customers can pay by card", TaskPlan::default());
    let after = TaskPlan {
        after: Some(vec![first.clone()]),
        ..TaskPlan::default()
    };
    let second = plan(a, "A receipt arrives by letter", after);
    sync(a, b);
    let policy = Some(Policy::Auto);
    b.set_policy(&Scope::Machine("beta".parse().unwrap()), policy, 1_000)
        .unwrap();
    told(a, &second);
    sync(a, b);
    assert_eq!(read(b), 0);
    assert!(matches!(held(begin(b, &second)), Held::NotReady { .. }));
    let info = b
        .tasks()
        .into_iter()
        .find(|one| one.id == Some(second.clone()));
    let place = info.unwrap().info.place;
    assert_eq!(place.after.len(), 1);
    assert!(place.not_ready.unwrap().contains("comes first"));

    // The other order would be a circle.
    let mut back = in_goal(&second, &[&second]);
    back.part_of = None;
    let known = Planned::Known(first.clone());
    let circle = a.plan_task(&by("one"), known, back, false, 1_000);
    assert!(matches!(held(circle), Held::Circle(_)));

    act(a, HUMAN, TaskAct::Accept { task: first });
    sync(a, b);
    assert_eq!(read(b), 1);
    assert_eq!(state(b, &second), TaskState::InWork);
}

#[test]
fn a_circle_of_two_machines_that_were_apart_holds_nobody_back() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let one = plan(a, "Customers can pay by card", TaskPlan::default());
    let two = plan(a, "A receipt arrives by letter", TaskPlan::default());
    sync(a, b);
    let after = |task: &TaskId| TaskPlan {
        after: Some(vec![task.clone()]),
        ..TaskPlan::default()
    };
    a.plan_task(
        &HUMAN,
        Planned::Known(one.clone()),
        after(&two),
        false,
        1_000,
    )
    .unwrap();
    b.plan_task(
        &HUMAN,
        Planned::Known(two.clone()),
        after(&one),
        false,
        1_000,
    )
    .unwrap();
    sync(a, b);
    assert_eq!(a.tasks(), b.tasks());
    for task in a.tasks() {
        assert_eq!(task.info.place.not_ready, None);
    }
}

#[test]
fn a_question_holds_only_its_own_task() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let asks = TaskPlan {
        questions: vec![TaskQuestion {
            ask: "Which cards do we take?".into(),
            proposed: "All that our bank takes".into(),
        }],
        ..TaskPlan::default()
    };
    let task = plan(a, "Customers can pay by card", asks);
    let other = plan(a, "A receipt arrives by letter", TaskPlan::default());
    act(a, by("one"), give(&task, agent(2, "two")));
    act(a, by("one"), give(&other, agent(2, "two")));
    sync(a, b);
    assert_eq!(held(begin(b, &task)), Held::QuestionOpen(1));
    begin(b, &other).unwrap();
    // The Human answers on the other machine.
    let question = b.questions().pop().unwrap();
    let murmur_proto::Event::Question(asked) = &question.event else {
        panic!("{question:?}");
    };
    assert_eq!(asked.options, ["All that our bank takes"]);
    assert_eq!(b.task_answers(&task)[0].answer, None);
    let answer = murmur_engine::Draft {
        text: "Only two of them".into(),
        reply_to: Some(question.id),
        ..murmur_engine::Draft::default()
    };
    let to = murmur_core::Recipient::Agent("one@alpha".parse().unwrap());
    b.send(Sender::User, &to, answer, 1_000).unwrap();
    sync(a, b);
    let said = a.task_answers(&task);
    assert_eq!(said[0].answer.as_deref(), Some("Only two of them"));
    act(b, by("two"), finish(&other));
    begin(b, &task).unwrap();
}

#[test]
fn risky_work_needs_the_human_before_and_after() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = plan(a, "Customers can pay by card", risk(Risk::Money));
    act(a, by("one"), give(&task, agent(2, "two")));
    sync(a, b);
    assert_eq!(held(begin(b, &task)), Held::Careful(Some(Risk::Money)));
    assert!(only(b).info.place.asks_first);
    // No agent says that it is harmless after all.
    let lower = TaskAct::Risk {
        task: task.clone(),
        risk: Risk::Nothing,
    };
    let lowered = refused(a, by("one"), lower);
    assert_eq!(lowered, Refused::Held(Held::Careful(Some(Risk::Money))));

    let allow = TaskAct::Allow {
        task: task.clone(),
        text: Some(only(a).info.seen),
    };
    act(a, HUMAN, allow.clone());
    sync(a, b);
    begin(b, &task).unwrap();
    // The worker sees something worse, and waits again.
    let worse = TaskAct::Risk {
        task: task.clone(),
        risk: Risk::NoWayBack,
    };
    act(b, by("two"), worse);
    let stopped = refused(b, by("two"), finish(&task));
    assert_eq!(stopped, Refused::Held(Held::Careful(Some(Risk::NoWayBack))));
    act(b, HUMAN, allow);
    act(b, by("two"), finish(&task));
    sync(a, b);
    let review = TaskAct::Review {
        task: task.clone(),
        by: agent(2, "eye"),
    };
    act(a, by("one"), review);
    sync(a, b);
    act(b, by("eye"), proof(&task, &[TRIED]));
    sync(a, b);
    // It looked right, and still only the Human finishes it.
    assert_eq!(state(a, &task), TaskState::Review);
    act(a, HUMAN, TaskAct::Accept { task: task.clone() });
    assert_eq!(state(a, &task), TaskState::Done);
}

#[test]
fn in_strict_every_task_is_risky_and_what_the_human_wrote_is_allowed() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    change(a, level(Level::of(Preset::Strict)));
    act(a, HUMAN, new("Customers can pay by card"));
    assert!(!only(a).info.place.asks_first);
    let task = plan(a, "A receipt arrives by letter", risk(Risk::Nothing));
    let mut all = a.tasks().into_iter();
    let shown = all.find(|one| one.id == Some(task.clone())).unwrap();
    assert!(shown.info.place.asks_first && shown.info.place.all_careful);
    // Without the check nobody asks.
    change(
        a,
        level(Level::of(Preset::Strict).with(Check::Careful, false)),
    );
    assert!(a.tasks().iter().all(|one| !one.info.place.asks_first));
}

#[test]
fn a_goal_goes_with_its_tasks_and_a_stranger_to_them_reviews_it() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let goal = goal(a);
    let first = plan(a, "Customers can pay by card", in_goal(&goal, &[]));
    let given = refused(a, by("one"), give(&goal, agent(2, "two")));
    assert!(matches!(given, Refused::Held(Held::Goal(_))));
    let second = plan(a, "A receipt arrives by letter", in_goal(&goal, &[&first]));
    assert_eq!(follow(a), 0);
    done(a, b, &first);
    assert_eq!(follow(a), 1);
    assert_eq!(state(a, &goal), TaskState::InWork);
    assert_eq!(follow(a), 0);
    done(a, b, &second);
    assert_eq!(follow(a), 1);
    assert_eq!(state(a, &goal), TaskState::Review);
    sync(a, b);
    // The worker of a part cannot look at the whole.
    let review = |name: &str| TaskAct::Review {
        task: goal.clone(),
        by: agent(2, name),
    };
    assert_eq!(refused(a, by("one"), review("two")), Refused::TaskOwnWork);
    act(a, by("one"), review("eye"));
    sync(a, b);
    act(b, by("eye"), give_back(&goal));
    sync(a, b);
    // Nothing of it changed, so it stays in work.
    assert_eq!((state(a, &goal), follow(a)), (TaskState::InWork, 0));
    let third = plan(a, "The receipt has the right sum", in_goal(&goal, &[]));
    done(a, b, &third);
    assert_eq!(follow(a), 1);
    sync(a, b);
    act(b, by("eye"), proof(&goal, &[TRIED]));
    sync(a, b);
    assert_eq!(state(a, &goal), TaskState::Review);
    act(a, HUMAN, TaskAct::Accept { task: goal.clone() });
    sync(a, b);
    assert_eq!(a.tasks(), b.tasks());
    assert_eq!(state(b, &goal), TaskState::Done);
}

#[test]
fn a_cancelled_goal_takes_its_open_tasks_along() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let goal = goal(a);
    let task = plan(a, "Customers can pay by card", in_goal(&goal, &[]));
    let cancel = TaskAct::Cancel {
        task: goal.clone(),
        why: "Nobody needs it.".into(),
    };
    act(a, HUMAN, cancel);
    for one in [&goal, &task] {
        assert_eq!(state(a, one), TaskState::Cancelled);
    }
}

#[test]
fn many_tasks_need_a_goal_and_a_goal_has_a_limit() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    change(a, level(Level::of(Preset::Normal)));
    let titles: Vec<_> = (0..16)
        .map(|n| format!("Matter{n} thing{n} place{n}"))
        .collect();
    for title in &titles[..3] {
        plan(a, title, TaskPlan::default());
    }
    let more = |engine: &mut Engine, by: &Author, title: &str| {
        let task = Planned::New(new(title));
        engine.plan_task(by, task, TaskPlan::default(), false, 1_000)
    };
    assert_eq!(held(more(a, &by("one"), &titles[3])), Held::NeedsGoal);
    more(a, &HUMAN, "The Human writes what they want").unwrap();
    let goal = goal(a);
    for title in &titles[3..15] {
        plan(a, title, in_goal(&goal, &[]));
    }
    let full = a.plan_task(
        &by("one"),
        Planned::New(new(&titles[15])),
        in_goal(&goal, &[]),
        false,
        1_000,
    );
    assert_eq!(held(full), Held::GoalFull);
    assert!(a.tasks().iter().all(|one| one.info.title != titles[15]));
}

#[test]
fn off_knows_no_goals_no_order_and_no_risk() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let goal = goal(a);
    let first = plan(a, "Customers can pay by card", in_goal(&goal, &[]));
    let second = plan(a, "A receipt arrives by letter", in_goal(&goal, &[&first]));
    let danger = TaskAct::Risk {
        task: second,
        risk: Risk::Money,
    };
    act(a, by("one"), danger);
    change(a, level(Level::of(Preset::Off)));
    for (task, seats) in a.open_tasks() {
        assert_eq!(task.info.place, TaskPlace::default());
        assert!(seats.rules.is_off());
    }
}
