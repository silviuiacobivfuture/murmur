//! Priority, dates, size, module and order, in a Plane that answers over HTTP.

use murmur_proto::{PlanePart, Priority, TaskInfo, day_end, day_of};

use super::*;

const HOUR: u64 = 3_600_000;
const DAY_MILLIS: u64 = 24 * HOUR;

fn plan(task: &TaskId, goal: bool, part_of: Option<&TaskId>, after: &[&TaskId]) -> TaskEntry {
    let plan = TaskAct::Plan {
        task: task.clone(),
        goal,
        part_of: part_of.cloned(),
        after: (!after.is_empty()).then(|| after.iter().map(|one| (*one).clone()).collect()),
        asks: Vec::new(),
        note: String::new(),
    };
    act(Some(TaskState::ToDo), plan)
}

fn priority(task: &TaskId, priority: Priority) -> TaskEntry {
    let task = task.clone();
    act(Some(TaskState::ToDo), TaskAct::Priority { task, priority })
}

fn time(task: &TaskId, due: Option<u64>, expect: Option<u64>) -> TaskEntry {
    let task = task.clone();
    act(Some(TaskState::ToDo), TaskAct::Time { task, due, expect })
}

/// A scale of numbers: 1, 2, 4 and 8.
fn with_sizes() -> Fake {
    let fake = plane();
    let point = |(key, value): (u32, u32)| json!({"id": id(60 + key), "key": key, "value": value.to_string(), "description": ""});
    fake.world.lock().unwrap().points = [(0, 1), (1, 2), (2, 4), (3, 8)].map(point).to_vec();
    fake
}

fn carried(desk: &mut Desk, acts: &[(EntryId, TaskEntry)]) {
    for done in work(desk, &mut orders(acts)) {
        assert_eq!(done.refused, None, "{done:?}");
    }
}

fn shown(desk: &Desk, title: &str) -> TaskInfo {
    let mut all = desk.tasks().into_iter().map(|task| task.info);
    all.find(|one| one.title == title).unwrap()
}

/// The work item with this title, as Plane has it.
fn item(fake: &Fake, title: &str) -> Value {
    let world = fake.world.lock().unwrap();
    let mut items = world.items.iter();
    items.find(|one| one["name"] == title).unwrap().clone()
}

/// The last day by UTC, and how many days from now it is.
fn day(from_now: u64) -> u64 {
    day_end(&day_of(crate::hub::now() + from_now * DAY_MILLIS)).unwrap()
}

#[test]
fn a_new_task_has_all_its_fields_with_one_request() {
    let fake = with_sizes();
    let mut desk = ready(&fake);
    fake.seen();
    let task = TaskId::New(entry(1));
    carried(
        &mut desk,
        &[
            (entry(1), new_task("One can log in")),
            (entry(2), time(&task, Some(day(3)), Some(3 * HOUR))),
            (entry(3), priority(&task, Priority::High)),
        ],
    );
    let found = item(&fake, "One can log in");
    assert_eq!(found["priority"], "high");
    assert_eq!(found["target_date"], day_of(day(3)).as_str());
    assert_eq!(found["estimate_point"], json!(id(62)), "3 hours are 4");
    let seen = fake.seen();
    let writes = seen.iter().filter(|one| one.method != "GET").count();
    assert_eq!(writes, 1, "{seen:?}");
    let place = shown(&desk, "One can log in").place;
    assert_eq!(place.priority, Priority::High);
    assert_eq!(place.time.due, Some(day(3)));
    assert!(place.time.estimate.unwrap().fits(3 * HOUR));
}

#[test]
fn a_change_writes_only_what_is_different() {
    let fake = with_sizes();
    let mut desk = ready(&fake);
    let task = TaskId::New(entry(1));
    carried(&mut desk, &[(entry(1), new_task("One can log in"))]);
    fake.seen();
    carried(
        &mut desk,
        &[
            (entry(2), priority(&task, Priority::Urgent)),
            (entry(3), priority(&task, Priority::Urgent)),
            (entry(4), time(&task, Some(day(1)), Some(8 * HOUR))),
            (entry(5), time(&task, Some(day(1)), Some(7 * HOUR))),
        ],
    );
    let seen = fake.seen();
    assert_eq!(seen.iter().filter(|one| one.method == "PATCH").count(), 2);
    carried(
        &mut desk,
        &[
            (entry(6), priority(&task, Priority::None)),
            (entry(7), time(&task, Some(0), Some(0))),
        ],
    );
    let found = item(&fake, "One can log in");
    assert_eq!(found["priority"], "none");
    assert!(found["target_date"].is_null() && found["estimate_point"].is_null());
}

#[test]
fn the_work_begins_on_a_day_that_plane_takes() {
    let fake = plane();
    let mut desk = ready(&fake);
    let titles = ["No day", "It is late", "It should begin later"];
    for (number, title) in (1..).zip(titles) {
        let task = TaskId::New(entry(number * 10));
        carried(&mut desk, &[(entry(number * 10), new_task(title))]);
        let made = item(&fake, title)["id"].as_str().unwrap().parse().unwrap();
        let mut world = fake.world.lock().unwrap();
        match title {
            "It is late" => world.edit(made, "target_date", json!("2026-01-05")),
            "It should begin later" => {
                let later = day_of(day(9));
                world.edit(made, "start_date", json!(later));
            }
            _ => {}
        }
        drop(world);
        let mut again = orders(&[]);
        again.at_once = true;
        work(&mut desk, &mut again);
        carried(&mut desk, &[(entry(number * 10 + 1), begin(&task))]);
    }
    let today = day_of(day(0));
    assert_eq!(item(&fake, "No day")["start_date"], today.as_str());
    // A start after the due date would be refused, and the work would not show.
    assert!(item(&fake, "It is late")["start_date"].is_null());
    assert_eq!(
        item(&fake, "It should begin later")["start_date"],
        today.as_str()
    );
}

/// What the Human set in Plane comes back, and nobody writes over it.
#[test]
fn what_the_human_sets_in_plane_is_read() {
    let fake = with_sizes();
    let made = {
        let mut world = fake.world.lock().unwrap();
        let made = world.add("One can log in");
        world.edit(made, "priority", json!("urgent"));
        world.edit(made, "start_date", json!("2027-01-02"));
        world.edit(made, "target_date", json!("2027-01-09"));
        world.edit(made, "estimate_point", json!(id(63)));
        made
    };
    let mut desk = ready(&fake);
    fake.seen();
    let place = shown(&desk, "One can log in").place;
    assert_eq!(place.priority, Priority::Urgent);
    assert_eq!(place.time.start, day_end("2027-01-02"));
    assert_eq!(place.time.due, day_end("2027-01-09"));
    assert_eq!(place.time.estimate.unwrap().expect, 8 * HOUR);
    work(&mut desk, &mut orders(&[]));
    assert!(fake.seen().iter().all(|one| one.method == "GET"));
    // A point that nobody knows is no reason to lose the task.
    let mut world = fake.world.lock().unwrap();
    world.edit(made, "estimate_point", json!(id(99)));
    world.edit(made, "priority", json!("none"));
    drop(world);
    let mut again = orders(&[]);
    again.at_once = true;
    work(&mut desk, &mut again);
    let place = shown(&desk, "One can log in").place;
    assert_eq!(
        (place.priority, place.time.estimate),
        (Priority::None, None)
    );
}

fn goal_and_task() -> Vec<(EntryId, TaskEntry)> {
    let (goal, task) = (TaskId::New(entry(1)), TaskId::New(entry(3)));
    vec![
        (entry(1), new_task("People can buy a book")),
        (entry(2), plan(&goal, true, None, &[])),
        (entry(3), new_task("One can log in")),
        (entry(4), plan(&task, false, Some(&goal), &[])),
    ]
}

#[test]
fn a_goal_has_a_module_that_ends_with_it() {
    let fake = plane();
    is_today(&fake);
    let mut desk = ready(&fake);
    carried(&mut desk, &goal_and_task());
    let status = |wanted: &str| {
        let world = fake.world.lock().unwrap();
        assert_eq!(world.modules.len(), 1, "{:?}", world.modules);
        assert_eq!(world.modules[0]["name"], "People can buy a book");
        assert_eq!(world.modules[0]["status"], wanted);
        assert_eq!(world.in_modules.len(), 2, "the goal and its task");
    };
    status("planned");
    let goal = TaskId::New(entry(1));
    let to = |state| {
        let task = goal.clone();
        act(None, TaskAct::Follow { task, to: state })
    };
    carried(&mut desk, &[(entry(5), to(TaskState::InWork))]);
    status("in-progress");
    carried(&mut desk, &[(entry(6), to(TaskState::Review))]);
    // The Human has the last word about it.
    let accept = TaskAct::Accept { task: goal.clone() };
    carried(&mut desk, &[(entry(7), act(None, accept))]);
    status("completed");
    // Another machine finds all of it, and does nothing twice.
    fake.seen();
    ready(&fake);
    status("completed");
    assert!(fake.seen().iter().all(|one| one.method == "GET"));
}

/// What the Human takes out or puts elsewhere stays so.
#[test]
fn nobody_moves_what_the_human_put_into_another_module() {
    let fake = plane();
    let mut desk = ready(&fake);
    carried(&mut desk, &goal_and_task());
    let task = item(&fake, "One can log in")["id"].clone();
    let mut world = fake.world.lock().unwrap();
    world.in_modules.retain(|(_, item)| *item != task);
    drop(world);
    let mut again = orders(&[]);
    again.at_once = true;
    work(&mut desk, &mut again);
    let world = fake.world.lock().unwrap();
    assert!(world.in_modules.iter().all(|(_, item)| *item != task));
}

#[test]
fn a_project_without_modules_and_sizes_loses_nothing_else() {
    let fake = plane();
    fake.world.lock().unwrap().has_modules = false;
    let mut desk = ready(&fake);
    let mut acts = goal_and_task();
    let task = TaskId::New(entry(3));
    acts.push((entry(5), time(&task, Some(day(1)), Some(HOUR))));
    carried(&mut desk, &acts);
    let seen = fake.seen();
    let is_off = |path: &str| path.contains("/modules/") || path.contains("/estimates/");
    assert!(!seen.iter().any(|one| is_off(&one.path)), "{seen:?}");
    let found = item(&fake, "One can log in");
    assert_eq!(found["target_date"], day_of(day(1)).as_str());
    let lacks: Vec<_> = desk
        .shelves
        .values()
        .map(|one| one.lack(&given()))
        .collect();
    let off = &lacks[0].as_ref().unwrap().off;
    assert_eq!(off, &[PlanePart::Module, PlanePart::Estimate]);
}

/// Somebody turned modules off a moment ago, or the account may not make one.
#[test]
fn a_module_that_plane_refuses_stops_nothing() {
    let fake = plane();
    let mut desk = ready(&fake);
    fake.world.lock().unwrap().has_modules = false;
    carried(&mut desk, &goal_and_task());
    fake.seen();
    work(&mut desk, &mut orders(&[]));
    let again = fake.seen().into_iter().filter(|one| one.method == "POST");
    assert_eq!(again.count(), 0, "it asks again much later");
}

#[test]
fn the_order_goes_to_plane_and_comes_back() {
    let fake = plane();
    let mut desk = ready(&fake);
    desk.timing.order = Duration::ZERO;
    let (first, second) = (TaskId::New(entry(1)), TaskId::New(entry(2)));
    let acts = [
        (entry(1), new_task("One can log in")),
        (entry(2), new_task("One can log out")),
        (entry(3), plan(&second, false, None, &[&first])),
        (entry(4), plan(&second, false, None, &[&first])),
    ];
    carried(&mut desk, &acts);
    let of_title = |title: &str| {
        let id = item(&fake, title)["id"].as_str().unwrap().to_owned();
        id.parse::<murmur_plane::Id>().unwrap()
    };
    let (one, two) = (of_title("One can log in"), of_title("One can log out"));
    let pair = (two.to_string(), "blocked_by".into(), one.to_string());
    assert_eq!(fake.world.lock().unwrap().relations, [pair]);
    let news = std::mem::take(&mut desk.orderly.news);
    assert!(news.iter().all(|news| news.gone.is_empty()), "{news:?}");
    // The Human turns it around, from the side of the other task.
    let mut world = fake.world.lock().unwrap();
    world.relations = vec![(one.to_string(), "blocked_by".into(), two.to_string())];
    world.edit(one, "name", json!("One can log in now"));
    drop(world);
    let mut again = orders(&[]);
    again.at_once = true;
    work(&mut desk, &mut again);
    let news = std::mem::take(&mut desk.orderly.news);
    let about = |id| news.iter().rfind(|news| news.task == of(id)).unwrap();
    assert_eq!(about(one).first, [of(two)]);
    assert!(about(two).first.is_empty());
    assert_eq!(about(two).gone, [of(one)]);
}

/// Each question about the order is one request, so there is a pause between two.
#[test]
fn the_order_of_many_tasks_is_asked_slowly() {
    let fake = plane();
    for number in 0..20 {
        let title = format!("Task number {number}");
        fake.world.lock().unwrap().add(&title);
    }
    let mut desk = ready(&fake);
    let asked = |fake: &Fake| {
        let seen = fake.seen().into_iter();
        seen.filter(|one| one.path.contains("/relations/")).count()
    };
    assert_eq!(asked(&fake), 0);
    desk.timing.order = Duration::from_millis(1);
    std::thread::sleep(Duration::from_millis(5));
    desk.step(&orders(&[])).unwrap();
    assert_eq!(asked(&fake), 1);
}
