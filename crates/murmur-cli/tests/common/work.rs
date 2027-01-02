//! A made-up room with tasks from a made-up Plane, and a daemon that asks before it
//! changes something.

use murmur_core::Policy;
use murmur_proto::{
    AccountId, AccountInfo, Author, ChangeAsk, ChangeInfo, EntryId, Flow, FlowAgent, FlowRules,
    FlowStage, FlowTask, ForYou, Mark, NamedChange, Outcome, PlaneAsk, PlaneCheck, PlaneId,
    PlaneInfo, PlanePerson, PlaneProject, PlaneState, ProjectFlow, Reply, Request, Stage, Status,
    Stuck, StuckWhy, Task, TaskAsk, TaskFlows, TaskInfo, TaskList, TaskPart, TaskState, TaskStep,
    Trend, Turn, Wanted, WorkRole, Written,
};

use super::{DESK, NOW, daemon, label, with_roles};

pub const CHANGE: EntryId = EntryId {
    author: DESK,
    sequence: 9,
};
pub const KEY: &str = "plane_api_0123456789abcdef";

pub fn person(name: &str) -> PlanePerson {
    PlanePerson {
        id: PlaneId(format!("id of {name}")),
        name: name.into(),
    }
}

pub fn project(key: &str, writes: bool) -> PlaneProject {
    PlaneProject {
        id: PlaneId(format!("id of {key}")),
        key: key.into(),
        name: format!("The {key} project"),
        writes,
        connected: key == "SHOP",
        started: vec![
            PlaneState {
                id: PlaneId("doing".into()),
                name: "Doing".into(),
            },
            PlaneState {
                id: PlaneId("checking".into()),
                name: "Checking".into(),
            },
        ],
        review: Some(PlaneId("checking".into())),
    }
}

pub fn task(key: &str, title: &str, state: TaskState, marks: Vec<Mark>) -> TaskInfo {
    TaskInfo {
        key: key.into(),
        title: title.into(),
        project: "SHOP".into(),
        state,
        marks,
        worker: Some("builder@desk".parse().unwrap()),
        reviewer: Some("reviewer@laptop".parse().unwrap()),
        since: NOW - 3_600_000,
        sent: true,
        seen: "mark".into(),
        place: Default::default(),
    }
}

/// The project SHOP has a task for each thing to decide.
pub fn with_tasks() -> Status {
    let mut state = with_roles();
    state.settings.tasks = true;
    state.settings.purpose = Written {
        text: "Everything that customers see".into(),
        by: Some(Author::Human),
        machine: Some(label("desk")),
        at: NOW - 60_000,
        before: Some("The old purpose".into()),
    };
    state.plane = Some(PlaneInfo {
        address: "https://plane.example.com".into(),
        workspace: "shop".into(),
        account: person("murmur"),
        you: Some(person("Ana")),
        asker: Some("desk".into()),
        keepers: vec!["desk".into(), "laptop".into()],
        at: Some(NOW - 30_000),
        unsent: 0,
        problem: None,
        connection: Some((AccountId("a1".into()), label("shop"))),
    });
    state.tasks = vec![
        task("SHOP-3", "Customers can sort", TaskState::InWork, vec![]),
        task(
            "SHOP-1",
            "Customers can pay by card",
            TaskState::Review,
            vec![Mark::NeedsFinish],
        ),
        task(
            "SHOP-2",
            "Customers get a gift",
            TaskState::ToDo,
            vec![Mark::Foreign],
        ),
    ];
    state
}

pub fn outcome(seen: &str) -> Outcome {
    Outcome {
        flows: vec![Flow {
            from: vec!["builder@desk".parse().unwrap()],
            to: "reviewer@laptop".parse().unwrap(),
            before: Policy::Ask,
            after: Policy::Auto,
        }],
        members: vec![],
        loosens: true,
        notes: vec!["laptop has an old version".into()],
        guarded: true,
        seen: seen.into(),
    }
}

pub fn wanted(change: NamedChange, seen: &str) -> ChangeInfo {
    ChangeInfo {
        id: CHANGE,
        by: Author::Agent(label("builder")),
        machine: label("desk"),
        at: NOW - 60_000,
        why: "So that we are \x1b[31mfaster".into(),
        change: Some(change),
        outcome: Some(outcome(seen)),
        blocked: None,
    }
}

pub fn found() -> PlaneCheck {
    PlaneCheck {
        version: "1.4.1".into(),
        account: person("murmur"),
        is_own_account: false,
        is_admin: false,
        projects: vec![project("SHOP", true), project("OFFICE", false)],
        people: vec![person("murmur"), person("Ana"), person("Bob")],
        findings: vec![],
    }
}

/// The way of work of SHOP, with these tasks.
pub fn flows(tasks: &[TaskInfo]) -> TaskFlows {
    let of = |stage, state, turn: Turn| {
        let tasks = tasks.iter().filter(|task| task.state == state);
        let tasks = tasks.map(|task| FlowTask {
            info: task.clone(),
            entered: NOW - 7_200_000,
            turn: Some(turn.clone()),
            rounds: 1,
        });
        let tasks: Vec<_> = tasks.collect();
        FlowStage {
            stage,
            count: tasks.len(),
            tasks,
            usual_ms: (stage == Stage::InWork).then_some(3_600_000),
        }
    };
    let agent = "builder@desk".parse().unwrap();
    let person = |name: &str, role| FlowAgent {
        agent: name.parse().unwrap(),
        roles: vec![role],
        doing: vec![],
        reviewing: vec![],
        away: name.starts_with("reviewer"),
    };
    let flow = ProjectFlow {
        time: None,
        goals: Vec::new(),
        project: "SHOP".into(),
        name: "The \x1b[31mshop".into(),
        rules: FlowRules::default(),
        stages: vec![
            of(Stage::ToDo, TaskState::ToDo, Turn::You),
            of(Stage::InWork, TaskState::InWork, Turn::Agent { agent }),
            of(Stage::You, TaskState::Review, Turn::You),
            of(Stage::Done, TaskState::Done, Turn::You),
        ],
        people: vec![
            FlowAgent {
                doing: vec!["SHOP-3".into()],
                ..person("builder@desk", WorkRole::Worker)
            },
            person("reviewer@laptop", WorkRole::Reviewer),
        ],
        for_you: vec![ForYou {
            key: "SHOP-1".into(),
            what: Wanted::Finish,
            since: NOW - 3_600_000,
        }],
        stuck: vec![Stuck {
            key: "SHOP-3".into(),
            why: StuckWhy::Longer,
            since: NOW - 7_200_000,
        }],
        trend: Some(Trend {
            done: vec![1; 14],
            median_ms: Some(7_200_000),
            you_ms: None,
            first_try_percent: Some(80),
            came_back: 1,
        }),
    };
    TaskFlows {
        projects: vec![flow],
        lead: None,
        at: Some(NOW - 60_000),
        problem: None,
    }
}

pub fn account(id: &str, name: &str, here: bool) -> AccountInfo {
    AccountInfo {
        id: AccountId(id.into()),
        name: label(name),
        address: "https://plane.example.com".into(),
        workspace: name.into(),
        account: person("murmur"),
        rooms: if here { vec![label("home")] } else { vec![] },
        here,
        machines: vec!["desk".into(), "laptop".into()],
        problem: None,
    }
}

/// Every change waits, and every task and project is there.
pub fn careful(status: Status) -> impl FnMut(&Request) -> Reply + Send {
    let mut others = daemon(status.clone(), vec![]);
    let is_connected = status.plane.is_some();
    let known = match status.tasks.is_empty() {
        true => with_tasks().tasks,
        false => status.tasks,
    };
    let find = move |key: &str| {
        let info = known.iter().find(|task| task.key == key);
        let info = info.unwrap_or(&known[0]);
        Task {
            proof: Default::default(),
            answers: Vec::new(),
            program: None,
            info: info.clone(),
            text: "It says \x1b[31mthis".into(),
            written_by: "Mallory".into(),
            module: None,
            url: Some(format!("https://plane.example.com/shop/browse/{key}")),
            result: "Cards work".into(),
            rounds: 1,
            steps: vec![
                TaskStep {
                    at: NOW - 60_000,
                    by: None,
                    part: TaskPart::Human,
                    state: info.state,
                    note: "In Plane".into(),
                    what: String::new(),
                },
                TaskStep {
                    at: NOW - 50_000,
                    by: None,
                    part: TaskPart::Human,
                    state: info.state,
                    note: "Take care".into(),
                    what: "Given to builder@desk".into(),
                },
            ],
            id: None,
        }
    };
    let all = with_tasks().tasks;
    move |request| match request {
        Request::Change(ChangeAsk::Preview { .. }) => Reply::Outcome(outcome("one")),
        Request::Change(ChangeAsk::Ask { change, .. }) => Reply::ChangeWaits {
            change: wanted(change.clone(), "one"),
        },
        Request::Task(TaskAsk::List { .. }) => Reply::Tasks(TaskList {
            proposals: Vec::new(),
            tasks: all.clone(),
            more: false,
            problem: None,
        }),
        Request::Task(TaskAsk::Flow { .. }) => Reply::Flows(flows(&all)),
        Request::Task(TaskAsk::Show { task }) => Reply::Task(find(task)),
        Request::Task(TaskAsk::Act { .. }) => Reply::Task(find("SHOP-1")),
        Request::Plane(PlaneAsk::Accounts) => Reply::PlaneAccounts {
            accounts: match is_connected {
                true => vec![account("a1", "shop", true), account("a2", "team", false)],
                false => vec![],
            },
        },
        Request::Plane(PlaneAsk::Projects { .. }) => Reply::PlaneProjects {
            projects: found().projects,
        },
        Request::Plane(PlaneAsk::Check { .. }) => Reply::PlaneCheck(found()),
        other => others(other),
    }
}
