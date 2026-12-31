//! Tasks: who may do what, and what everybody sees of it.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{shop::*, *};
use murmur_engine::Telling;
use murmur_proto::{
    Author, Delivery, Event, Finisher, Mark, Packed, Refused, Sender, TaskAct, TaskId, TaskPart,
    TaskState, WorkRole,
};

const HUMAN: Author = Author::Human;

#[test]
fn a_task_goes_from_the_lead_to_a_worker_a_reviewer_and_done() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    for engine in [&*a, &*b] {
        let now = only(engine);
        assert_eq!(now.info.state, TaskState::InWork);
        assert_eq!(now.info.worker.unwrap().to_string(), "two@beta");
        assert!(!now.info.sent);
        assert_eq!(engine.task_id(&now.info.key), Some(task.clone()));
    }
    act(b, by("two"), finish(&task));
    sync(a, b);
    let review = TaskAct::Review {
        task: task.clone(),
        by: agent(2, "eye"),
    };
    act(a, by("one"), review);
    sync(a, b);
    act(b, by("eye"), give_back(&task));
    assert_eq!(only(b).info.state, TaskState::InWork);
    act(b, by("two"), finish(&task));
    act(b, by("eye"), proof(&task, &[TRIED]));
    sync(a, b);
    let done = only(a);
    assert_eq!(done, only(b));
    assert_eq!((done.info.state, done.rounds), (TaskState::Done, 1));
    assert_eq!(done.result, "Cards work.\n\nChecked: Paid with one.");
    assert_eq!(a.unsent().len(), 9);
    assert_eq!(done.proof.points[0].tried, TRIED);
}

#[test]
fn only_the_lead_and_the_human_make_and_give_tasks() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let refusal = refused(b, by("two"), new("Something of my own"));
    assert!(
        matches!(refusal, Refused::TaskNotAllowed { .. }),
        "{refusal:?}"
    );
    let task = TaskId::New(act(b, HUMAN, new("Customers can pay by card")));
    let refusal = refused(b, by("eye"), give(&task, agent(2, "eye")));
    let state = TaskState::ToDo;
    let who = &[TaskPart::Human, TaskPart::Lead];
    assert_eq!(refusal, Refused::TaskNotAllowed { state, who });
    // Another machine that says so all the same is not believed.
    let sequence = b.versions().seen(b.id()) + 1;
    let forged = Packed::new(&entry(by("two"), give(&task, agent(2, "two")))).unwrap();
    sync(a, b);
    let forged = forge(2, sequence, 5_000, &Event::Task(forged));
    a.receive(vec![forged], 5_000).unwrap();
    assert_eq!(only(a).info.worker, None);
}

#[test]
fn only_agents_with_that_project_and_that_role_get_tasks() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let task = TaskId::New(act(a, by("one"), new("Customers can pay by card")));
    change(a, works(agent(2, "two"), false));
    let refusal = refused(a, by("one"), give(&task, agent(2, "two")));
    assert!(matches!(&refusal, Refused::TaskWrongAgent { why, .. } if why.contains("project")));
    change(a, works(agent(2, "two"), true));
    roles(a, agent(2, "two"), &[WorkRole::Reviewer]);
    // Not even the Human, who can change the role first.
    let refusal = refused(a, HUMAN, give(&task, agent(2, "two")));
    assert!(matches!(&refusal, Refused::TaskWrongAgent { why, .. } if why.contains("worker")));
    change(a, tasks(false));
    assert_eq!(refused(a, HUMAN, new("Another thing")), Refused::TasksOff);
    let refusal = refused(a, HUMAN, give(&task, agent(2, "two")));
    assert_eq!(refusal, Refused::TasksOff);
}

#[test]
fn nobody_finishes_their_own_work_even_under_another_name() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    act(b, by("two"), finish(&task));
    sync(a, b);
    let review = |name: &str| TaskAct::Review {
        task: task.clone(),
        by: agent(2, name),
    };
    assert_eq!(refused(a, by("one"), review("two")), Refused::TaskOwnWork);
    // It leaves and comes back as somebody else, with the role of a reviewer.
    b.disable_agent("sb", 1_000).unwrap();
    b.disable_agent("sc", 1_000).unwrap();
    let name = Some("eye".parse().unwrap());
    b.enable_agent("sb", name, None, "/b".as_ref(), 1_000)
        .unwrap();
    sync(a, b);
    change(a, works(agent(2, "eye"), true));
    roles(a, agent(2, "eye"), &[WorkRole::Reviewer]);
    act(a, by("one"), review("eye"));
    sync(a, b);
    let accept = TaskAct::Accept { task: task.clone() };
    assert_eq!(refused(b, by("eye"), accept), Refused::TaskOwnWork);
    assert_eq!(
        refused(b, by("eye"), give_back(&task)),
        Refused::TaskOwnWork
    );
}

#[test]
fn the_fourth_round_and_a_setting_of_the_room_need_the_human() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    let review = TaskAct::Review {
        task: task.clone(),
        by: agent(2, "eye"),
    };
    act(a, by("one"), review);
    sync(a, b);
    let accept = TaskAct::Accept { task: task.clone() };
    let only_human = Refused::TaskNotAllowed {
        state: TaskState::Review,
        who: &[TaskPart::Human],
    };
    act(b, by("two"), finish(&task));
    change(b, finisher(Finisher::Human));
    assert_eq!(refused(b, by("eye"), accept.clone()), only_human);
    change(b, finisher(Finisher::Reviewer));
    for _ in 0..3 {
        act(b, by("eye"), give_back(&task));
        act(b, by("two"), finish(&task));
    }
    assert_eq!(refused(b, by("eye"), accept.clone()), only_human);
    act(b, HUMAN, accept);
    assert_eq!(only(b).info.state, TaskState::Done);
}

#[test]
fn a_task_of_somebody_else_waits_for_the_human_and_their_own_does_not() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let tasks = vec![
        item(1, TaskState::ToDo, "Sam"),
        item(2, TaskState::ToDo, "Kim"),
    ];
    a.set_plane(Some(listed(tasks, vec![], 1_000)));
    let marks: Vec<_> = a.tasks().into_iter().map(|t| t.info.marks).collect();
    assert_eq!(marks, [vec![], vec![Mark::Foreign]]);
    act(a, by("one"), give(&in_plane(1), agent(2, "two")));
    let refusal = refused(a, by("one"), give(&in_plane(2), agent(2, "two")));
    let who = &[TaskPart::Human];
    let state = TaskState::ToDo;
    assert_eq!(refusal, Refused::TaskNotAllowed { state, who });
    // A room can leave that to its lead.
    change(a, lead_begins(true));
    assert!(a.tasks().iter().all(|task| task.info.marks.is_empty()));
    change(a, lead_begins(false));
    act(
        a,
        HUMAN,
        TaskAct::Allow {
            task: in_plane(2),
            text: None,
        },
    );
    act(a, by("one"), give(&in_plane(2), agent(2, "two")));
}

#[test]
fn what_is_done_in_plane_counts_and_what_was_not_there_yet_stays() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    let old_key = only(a).info.key;
    let unsent = a.unsent();
    assert_eq!(unsent.len(), 3);
    carry(a, unsent[0].0, Some(in_plane(7)), 1_100);
    assert!(a.unsent().iter().all(|(_, entry)| match &entry.act {
        TaskAct::Give { task, .. } | TaskAct::Begin { task } => *task == in_plane(7),
        _ => false,
    }));
    for (id, _) in &unsent[1..] {
        carry(a, *id, None, 1_100);
    }
    assert!(a.unsent().is_empty());
    let stand_in = only(a).info.key;
    // A list from before it was written changes nothing.
    let old = item(7, TaskState::ToDo, "murmur");
    let before = vec![unsent[0].0];
    a.set_plane(Some(listed(vec![old], before, 1_100)));
    assert_eq!(only(a).info.state, TaskState::InWork);
    assert_eq!(only(a).info.key, "SHOP-7");
    for key in ["shop-7", old_key.as_str(), stand_in.as_str()] {
        assert_eq!(a.task_id(key), Some(in_plane(7)), "{key}");
    }
    // The Human cancels it there.
    let cancelled = item(7, TaskState::Cancelled, "murmur");
    let list = listed(vec![cancelled], seen(a), 1_200);
    a.set_plane(Some(list.clone()));
    assert_eq!(only(a).info.state, TaskState::Cancelled);
    sync(a, b);
    b.set_plane(Some(list));
    assert_eq!(only(a), only(b));
    let refusal = refused(b, by("two"), finish(&task));
    assert!(
        matches!(refusal, Refused::TaskNotAllowed { .. }),
        "{refusal:?}"
    );
    // And deletes it.
    a.set_plane(Some(listed(vec![], seen(a), 1_300)));
    assert!(a.tasks().is_empty());
}

#[test]
fn a_list_that_is_ahead_of_its_entries_waits_for_them() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = act(a, by("one"), new("Customers can pay by card"));
    sync(a, b);
    carry(a, task, Some(in_plane(7)), 1_100);
    b.set_plane(Some(listed(vec![], vec![], 1_000)));
    let list = listed(vec![item(7, TaskState::ToDo, "murmur")], seen(a), 1_200);
    b.set_plane(Some(list));
    assert!(only(b).info.key != "SHOP-7");
    sync(a, b);
    assert_eq!(only(b).info.key, "SHOP-7");
}

#[test]
fn an_act_that_plane_refused_never_happened() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    let done = act(a, HUMAN, TaskAct::Accept { task });
    assert_eq!(only(a).info.state, TaskState::Done);
    let act = TaskAct::Carried {
        entry: done,
        task: None,
        refused: Some("changed".into()),
        key: None,
    };
    a.act_alone(Author::Somebody, act, vec![], 1_000).unwrap();
    assert_eq!(only(a).info.state, TaskState::InWork);
}

#[test]
fn a_state_that_is_no_longer_so_is_refused() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    let cancel = TaskAct::Cancel {
        task,
        why: "Not needed.".into(),
    };
    let result = a.act(HUMAN, cancel, Some(TaskState::ToDo), false, 1_000);
    assert!(result.unwrap_err().to_string().contains("In work"));
}

#[test]
fn nearly_the_same_title_and_too_many_tasks_are_refused() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    act(a, by("one"), new("Customers can pay by card"));
    let same = new("Customers can pay by card now");
    let key = only(a).info.key;
    assert_eq!(
        refused(a, by("one"), same.clone()),
        Refused::TaskAlike(vec![key])
    );
    a.act(by("one"), same, None, true, 1_000).unwrap();
    for number in 0..18 {
        act(a, by("one"), new(&format!("Item{number} works{number}")));
    }
    let more = new("Yet another thing");
    assert_eq!(
        refused(a, by("one"), more.clone()),
        Refused::TaskTooMany(20)
    );
    act(a, HUMAN, more);
}

#[test]
fn a_worker_has_one_task_in_work_and_gets_the_next_one_after_it() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    allow_all(b);
    let first = begun(a, b);
    let second = TaskId::New(act(a, by("one"), new("Another matter entirely")));
    let tell = Telling {
        from: Sender::Agent("one".parse().unwrap()),
        to: "two@beta".parse().unwrap(),
        text: "Do this".into(),
    };
    let given = give(&second, agent(2, "two"));
    a.act_telling(by("one"), given, None, false, vec![tell], 1_000)
        .unwrap();
    sync(a, b);
    let begin = TaskAct::Begin { task: second };
    assert!(matches!(refused(b, by("two"), begin), Refused::TaskBusy(_)));
    assert!(b.ready("sb", true).unwrap().is_empty());
    // It waits for long, and is not lost.
    while b.clean(1_000 + 40 * 24 * 60 * 60 * 1000).unwrap() {}
    act(b, by("two"), finish(&first));
    let ready = b.ready("sb", true).unwrap();
    assert_eq!(ready.len(), 1);
    b.delivered("sb", &[ready[0].id], 1_000).unwrap();
    let states: Vec<_> = b.tasks().iter().map(|t| t.info.state).collect();
    assert_eq!(states, [TaskState::InWork, TaskState::Review]);
}

#[test]
fn a_message_with_a_task_that_went_on_is_closed() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = TaskId::New(act(a, by("one"), new("Customers can pay by card")));
    let tell = Telling {
        from: Sender::Agent("one".parse().unwrap()),
        to: "two@beta".parse().unwrap(),
        text: "Do this".into(),
    };
    let given = give(&task, agent(2, "two"));
    a.act_telling(by("one"), given, None, false, vec![tell], 1_000)
        .unwrap();
    sync(a, b);
    // Beta asks its Human first.
    assert_eq!(only(b).info.marks, [Mark::NeedsYes]);
    let why = "Not needed.".into();
    act(a, HUMAN, TaskAct::Cancel { task, why });
    sync(a, b);
    assert_eq!(b.close_outdated(1_000).unwrap(), 1);
    let state = |item: &murmur_proto::Item| item.state;
    assert_eq!(state(&pages(b, 10)[0]), Some(Delivery::Expired));
    assert_eq!(b.close_outdated(1_000).unwrap(), 0);
}

#[test]
fn an_agent_with_a_new_name_keeps_its_task() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    b.rename_agent(&"two@beta".parse().unwrap(), "web".parse().ok(), 1_000)
        .unwrap();
    sync(a, b);
    assert_eq!(only(a).info.worker.unwrap().to_string(), "web@beta");
    assert_eq!(a.task_id(&only(a).info.key), Some(task));
}

#[test]
fn a_new_lead_is_told_of_the_open_tasks() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    let key = only(a).info.key;
    let text = a.handover(9_000).unwrap();
    assert!(
        text.contains(&format!("{key}, In work, given to two@beta")),
        "{text}"
    );
    assert!(text.contains("| Customers can pay by card"), "{text}");
    act(a, HUMAN, TaskAct::Accept { task });
    assert!(!a.handover(9_000).unwrap().contains(&key));
}

/// Plane lists open tasks only, and people go on naming those that are done.
#[test]
fn a_task_that_is_done_keeps_its_key() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    begun(a, b);
    let unsent = a.unsent();
    carry(a, unsent[0].0, Some(in_plane(7)), 1_100);
    for (id, _) in &unsent[1..] {
        carry(a, *id, None, 1_100);
    }
    let open = item(7, TaskState::InWork, "murmur");
    a.set_plane(Some(listed(vec![open], seen(a), 1_200)));
    let done = TaskAct::Cancel {
        task: in_plane(7),
        why: "Nobody needs it.".into(),
    };
    let done = act(a, Author::Human, done);
    carry(a, done, None, 1_300);
    a.set_plane(Some(listed(vec![], seen(a), 1_400)));
    assert_eq!(only(a).info.state, TaskState::Cancelled);
    assert_eq!(only(a).info.key, "SHOP-7");
    assert_eq!(a.task_id("SHOP-7"), Some(in_plane(7)));
}
