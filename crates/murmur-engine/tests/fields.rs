//! Priority, dates, size and order of tasks: what the lead says, what the Human changes in
//! Plane, and which task goes first.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{shop::*, *};
use murmur_core::Policy;
use murmur_engine::{Engine, OrderInPlane, Telling};
use murmur_proto::{
    Author, Estimate, Event, Item, Packed, PlaneLack, PlanePart, Planned, Priority, Refused, Scope,
    Sender, Task, TaskAct, TaskId, TaskPlan, TaskState, day_end, day_of,
};

const HUMAN: Author = Author::Human;
const HOUR: u64 = 3_600_000;

fn priority(task: &TaskId, priority: Priority) -> TaskAct {
    TaskAct::Priority {
        task: task.clone(),
        priority,
    }
}

fn of(engine: &Engine, task: &TaskId) -> Task {
    let id = engine.present_id(task);
    let mut all = engine.tasks().into_iter();
    all.find(|one| one.id.as_ref() == Some(&id)).unwrap()
}

fn plan(engine: &mut Engine, title: &str, plan: TaskPlan<TaskId>) -> TaskId {
    let task = Planned::New(new(title));
    engine
        .plan_task(&by("one"), task, plan, false, 1_000)
        .unwrap()
}

fn important(priority: Priority, due: Option<&str>) -> TaskPlan<TaskId> {
    TaskPlan {
        priority: Some(priority),
        due: due.map(|day| day_end(day).unwrap()),
        ..TaskPlan::default()
    }
}

/// Both machines read the same list, which knows all that they did.
fn list(a: &mut Engine, b: &mut Engine, tasks: Vec<Task>, at: u64) {
    for engine in [a, b] {
        let seen = seen(engine);
        engine.set_plane(Some(listed(tasks.clone(), seen, at)));
    }
}

#[test]
fn only_the_lead_and_the_human_say_how_important_it_is() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    for who in ["two", "eye"] {
        let no = refused(b, by(who), priority(&task, Priority::Urgent));
        assert!(
            matches!(no, Refused::TaskNotAllowed { .. }),
            "{who}: {no:?}"
        );
    }
    act(a, by("one"), priority(&task, Priority::High));
    act(a, HUMAN, priority(&task, Priority::Urgent));
    sync(a, b);
    assert_eq!(of(b, &task).info.place.priority, Priority::Urgent);
    act(a, HUMAN, priority(&task, Priority::None));
    assert_eq!(of(a, &task).info.place.priority, Priority::None);
}

/// A machine that does not keep to the rules writes it all the same.
#[test]
fn nobody_believes_a_priority_of_a_worker() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    for who in ["two", "eye"] {
        let forged = entry(by(who), priority(&task, Priority::Urgent));
        let forged = Event::Task(Packed::new(&forged).unwrap());
        let sequence = a.versions().seen(b.id()) + 1;
        a.receive(vec![forge(2, sequence, 5_000, &forged)], 5_000)
            .unwrap();
        assert_eq!(of(a, &task).info.place.priority, Priority::None, "{who}");
    }
}

#[test]
fn tasks_that_wait_stand_in_the_order_of_their_turn() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let wanted = [
        ("Customers can pay by card", Priority::Urgent, None),
        (
            "A receipt arrives by letter",
            Priority::High,
            Some("2027-01-05"),
        ),
        (
            "Somebody can ask for help",
            Priority::High,
            Some("2027-02-05"),
        ),
        ("The shop shows its prices", Priority::High, None),
        (
            "People find the address",
            Priority::None,
            Some("2027-01-04"),
        ),
        ("Everybody can read the rules", Priority::None, None),
    ];
    // Whoever wrote one first says nothing.
    for (title, priority, due) in wanted.iter().rev() {
        // An agent would need a goal for so many.
        let task = Planned::New(new(title));
        a.plan_task(&HUMAN, task, important(*priority, *due), false, 1_000)
            .unwrap();
    }
    let titles: Vec<_> = a.tasks().into_iter().map(|one| one.info.title).collect();
    assert_eq!(titles, wanted.map(|(title, ..)| title));
}

fn read(engine: &mut Engine) -> Vec<String> {
    let items = engine.ready("sb", false).unwrap();
    let ids: Vec<_> = items.iter().map(|item| item.id).collect();
    engine.delivered("sb", &ids, 1_000).unwrap();
    let text = |item: Item| match item.event {
        Event::Message(message) => message.text,
        other => panic!("{other:?}"),
    };
    items.into_iter().map(text).collect()
}

fn told(engine: &mut Engine, task: &TaskId, text: &str) {
    let tell = Telling {
        from: Sender::Agent("one".parse().unwrap()),
        to: "two@beta".parse().unwrap(),
        text: text.into(),
    };
    let give = give(task, agent(2, "two"));
    let told = engine.act_telling(by("one"), give, None, false, vec![tell], 1_000);
    told.unwrap();
}

#[test]
fn a_worker_gets_the_more_important_task_first() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let small = plan(
        a,
        "Everybody can read the rules",
        important(Priority::Low, None),
    );
    let large = plan(
        a,
        "Customers can pay by card",
        important(Priority::Urgent, None),
    );
    sync(a, b);
    let policy = Some(Policy::Auto);
    b.set_policy(&Scope::Machine("beta".parse().unwrap()), policy, 1_000)
        .unwrap();
    told(a, &small, "the small one");
    told(a, &large, "the large one");
    sync(a, b);
    let first = read(b);
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].contains("the large one"), "{first:?}");
    assert_eq!(of(b, &large).info.state, TaskState::InWork);
    assert_eq!(read(b), Vec::<String>::new());
}

/// An important one that cannot begin does not hold back what can.
#[test]
fn an_important_task_that_waits_holds_nothing_back() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let other = plan(a, "The shop shows its prices", TaskPlan::default());
    let small = plan(a, "Everybody can read the rules", TaskPlan::default());
    let large = TaskPlan {
        after: Some(vec![other]),
        ..important(Priority::Urgent, None)
    };
    let large = plan(a, "Customers can pay by card", large);
    sync(a, b);
    let policy = Some(Policy::Auto);
    b.set_policy(&Scope::Machine("beta".parse().unwrap()), policy, 1_000)
        .unwrap();
    told(a, &large, "the large one");
    told(a, &small, "the small one");
    sync(a, b);
    let first = read(b);
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].contains("the small one"), "{first:?}");
}

#[test]
fn what_the_human_changes_in_plane_counts() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let mut task = item(1, TaskState::ToDo, "Sam");
    list(a, b, vec![task.clone()], 1_000);
    let id = in_plane(1);
    let first = act(a, by("one"), priority(&id, Priority::Low));
    let time = TaskAct::Time {
        task: id.clone(),
        due: day_end("2027-01-05"),
        expect: Some(3 * HOUR),
    };
    let second = act(a, by("one"), time);
    for entry in [first, second] {
        carry(a, entry, Some(id.clone()), 1_500);
    }
    sync(a, b);
    // It was written there, and then the Human changed all of it.
    task.info.place.priority = Priority::Urgent;
    task.info.place.time.due = day_end("2027-01-09");
    task.info.place.time.start = day_end("2027-01-02");
    let size = |word: &str, over, most| Estimate {
        word: word.into(),
        over,
        most: Some(most),
        expect: most,
    };
    task.info.place.time.estimate = Some(size("M", 2 * HOUR, 4 * HOUR));
    list(a, b, vec![task.clone()], 2_000);
    for engine in [&*a, &*b] {
        let place = of(engine, &id).info.place;
        assert_eq!(place.priority, Priority::Urgent);
        let day = |at: Option<u64>| at.map(day_of).unwrap();
        assert_eq!(day(place.time.due), "2027-01-09");
        assert_eq!(day(place.time.start), "2027-01-02");
        // It still has that size, so what the lead said is more exact.
        assert_eq!(place.time.expect, Some(3 * HOUR));
    }
    task.info.place.time.estimate = Some(size("L", 4 * HOUR, 8 * HOUR));
    list(a, b, vec![task.clone()], 3_000);
    assert_eq!(of(b, &id).info.place.time.expect, Some(8 * HOUR));
    (task.info.place.priority, task.info.place.time.due) = (Priority::None, None);
    list(a, b, vec![task], 4_000);
    let place = of(a, &id).info.place;
    assert_eq!((place.priority, place.time.due), (Priority::None, None));
}

fn ordered(engine: &mut Engine, first: &[u32], gone: &[u32]) {
    let all = |numbers: &[u32]| numbers.iter().map(|one| in_plane(*one)).collect();
    let one = OrderInPlane {
        task: in_plane(1),
        first: all(first),
        gone: all(gone),
    };
    engine.ordered_in_plane(&one, 1_000).unwrap();
}

fn after(engine: &Engine) -> Vec<String> {
    of(engine, &in_plane(1)).info.place.after
}

#[test]
fn an_order_that_the_human_makes_in_plane_counts() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let items = (1..=3).map(|number| item(number, TaskState::ToDo, "Sam"));
    list(a, b, items.collect(), 1_000);
    ordered(a, &[2], &[]);
    sync(a, b);
    assert_eq!(after(b), ["SHOP-2"]);
    // It is only said once.
    let before = a.versions().seen(a.id());
    ordered(a, &[2], &[]);
    assert_eq!(a.versions().seen(a.id()), before);
    ordered(a, &[3], &[2]);
    assert_eq!(after(a), ["SHOP-3"]);
    // The lead takes it back. It stays in Plane, and does not come back here.
    let none = TaskPlan {
        after: Some(Vec::new()),
        ..TaskPlan::default()
    };
    a.plan_task(&by("one"), Planned::Known(in_plane(1)), none, false, 1_000)
        .unwrap();
    ordered(a, &[3], &[]);
    assert_eq!(after(a), Vec::<String>::new());
}

/// Nobody can stop the work with an order that makes no sense.
#[test]
fn an_order_in_plane_that_cannot_be_is_left_out() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let mut items: Vec<_> = (1..=3)
        .map(|number| item(number, TaskState::ToDo, "Sam"))
        .collect();
    items.push(item(4, TaskState::Done, "Sam"));
    list(a, b, items, 1_000);
    ordered(a, &[1], &[]);
    assert_eq!(after(a), Vec::<String>::new(), "after itself");
    ordered(a, &[4, 77], &[]);
    assert_eq!(after(a), Vec::<String>::new(), "done, and not known");
    let back = TaskPlan {
        after: Some(vec![in_plane(1)]),
        ..TaskPlan::default()
    };
    a.plan_task(&by("one"), Planned::Known(in_plane(2)), back, false, 1_000)
        .unwrap();
    ordered(a, &[2], &[]);
    assert_eq!(after(a), Vec::<String>::new(), "a circle");
}

#[test]
fn the_room_says_what_its_project_has_turned_off() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let mut list = listed(vec![item(1, TaskState::ToDo, "Sam")], seen(a), 1_000);
    list.lacks = vec![PlaneLack {
        project: project(),
        name: "Shop".into(),
        states: vec![TaskState::Later],
        off: vec![PlanePart::Module, PlanePart::Estimate],
    }];
    a.set_plane(Some(list));
    let lacks = a.room_settings().projects[0].plane_lacks();
    assert_eq!(
        lacks,
        [
            "Turned off in Plane, so murmur leaves it out: Module, Estimate.",
            "Plane has no state for: Later. No task can go there.",
        ]
    );
}
