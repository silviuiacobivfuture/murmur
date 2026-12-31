//! How a goal and its tasks look in Plane.

use super::*;

#[test]
fn a_goal_has_a_label_and_its_tasks_are_below_it() {
    let fake = plane();
    let mut desk = ready(&fake);
    let (goal, task) = (TaskId::New(entry(1)), TaskId::New(entry(3)));
    let plan = |task: &TaskId, goal: bool, part_of: Option<&TaskId>, note: &str| {
        let act_plan = TaskAct::Plan {
            task: task.clone(),
            goal,
            part_of: part_of.cloned(),
            after: None,
            asks: Vec::new(),
            note: note.into(),
        };
        act(Some(TaskState::ToDo), act_plan)
    };
    let acts = [
        (entry(1), new_task("One can buy a book")),
        (entry(2), plan(&goal, true, None, "")),
        (entry(3), new_task("One can log in")),
        (
            entry(4),
            plan(&task, false, Some(&goal), "This comes after SHOP-1."),
        ),
        (entry(5), give(&task, "api")),
    ];
    let done = work(&mut desk, &mut orders(&acts));
    assert!(done.iter().all(|one| one.refused.is_none()), "{done:?}");
    let tasks = desk.tasks();
    let shown = |title: &str| {
        let mut found = tasks.iter().filter(|task| task.info.title == title);
        found.next().unwrap().info.clone()
    };
    let (goal, task) = (shown("One can buy a book"), shown("One can log in"));
    assert!(goal.place.goal && !task.place.goal);
    assert_eq!(task.place.part_of, Some(goal.key));
    let world = fake.world.lock().unwrap();
    assert_eq!(world.comments.len(), 1);
}
