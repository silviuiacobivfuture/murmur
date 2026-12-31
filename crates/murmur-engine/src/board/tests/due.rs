//! What follows for a task as time goes by.

use super::*;

fn task(state: TaskState) -> Task {
    Task {
        proof: Default::default(),
        answers: Vec::new(),
        program: None,
        info: TaskInfo {
            key: "SHOP-1".into(),
            title: "t".into(),
            project: "SHOP".into(),
            state,
            marks: vec![],
            worker: Some("api@laptop".parse().unwrap()),
            reviewer: None,
            since: 0,
            sent: true,
            seen: String::new(),
            place: Default::default(),
        },
        text: String::new(),
        written_by: String::new(),
        module: None,
        url: None,
        result: String::new(),
        rounds: 0,
        steps: vec![],
        id: None,
    }
}

fn seen(look: Look, since: u64) -> Seen {
    let fits = true;
    Seen {
        worker: Some(AgentSeen { look, since, fits }),
        reviewer: None,
        reviewers: vec!["api@laptop".parse().unwrap(), "eye@laptop".parse().unwrap()],
        barred: Vec::new(),
        rules: FlowRules::default(),
        language: Language::English,
        is_sure: true,
        refused: false,
        missing: 120_000,
        back: BACK_MILLIS,
        silent: SILENT_MILLIS,
    }
}

#[test]
fn a_worker_that_is_away_is_marked_and_then_gives_the_task_back() {
    let work = task(TaskState::InWork);
    let away = seen(Look::Away, 0);
    assert_eq!(due(&work, 119_999, &away), []);
    assert_eq!(due(&work, 120_000, &away), [Due::Mark(Mark::AgentAway)]);
    assert!(matches!(
        &due(&work, BACK_MILLIS, &away)[..],
        [Due::Back(_)]
    ));
    // A machine without a network of its own cannot tell who is away.
    let unsure = Seen {
        is_sure: false,
        ..away.clone()
    };
    assert_eq!(due(&work, BACK_MILLIS, &unsure), []);
    // It has not begun, so there is nothing to give back.
    let waiting = task(TaskState::ToDo);
    let marked = due(&waiting, BACK_MILLIS, &away);
    assert_eq!(marked, [Due::Mark(Mark::AgentAway)]);
}

#[test]
fn a_worker_that_lost_its_role_loses_the_task_at_once() {
    let mut gone = seen(Look::Working, 0);
    gone.worker.as_mut().unwrap().fits = false;
    gone.language = Language::Romanian;
    assert!(matches!(
        &due(&task(TaskState::InWork), 1, &gone)[..],
        [Due::Back(why)] if why == "api nu mai lucrează la acest proiect"
    ));
    assert!(matches!(
        &due(&task(TaskState::ToDo), 1, &gone)[..],
        [Due::Free(_)]
    ));
}

#[test]
fn an_agent_that_ends_its_turn_without_a_word_is_noticed() {
    let mut work = task(TaskState::InWork);
    let idle = seen(Look::Idle, 5);
    assert_eq!(due(&work, 5 + SILENT_MILLIS - 1, &idle), []);
    assert_eq!(
        due(&work, 5 + SILENT_MILLIS, &idle),
        [Due::Mark(Mark::Silent)]
    );
    work.info.marks = vec![Mark::Waits { what: "x".into() }];
    assert_eq!(due(&work, 5 + SILENT_MILLIS, &idle), []);
    let failed = seen(Look::Failed("limit".into()), 5);
    let kind = "limit".into();
    assert_eq!(due(&work, 5, &failed), [Due::Mark(Mark::Error { kind })]);
}

#[test]
fn a_reviewer_is_found_and_nobody_left_means_the_human() {
    let mut review = task(TaskState::Review);
    let mut around = seen(Look::Idle, 0);
    let eye: murmur_core::Address = "eye@laptop".parse().unwrap();
    assert!(!may_review(&review, &"api@laptop".parse().unwrap()));
    assert_eq!(due(&review, 1, &around), [Due::Review(eye.clone())]);
    review.info.reviewer = Some(eye);
    around.reviewer = Some(AgentSeen {
        look: Look::Away,
        since: 0,
        fits: true,
    });
    assert_eq!(due(&review, 1, &around), []);
    assert_eq!(due(&review, 120_000, &around), [Due::Mark(Mark::AgentAway)]);
    around.reviewers.push("two@desk".parse().unwrap());
    let other = "two@desk".parse().unwrap();
    assert_eq!(due(&review, 120_000, &around), [Due::Review(other)]);
    review.info.reviewer = None;
    around.reviewers.truncate(1);
    assert_eq!(due(&review, 1, &around), [Due::Mark(Mark::NeedsFinish)]);
    // Where the Human finishes, a reviewer looks first.
    for (rounds, finisher, is_tried) in [(3, Finisher::Reviewer, false), (0, Finisher::Human, true)]
    {
        around.reviewers = vec!["eye@laptop".parse().unwrap()];
        review.rounds = rounds;
        let point = String::new();
        let tried = "I paid with a card.".to_owned();
        let tried = is_tried.then_some(TriedPoint { point, tried });
        review.proof.points = tried.into_iter().collect();
        around.rules = FlowRules::new(&Level::default(), finisher, false);
        assert_eq!(due(&review, 1, &around), [Due::Mark(Mark::NeedsFinish)]);
    }
}
