use super::*;

fn task(key: &str, state: TaskState, marks: Vec<Mark>) -> TaskInfo {
    TaskInfo {
        key: key.into(),
        title: "Customers can pay by card".into(),
        team: "shop".parse().unwrap(),
        state,
        marks,
        worker: None,
        reviewer: None,
        since: 0,
        sent: true,
        seen: String::new(),
    }
}

#[test]
fn what_needs_the_human_is_first() {
    let what = "the texts".to_owned();
    let tasks = [
        task("A", TaskState::ToDo, vec![]),
        task("B", TaskState::InWork, vec![Mark::Waits { what }]),
        task("C", TaskState::InWork, vec![Mark::Silent, Mark::AsksYou]),
        task("D", TaskState::Review, vec![]),
    ];
    let groups = by_group(&tasks);
    let order: Vec<_> = groups
        .iter()
        .flat_map(|(group, tasks)| tasks.iter().map(|task| (group.name(), task.key.as_str())))
        .collect();
    assert_eq!(
        order,
        [
            ("Needs you", "C"),
            ("Does not go on", "B"),
            ("Review", "D"),
            ("To do", "A")
        ]
    );
}

#[test]
fn a_mark_says_what_it_waits_for() {
    let what = "the texts".to_owned();
    let task = task("A", TaskState::InWork, vec![Mark::Waits { what }]);
    let mark = marked(&task).unwrap();
    assert_eq!(mark.word, "Waits: the texts");
    assert_eq!(mark.about, "Something else has to happen first. the texts");
}

/// The page and the window name everything the same.
#[test]
fn the_page_has_the_same_words() {
    let page = include_str!("../../../murmur-web/page/views/tasks.js");
    for kind in &MARKS {
        assert!(page.contains(kind.word), "{}", kind.word);
        assert!(page.contains(kind.about), "{}", kind.about);
    }
    for group in Group::ALL {
        assert!(page.contains(group.name()), "{}", group.name());
    }
}
