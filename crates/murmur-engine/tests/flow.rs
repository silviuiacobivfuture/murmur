//! The way of work of a project, as a picture needs it.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;

use common::{shop::*, sync};
use murmur_engine::{Engine, FlowRoom, LEAD_AWAY, flow};
use murmur_proto::{
    Check, Finisher, FlowAgent, FlowRules, Level, Mark, Preset, ProjectFlow, ProjectInfo,
    RoomSettings, Stage, StuckWhy, Task, TaskAct, TaskPart, TaskState, TaskStep, Turn, Wanted,
    WorkRole,
};

const HOUR: u64 = 60 * 60 * 1000;
const DAY: u64 = 24 * HOUR;
const NOW: u64 = 100 * DAY;

fn info() -> ProjectInfo {
    ProjectInfo {
        missing: Vec::new(),
        off: Vec::new(),
        program: None,
        level: murmur_proto::Level::default(),
        id: project(),
        key: "SHOP".into(),
        name: "Shop".into(),
        review: None,
        open: 0,
    }
}

fn room() -> FlowRoom {
    let person = |name: &str, role| FlowAgent {
        agent: name.parse().unwrap(),
        roles: vec![role],
        doing: vec![],
        reviewing: vec![],
        away: false,
    };
    FlowRoom {
        project: info(),
        rules: FlowRules::default(),
        people: vec![
            person("two@beta", WorkRole::Worker),
            person("eye@beta", WorkRole::Reviewer),
        ],
        came_back: BTreeSet::new(),
    }
}

fn step(state: TaskState, ago: u64, part: TaskPart) -> TaskStep {
    TaskStep {
        at: NOW - ago,
        by: None,
        part,
        state,
        note: String::new(),
        what: String::new(),
    }
}

/// With an agent for each part, in this state for so long.
fn task(number: u32, state: TaskState, ago: u64) -> Task {
    let mut task = item(number, state, "Sam");
    task.info.worker = Some("two@beta".parse().unwrap());
    task.info.reviewer = Some("eye@beta".parse().unwrap());
    task.info.since = NOW - ago;
    task.steps = vec![
        step(TaskState::ToDo, ago + HOUR, TaskPart::Lead),
        step(state, ago, TaskPart::Murmur),
    ];
    task
}

fn marked(mut task: Task, mark: Mark) -> Task {
    task.info.marks.push(mark);
    task
}

/// In work for `work` hours, then in review for `review` hours, `ago` until now.
fn done(number: u32, work: u64, review: u64, ago: u64) -> Task {
    let mut task = task(number, TaskState::Done, ago);
    task.steps = vec![
        step(
            TaskState::InWork,
            ago + (work + review) * HOUR,
            TaskPart::Murmur,
        ),
        step(TaskState::Review, ago + review * HOUR, TaskPart::Worker),
        step(TaskState::Done, ago, TaskPart::Human),
    ];
    task
}

fn stage(flow: &ProjectFlow, stage: Stage) -> Vec<&str> {
    let found = flow.stages.iter().find(|one| one.stage == stage);
    let tasks = &found.unwrap_or_else(|| panic!("no {stage:?}")).tasks;
    tasks.iter().map(|task| task.info.key.as_str()).collect()
}

fn turns(flow: &ProjectFlow) -> Vec<(&str, Option<Turn>)> {
    let tasks = flow.stages.iter().flat_map(|stage| &stage.tasks);
    tasks
        .map(|task| (task.info.key.as_str(), task.turn.clone()))
        .collect()
}

#[test]
fn an_empty_project_has_its_stages_and_no_trend() {
    let flow = flow(room(), &[], NOW);
    let stages: Vec<_> = flow.stages.iter().map(|one| one.stage).collect();
    assert_eq!(
        stages,
        [
            Stage::Later,
            Stage::ToDo,
            Stage::InWork,
            Stage::Review,
            Stage::Done
        ]
    );
    assert!(
        flow.stages
            .iter()
            .all(|one| one.count == 0 && one.usual_ms.is_none())
    );
    assert!(flow.trend.is_none() && flow.stuck.is_empty() && flow.for_you.is_empty());
    assert_eq!(flow.people.len(), 2);
    assert_eq!(flow.name, "Shop");
}

#[test]
fn each_task_is_in_one_stage_with_whose_turn_it_is() {
    let away = Mark::Waits {
        what: LEAD_AWAY.into(),
    };
    let bank = Mark::Waits {
        what: "The bank".into(),
    };
    let mut free = task(2, TaskState::ToDo, HOUR);
    free.info.worker = None;
    let mut other = task(20, TaskState::InWork, HOUR);
    other.info.project = "OFFICE".into();
    let tasks = [
        task(1, TaskState::Later, HOUR),
        free,
        marked(task(3, TaskState::ToDo, 2 * HOUR), Mark::Foreign),
        task(4, TaskState::InWork, HOUR),
        marked(task(5, TaskState::InWork, 2 * HOUR), bank),
        task(6, TaskState::Review, HOUR),
        marked(task(7, TaskState::Review, 2 * HOUR), Mark::NeedsFinish),
        marked(task(8, TaskState::Review, 3 * HOUR), away),
        task(9, TaskState::Cancelled, HOUR),
        task(10, TaskState::Done, HOUR),
        task(11, TaskState::Done, 15 * DAY),
        other,
    ];
    let flow = flow(room(), &tasks, NOW);
    let agent = |name: &str| {
        let agent = name.parse().unwrap();
        Some(Turn::Agent { agent })
    };
    assert_eq!(
        turns(&flow),
        [
            ("SHOP-1", None),
            ("SHOP-3", Some(Turn::You)),
            ("SHOP-2", Some(Turn::Lead)),
            ("SHOP-5", Some(Turn::Outside)),
            ("SHOP-4", agent("two@beta")),
            ("SHOP-8", Some(Turn::Lead)),
            ("SHOP-6", agent("eye@beta")),
            ("SHOP-7", Some(Turn::You)),
            ("SHOP-10", None),
        ]
    );
    assert_eq!(stage(&flow, Stage::You), ["SHOP-7"]);
    assert_eq!(stage(&flow, Stage::Done), ["SHOP-10"]);
    let yours = flow.for_you.iter().map(|one| (one.key.as_str(), one.what));
    let yours: Vec<_> = yours.collect();
    assert_eq!(
        yours,
        [("SHOP-3", Wanted::Allow), ("SHOP-7", Wanted::Finish)]
    );
    let worker = flow
        .people
        .iter()
        .find(|one| one.agent.agent.as_str() == "two");
    assert_eq!(worker.unwrap().doing, ["SHOP-4", "SHOP-5"]);
}

#[test]
fn the_human_as_finisher_comes_after_the_review() {
    let settings = RoomSettings {
        finisher: Finisher::Human,
        ..RoomSettings::default()
    };
    let room = FlowRoom {
        rules: FlowRules::new(&Level::default(), settings.finisher, settings.lead_begins),
        ..room()
    };
    assert!(room.rules.has(Check::YouFinish));
    let mut tried = task(1, TaskState::Review, HOUR);
    tried.proof.points = vec![murmur_proto::TriedPoint {
        point: String::new(),
        tried: "I paid with a card.".into(),
    }];
    let flow = flow(room, &[tried, task(2, TaskState::Review, HOUR)], NOW);
    assert_eq!(stage(&flow, Stage::You), ["SHOP-1"]);
    assert_eq!(stage(&flow, Stage::Review), ["SHOP-2"]);
}

#[test]
fn what_is_stuck_says_why_and_the_longest_comes_first() {
    let mut returned = task(3, TaskState::InWork, HOUR);
    returned.rounds = 2;
    let kind = "rate_limit".to_owned();
    let tasks = [
        task(1, TaskState::InWork, 7 * HOUR),
        task(2, TaskState::InWork, 9 * HOUR),
        returned,
        marked(
            task(4, TaskState::InWork, 30 * HOUR),
            Mark::Error { kind: kind.clone() },
        ),
        task(5, TaskState::Review, 5 * HOUR),
        // Nobody is late with these.
        task(6, TaskState::ToDo, 9 * DAY),
        task(7, TaskState::Later, 9 * DAY),
        marked(task(8, TaskState::Review, 9 * DAY), Mark::NeedsFinish),
    ];
    let flow = flow(room(), &tasks, NOW);
    let stuck: Vec<_> = flow
        .stuck
        .iter()
        .map(|one| (one.key.as_str(), one.why.clone()))
        .collect();
    assert_eq!(
        stuck,
        [
            ("SHOP-4", StuckWhy::Error { kind }),
            ("SHOP-2", StuckWhy::Longer),
            ("SHOP-5", StuckWhy::Longer),
            ("SHOP-3", StuckWhy::Rounds { times: 2 }),
        ]
    );
}

#[test]
fn what_is_usual_comes_from_tasks_that_are_done() {
    let mut tasks: Vec<_> = (0..4).map(|n| done(n, 1, 2, u64::from(n) * DAY)).collect();
    // Four are too few.
    assert!(flow(room(), &tasks, NOW).trend.is_none());
    let mut returned = done(5, 9, 2, 13 * DAY);
    returned.rounds = 1;
    tasks.push(returned);
    tasks.push(task(6, TaskState::InWork, 4 * HOUR));
    tasks.push(task(7, TaskState::InWork, 2 * HOUR));
    let found = flow(room(), &tasks, NOW);
    let usual = |stage| {
        let mut stages = found.stages.iter();
        stages.find(|one| one.stage == stage).unwrap().usual_ms
    };
    assert_eq!(usual(Stage::InWork), Some(HOUR));
    assert_eq!(usual(Stage::Review), Some(2 * HOUR));
    // Three times the usual hour, and not the eight hours without any.
    let stuck: Vec<_> = found.stuck.iter().map(|one| one.key.as_str()).collect();
    assert_eq!(stuck, ["SHOP-6"]);
    let trend = found.trend.unwrap();
    assert_eq!(trend.done, [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1]);
    assert_eq!(trend.median_ms, Some(3 * HOUR));
    assert_eq!(trend.you_ms, Some(2 * HOUR));
    assert_eq!(trend.first_try_percent, Some(80));
}

#[test]
fn a_project_without_checks_shows_its_tasks_and_holds_nobody_to_anything() {
    let mut room = room();
    room.rules.preset = Preset::Off;
    room.rules.checks.iter_mut().for_each(|one| one.on = false);
    let mut free = task(1, TaskState::ToDo, 9 * DAY);
    free.info.worker = None;
    let tasks = [
        marked(free, Mark::Foreign),
        task(2, TaskState::InWork, 9 * DAY),
        marked(task(3, TaskState::Review, 9 * DAY), Mark::NeedsFinish),
        marked(task(4, TaskState::InWork, HOUR), Mark::AsksYou),
    ];
    let flow = flow(room, &tasks, NOW);
    assert!(flow.stuck.is_empty(), "{:?}", flow.stuck);
    assert_eq!(turns(&flow)[0], ("SHOP-1", None));
    assert_eq!(stage(&flow, Stage::Review), ["SHOP-3"]);
    // What an agent asks has nothing to do with the checks.
    let yours: Vec<_> = flow.for_you.iter().map(|one| one.what).collect();
    assert_eq!(yours, [Wanted::Answer]);
}

#[test]
fn a_long_list_is_cut_but_counted() {
    let tasks: Vec<_> = (0..60).map(|n| task(n, TaskState::ToDo, HOUR)).collect();
    let flow = flow(room(), &tasks, NOW);
    let to_do = flow.stages.iter().find(|one| one.stage == Stage::ToDo);
    let to_do = to_do.unwrap();
    assert_eq!((to_do.count, to_do.tasks.len()), (60, 50));
}

/// No screen can rank agents by what it does not get.
#[test]
fn an_agent_has_no_number() {
    let tasks: Vec<_> = (0..9).map(|n| done(n, 1, 1, HOUR)).collect();
    let flow = flow(room(), &tasks, NOW);
    let json = serde_json::to_value(&flow).unwrap();
    for one in json["people"].as_array().unwrap() {
        let values = one.as_object().unwrap().values();
        assert!(values.clone().all(|value| !value.is_number()), "{one}");
    }
}

#[test]
fn both_machines_see_the_same_and_know_what_came_back() {
    let (mut a, mut b) = shop();
    let task = begun(&mut a.engine, &mut b.engine);
    act(&mut b.engine, by("two"), finish(&task));
    let accept = TaskAct::Accept { task: task.clone() };
    act(&mut b.engine, murmur_proto::Author::Human, accept);
    let again = TaskAct::Move {
        task: task.clone(),
        to: TaskState::ToDo,
        why: "It broke.".into(),
    };
    act(&mut b.engine, murmur_proto::Author::Human, again);
    sync(&mut a.engine, &mut b.engine);
    let of = |engine: &Engine| {
        let room = FlowRoom {
            came_back: engine.came_back(2_000),
            ..room()
        };
        flow(room, &engine.tasks(), 2_000)
    };
    assert_eq!(of(&a.engine), of(&b.engine));
    assert_eq!(a.engine.came_back(2_000).len(), 1);
    // It was long ago then.
    assert!(a.engine.came_back(20 * DAY).is_empty());
    let flow = of(&a.engine);
    let to_do = flow.stages.iter().find(|one| one.stage == Stage::ToDo);
    // Plane does not have it yet.
    assert_eq!(to_do.unwrap().tasks[0].turn, Some(Turn::Plane));
}
