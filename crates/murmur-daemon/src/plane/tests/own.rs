//! What murmur writes while it reads, and what people change just before.

use murmur_plane::PlaneError;
use murmur_proto::{Failure, TaskInfo, TaskState};

use super::*;

/// As the asker does once the log has that an act was carried out.
fn told(sequence: u64) -> EntryId {
    entry(sequence)
}

fn info(desk: &Desk, item: murmur_plane::Id) -> TaskInfo {
    let mut tasks = desk.tasks().into_iter();
    tasks
        .find(|task| task.id == Some(of(item)))
        .expect("it is not in the list")
        .info
}

/// A large project is read in parts, and murmur goes on writing in between.
#[test]
fn what_murmur_writes_while_a_project_is_read_is_in_the_list_after_it() {
    let fake = plane();
    let items: Vec<_> = {
        let mut world = fake.world.lock().unwrap();
        (0..600)
            .map(|number| world.add(&format!("Task {number}")))
            .collect()
    };
    let seen = |sequence| vec![entry(sequence)];
    let mut desk = desk(&fake);
    let mut first = orders(&[]);
    first.seen = seen(1);
    work(&mut desk, &mut first);
    // The hour is over, and the whole list is due again.
    let usual = std::mem::replace(&mut desk.timing.full, Duration::ZERO);
    let mut read = orders(&[]);
    read.seen = seen(1);
    desk.step(&read).unwrap();
    desk.timing.full = usual;
    let is_reading = |desk: &Desk| desk.shelves[&id(PROJECT)].reading.is_some();
    assert!(is_reading(&desk), "it was read at once");
    // One that was read already, and one that comes later.
    let ends = [items[0], items[599]];
    for (number, item) in ends.into_iter().enumerate() {
        let sequence = 2 + number as u64;
        let mut write = orders(&[(entry(sequence), begin(&of(item)))]);
        write.seen = seen(1);
        let done = desk.step(&write).unwrap().done.unwrap();
        assert_eq!(done.refused, None);
        desk.has_written(told(10 + sequence));
    }
    assert!(is_reading(&desk));
    work(&mut desk, &mut read);
    assert!(!is_reading(&desk));
    for item in ends {
        assert_eq!(info(&desk, item).state, TaskState::InWork, "it went back");
    }
    // Else what murmur did looks as if somebody had done it in Plane.
    assert_eq!(desk.seen(), [told(13)]);
}

/// The act reads the task again. What it finds is told at once, with the next list.
#[test]
fn a_change_since_the_last_look_is_seen_when_murmur_writes() {
    let fake = plane();
    let (renamed, moved) = {
        let mut world = fake.world.lock().unwrap();
        (world.add("Login"), world.add("Logout"))
    };
    let mut desk = ready(&fake);
    {
        let mut world = fake.world.lock().unwrap();
        world.edit(renamed, "name", json!("Log in with a card"));
        world.edit(moved, "state", json!(id(25)));
    }
    let done = work(
        &mut desk,
        &mut orders(&[
            (entry(1), begin(&of(renamed))),
            (entry(2), begin(&of(moved))),
        ]),
    );
    desk.has_written(told(9));
    assert_eq!(done[0].refused, None);
    let why = done[1].refused.as_deref().unwrap();
    assert!(why.contains("Cancelled"), "{why}");
    assert_eq!(info(&desk, renamed).title, "Log in with a card");
    assert_eq!(info(&desk, renamed).state, TaskState::InWork);
    assert!(is_state(&fake, moved, 25), "murmur wrote over it");
}

/// Whoever connects Plane waits that long, and goes on by itself.
#[test]
fn a_failure_says_how_long_to_wait() {
    for seconds in [1, 42] {
        let failure = Failure::from(&PlaneError::RateLimit { seconds });
        assert_eq!(failure.wait(), Some(seconds), "{failure}");
    }
    assert_eq!(Failure::from(&PlaneError::WrongKey).wait(), None);
}

/// From an agent that left for good murmur takes a task in two steps, and gives the same
/// reason for both. If the agent leaves again later, that is news.
#[test]
fn murmur_says_once_why_it_takes_a_task_from_an_agent() {
    let fake = plane();
    let mut desk = ready(&fake);
    let task = TaskId::New(entry(1));
    let stop = |saw| TaskEntry {
        murmur: true,
        ..act(
            Some(saw),
            TaskAct::Stop {
                task: task.clone(),
                why: "api left".into(),
            },
        )
    };
    let acts = [
        new_task("One can log in"),
        give(&task, "api"),
        begin(&task),
        stop(TaskState::InWork),
        stop(TaskState::ToDo),
        give(&task, "api"),
        begin(&task),
        stop(TaskState::InWork),
    ];
    let acts: Vec<_> = (1..).map(entry).zip(acts).collect();
    for one in work(&mut desk, &mut orders(&acts)) {
        assert_eq!(one.refused, None, "{one:?}");
    }
    assert_eq!(fake.world.lock().unwrap().comments.len(), 2);
}
