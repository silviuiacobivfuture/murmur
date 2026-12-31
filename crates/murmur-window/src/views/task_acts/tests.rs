use super::*;

fn task(state: TaskState, marks: Vec<Mark>) -> TaskInfo {
    TaskInfo {
        key: "SHOP-1".into(),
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
fn only_what_is_possible_is_offered() {
    let foreign = acts_of(&task(TaskState::ToDo, vec![Mark::Foreign]));
    assert_eq!(foreign[..2], [Act::Allow, Act::Cancel]);
    assert!(!foreign.contains(&Act::Give));
    let to_do = acts_of(&task(TaskState::ToDo, vec![]));
    assert_eq!(to_do[..2], [Act::Give, Act::Accept]);
    assert!(!to_do.contains(&Act::Allow) && !to_do.contains(&Act::Stop));
    assert_eq!(acts_of(&task(TaskState::Done, vec![])), [Act::ToDo]);
    assert_eq!(Act::ToDo.word(TaskState::Done), "Open again");
}

#[test]
fn risky_work_is_allowed_first_and_a_goal_is_only_stopped_or_finished() {
    let mut risky = task(TaskState::ToDo, vec![]);
    risky.place.asks_first = true;
    assert_eq!(acts_of(&risky)[..2], [Act::Allow, Act::Cancel]);
    assert!(!acts_of(&risky).contains(&Act::Give));
    let mut goal = task(TaskState::InWork, vec![]);
    goal.place.goal = true;
    assert_eq!(acts_of(&goal)[0], Act::Cancel);
    assert!(!acts_of(&goal).contains(&Act::Give));
    goal.marks = vec![Mark::NeedsFinish];
    assert_eq!(acts_of(&goal)[..2], [Act::Accept, Act::Cancel]);
    assert_eq!(Act::Accept.word_for(&goal), "Finish the goal");
}

#[test]
fn a_reviewer_cannot_finish_what_only_the_human_may() {
    let can = |finisher| others_can(TaskState::Review, TaskPart::Reviewer, finisher);
    assert_eq!(
        can(Finisher::Reviewer),
        "finish it, give it back or say what it waits for"
    );
    assert_eq!(
        can(Finisher::Human),
        "give it back or say what it waits for"
    );
}

/// The page and the window name everything the same.
#[test]
fn the_page_has_the_same_words() {
    let page = include_str!("../../../../murmur-web/page/views/task.js");
    for act in Act::ALL {
        let mut all = vec![act.word(TaskState::ToDo), act.done(), act.about()];
        all.extend(act.words().map(|words| words.label));
        for words in all {
            assert!(page.contains(&format!("'{words}'")), "{words}");
        }
    }
}
