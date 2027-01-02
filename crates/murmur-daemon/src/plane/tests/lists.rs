//! What comes from Plane, and what of it is news.

use murmur_proto::{MAX_TASK_TEXT, MAX_TASKS, Mark, SharedTasks, Task};

use super::*;
use crate::plane::{
    news::{Happened, News, add, compare, fit, is_fine},
    publish::described,
};

fn look_again(desk: &mut Desk) {
    let mut all = orders(&[]);
    all.at_once = true;
    work(desk, &mut all);
}

fn key_number(task: &Task) -> u64 {
    let key = &task.info.key;
    key.rsplit('-').next().unwrap().parse().unwrap()
}

fn find(tasks: &[Task], item: murmur_plane::Id) -> &Task {
    let mut all = tasks.iter();
    all.find(|task| task.id == Some(of(item))).unwrap()
}

#[test]
fn a_task_shows_what_plane_says() {
    let fake = plane();
    let (own, foreign, unknown) = {
        let mut world = fake.world.lock().unwrap();
        let all = (world.add("Login"), world.add("Logout"), world.add("Log"));
        world.edit(
            all.0,
            "description_html",
            json!("<p>Why</p><script>x</script>"),
        );
        world.edit(all.0, "state", json!(id(24)));
        world.edit(all.0, "created_by", json!(id(11)));
        // The same name as the Human, and another account.
        world
            .members
            .push(json!({"id": id(12), "first_name": "", "last_name": "",
            "display_name": "Ann", "email": "", "role": 15, "is_active": true, "is_bot": false}));
        world.edit(all.1, "created_by", json!(id(12)));
        // With murmur's own key, but not by murmur.
        world.edit(all.2, "created_by", json!(id(10)));
        world.in_module.push(all.0.to_string());
        all
    };
    let desk = ready(&fake);
    let tasks = desk.tasks();
    let task = find(&tasks, own);
    assert!(task.info.key.starts_with("SHOP-"));
    assert_eq!(task.info.state, TaskState::Review);
    assert_eq!(task.info.project, "SHOP");
    assert!(task.info.marks.is_empty());
    assert_eq!(task.text, "Why");
    assert_eq!(task.module.as_deref(), Some("M"));
    let url = task.url.as_deref().unwrap();
    assert_eq!(
        url,
        format!(
            "{}/team/projects/{}/issues/{own}",
            fake.address,
            id(PROJECT)
        )
    );
    assert_eq!(find(&tasks, foreign).info.marks, [Mark::Foreign]);
    assert_eq!(find(&tasks, unknown).info.marks, [Mark::Foreign]);
}

#[test]
fn what_people_do_in_plane_is_news_and_what_murmur_does_is_not() {
    let fake = plane();
    is_today(&fake);
    let item = fake.world.lock().unwrap().add("Login");
    let mut desk = ready(&fake);
    let before = desk.tasks();
    work(&mut desk, &mut orders(&[(entry(1), begin(&of(item)))]));
    let mut known = before.clone();
    known.retain(|task| task.id != Some(of(item)));
    known.extend(std::mem::take(&mut desk.own).into_values());
    look_again(&mut desk);
    assert_eq!(compare(&known, &desk.tasks()), []);

    let before = desk.tasks();
    let new = {
        let mut world = fake.world.lock().unwrap();
        world.edit(item, "state", json!(id(25)));
        world.edit(item, "name", json!("Log in"));
        world.add("Logout")
    };
    look_again(&mut desk);
    let news = compare(&before, &desk.tasks());
    let of_item = |item| {
        let mut all = news.iter();
        all.find(|one| one.task == of(item))
            .map(|one| one.what.clone())
    };
    let moved = Happened::Moved {
        from: TaskState::InWork,
        to: TaskState::Cancelled,
    };
    assert_eq!(of_item(item), Some(vec![moved, Happened::Text]));
    assert_eq!(of_item(new), Some(vec![Happened::New]));
}

/// So that the Human can see and open them again. A project can have thousands.
#[test]
fn tasks_that_ended_stay_for_a_while_and_not_all_of_them() {
    let fake = plane();
    is_today(&fake);
    let (old, kept) = {
        let mut world = fake.world.lock().unwrap();
        let old = world.add_at("Long ago", "2020-01-01T00:00:00.000000Z");
        world.item(old)["state"] = json!(id(21));
        // Nobody ever did anything to it with murmur.
        let kept = world.add("Logout");
        world.edit(kept, "state", json!(id(21)));
        (old, kept)
    };
    let mut desk = ready(&fake);
    let has = |desk: &Desk, item| desk.tasks().iter().any(|task| task.id == Some(of(item)));
    assert!(has(&desk, kept) && !has(&desk, old));
    let open = {
        let mut world = fake.world.lock().unwrap();
        for number in 0..120 {
            let item = world.add(&format!("Task {number}"));
            world.edit(item, "state", json!(id(25)));
        }
        world.add("Login")
    };
    look_again(&mut desk);
    assert_eq!(desk.tasks().len(), 101);
    assert!(has(&desk, open) && !has(&desk, kept), "the newest stay");
    // The whole list, as after a start.
    assert_eq!(ready(&fake).tasks().len(), 101);
}

/// Neither moves the time of a work item in Plane.
#[test]
fn the_full_look_finds_modules_and_deleted_labels() {
    let fake = plane();
    let item = fake.world.lock().unwrap().add("Login");
    lacks_nothing(&fake);
    let mut desk = ready(&fake);
    fake.world.lock().unwrap().in_module.push(item.to_string());
    look_again(&mut desk);
    assert_eq!(find(&desk.tasks(), item).module, None);
    for shelf in desk.shelves.values_mut() {
        shelf.full = None;
    }
    look_again(&mut desk);
    assert_eq!(find(&desk.tasks(), item).module.as_deref(), Some("M"));
}

#[test]
fn hundreds_of_tasks_fit_into_one_message() {
    let fake = plane();
    let long = "ș\"\\\n".repeat(4000);
    {
        let mut world = fake.world.lock().unwrap();
        for number in 0..MAX_TASKS + 20 {
            let item = world.add(&format!("Task {number}"));
            world.item(item)["description_html"] = json!(format!("<p>{long}</p>"));
        }
        let begun = world.items[3]["id"].as_str().unwrap().parse().unwrap();
        world.edit(begun, "state", json!(id(23)));
    }
    let desk = ready(&fake);
    let tasks = desk.tasks();
    assert_eq!(tasks.len(), MAX_TASKS + 20);
    assert!(tasks.iter().all(|task| task.text.len() <= MAX_TASK_TEXT));
    let mut list = SharedTasks {
        plane: described(&key(&fake), None),
        tasks,
        seen: Vec::new(),
        lacks: vec![],
    };
    let text = fit(&mut list).unwrap();
    assert!(text.len() < murmur_net::MAX_FRAME);
    assert!(is_fine(&list) && list.tasks.len() == MAX_TASKS);
    // What is in work comes first, so it is never the one that is left out.
    assert_eq!(list.tasks[0].info.state, TaskState::InWork);
    assert!(!list.tasks[0].text.is_empty());
    // Shorter texts are no news.
    let is_text = |one: &News| one.what.contains(&Happened::Text);
    let news = compare(&desk.tasks(), &list.tasks);
    assert!(!news.iter().any(is_text), "{news:?}");
    // One leaves the list and another one moves up, which is no news of that one.
    let before = list.tasks.clone();
    let is_listed = |task: &&Task| before.iter().any(|one| one.id == task.id);
    let all = desk.tasks();
    let out = all.iter().filter(|task| !is_listed(task));
    let highest = before.iter().map(key_number).max().unwrap();
    let older = out.clone().find(|task| key_number(task) < highest);
    let mut after = before[..MAX_TASKS - 2].to_vec();
    after.push(older.expect("none was left out").clone());
    let mut new = before[0].clone();
    new.id = Some(of(id(9999)));
    new.info.key = "SHOP-99999".into();
    after.push(new);
    let new: Vec<_> = compare(&before, &after)
        .into_iter()
        .filter(|one| one.what == [Happened::New])
        .map(|one| one.key)
        .collect();
    assert_eq!(new, ["SHOP-99999"]);
}

#[test]
fn news_of_one_task_are_told_together() {
    let news = |what: &[Happened]| News {
        task: of(id(1)),
        key: "SHOP-1".into(),
        what: what.to_vec(),
    };
    let moved = |from, to| Happened::Moved { from, to };
    let mut all = Vec::new();
    use TaskState::{Done, InWork, ToDo};
    add(&mut all, vec![news(&[moved(ToDo, InWork), Happened::Text])]);
    add(&mut all, vec![news(&[moved(InWork, Done), Happened::Text])]);
    assert_eq!(all, [news(&[Happened::Text, moved(ToDo, Done)])]);
    // It is back where it was.
    let mut all = Vec::new();
    add(&mut all, vec![news(&[moved(ToDo, InWork)])]);
    add(&mut all, vec![news(&[moved(InWork, ToDo)])]);
    assert_eq!(all, []);
}

#[test]
fn a_project_that_was_just_connected_is_no_news() {
    let fake = plane();
    for number in 0..30 {
        fake.world.lock().unwrap().add(&format!("Task {number}"));
    }
    let tasks = ready(&fake).tasks();
    assert_eq!(compare(&[], &tasks), []);
    assert_eq!(compare(&tasks[..5], &tasks).len(), 25);
    assert_eq!(compare(&tasks, &tasks[..5]).len(), 25, "they are gone");
}
