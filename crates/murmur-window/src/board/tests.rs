use murmur_proto::Mark;

use super::{marks::MARKS, *};

fn task(key: &str, state: TaskState, marks: Vec<Mark>) -> TaskInfo {
    TaskInfo {
        key: key.into(),
        title: "Customers can pay by card".into(),
        project: "SHOP".into(),
        state,
        marks,
        worker: None,
        reviewer: None,
        since: 0,
        sent: true,
        seen: String::new(),
        place: Default::default(),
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

/// To put away the one says nothing about the other.
#[test]
fn no_mark_hides_another_that_needs_the_human() {
    let refused = |yours| Mark::Refused {
        what: "It could not be cancelled in Plane.".into(),
        by: None,
        yours,
        unmade: false,
    };
    let words = |marks| {
        let task = task("A", TaskState::ToDo, marks);
        let all = crate::board::marks(&task).into_iter().map(|mark| mark.word);
        (all.collect::<Vec<_>>(), refusal(&task))
    };
    let (all, card) = words(vec![Mark::Foreign, Mark::Rewritten, refused(true)]);
    assert_eq!(all, ["Refused by Plane", "Changed after your yes"]);
    assert_eq!(
        card,
        "It could not be cancelled in Plane. Try it again, or put this away. It also needs \
         you: Changed after your yes."
    );
    // What an agent can do something about is no reason to call the Human.
    let (all, _) = words(vec![Mark::Silent, Mark::AgentAway, refused(false)]);
    assert_eq!(all, ["No news"]);
}
