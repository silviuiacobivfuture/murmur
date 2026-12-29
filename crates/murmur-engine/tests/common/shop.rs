//! A team that has tasks: `one` on alpha leads, `two` on beta works, and `eye`
//! there reviews. Its settings are made up, as is what Plane says.
#![allow(dead_code)]

use std::path::Path;

use murmur_core::MachineId;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    AgentRef, Author, EntryId, MemberInfo, PlaneId, PlaneInfo, PlanePerson, ProjectInfo, Refused,
    SharedTasks, Task, TaskAct, TaskDraft, TaskEntry, TaskId, TaskInfo, TaskState, TeamInfo,
    TeamRole, TeamSettings,
};

use super::{Machine, key, pair, sync};

pub fn project() -> PlaneId {
    PlaneId("11111111-0000-4000-8000-000000000001".into())
}

pub fn team() -> TeamInfo {
    use TeamRole::{Reviewer, Worker};
    let members = [
        ("one@alpha", vec![Worker]),
        ("two@beta", vec![Worker, Reviewer]),
        ("eye@beta", vec![Reviewer, Worker]),
    ];
    let info = |(agent, roles): &(&str, Vec<TeamRole>)| MemberInfo {
        agent: agent.parse().unwrap(),
        roles: roles.clone(),
        approval: None,
        counts: true,
    };
    let members: Vec<_> = members.iter().map(info).collect();
    TeamInfo {
        name: "shop".parse().unwrap(),
        members: members.iter().map(|one| one.agent.clone()).collect(),
        settings: Some(TeamSettings {
            members,
            tasks: true,
            projects: vec![ProjectInfo {
                id: project(),
                key: "SHOP".into(),
                name: "Shop".into(),
                review: None,
                open: 0,
            }],
            ..TeamSettings::default()
        }),
    }
}

/// As `pair`, with that team.
pub fn shop() -> (Machine, Machine) {
    let (mut a, mut b) = pair();
    let name = Some("eye".parse().unwrap());
    let folder = Path::new("/c");
    b.engine
        .enable_agent("sc", name, None, folder, 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&mut a.engine, &mut b.engine] {
        engine.pretend_teams(vec![team()]);
    }
    assert_eq!(a.engine.lead().unwrap().to_string(), "one@alpha");
    (a, b)
}

pub fn agent(seed: u8, name: &str) -> AgentRef {
    let machine = key(seed).id();
    let agent = name.parse().unwrap();
    AgentRef { machine, agent }
}

pub fn by(name: &str) -> Author {
    Author::Agent(name.parse().unwrap())
}

pub fn draft(title: &str) -> TaskDraft {
    TaskDraft {
        title: title.into(),
        why: "Many give up.".into(),
        done_when: "It works.".into(),
        not: String::new(),
    }
}

pub fn new(title: &str) -> TaskAct {
    TaskAct::New {
        team: "shop".parse().unwrap(),
        project: None,
        draft: draft(title),
        module: None,
        later: false,
    }
}

pub fn give(task: &TaskId, to: AgentRef) -> TaskAct {
    TaskAct::Give {
        task: task.clone(),
        to,
        note: String::new(),
    }
}

pub fn finish(task: &TaskId) -> TaskAct {
    TaskAct::Finish {
        task: task.clone(),
        result: "Cards work.".into(),
        checked: "Paid with one.".into(),
    }
}

pub fn give_back(task: &TaskId) -> TaskAct {
    TaskAct::GiveBack {
        task: task.clone(),
        missing: "A test.".into(),
    }
}

pub fn act(engine: &mut Engine, who: Author, what: TaskAct) -> EntryId {
    engine.act(who, what, None, false, 1_000).unwrap()
}

pub fn refused(engine: &mut Engine, who: Author, what: TaskAct) -> Refused {
    match engine.act(who, what, None, false, 1_000) {
        Err(EngineError::Refused(refused)) => refused,
        other => panic!("{other:?}"),
    }
}

/// A task that the lead made and gave to `two`, which began it.
pub fn begun(a: &mut Engine, b: &mut Engine) -> TaskId {
    let task = TaskId::New(act(a, by("one"), new("Customers can pay by card")));
    act(a, by("one"), give(&task, agent(2, "two")));
    sync(a, b);
    let begin = TaskAct::Begin { task: task.clone() };
    b.act_alone(by("two"), begin, vec![], 1_000).unwrap();
    sync(a, b);
    task
}

pub fn only(engine: &Engine) -> Task {
    let mut tasks = engine.tasks();
    assert_eq!(tasks.len(), 1, "{tasks:?}");
    tasks.remove(0)
}

pub fn person(name: &str) -> PlanePerson {
    PlanePerson {
        id: PlaneId(format!("id-{name}")),
        name: name.into(),
    }
}

/// A list as the machine that asks Plane shares it.
pub fn listed(tasks: Vec<Task>, seen: Vec<EntryId>, at: u64) -> SharedTasks {
    SharedTasks {
        plane: PlaneInfo {
            address: "https://plane.example.com".into(),
            workspace: "shop".into(),
            account: person("murmur"),
            you: Some(person("Sam")),
            asker: Some("alpha".into()),
            keepers: vec![],
            at: Some(at),
            unsent: 0,
            problem: None,
        },
        tasks,
        seen,
    }
}

pub fn in_plane(number: u32) -> TaskId {
    TaskId::Plane {
        project: project(),
        item: PlaneId(format!("22222222-0000-4000-8000-{number:012}")),
    }
}

/// A task as Plane lists it.
pub fn item(number: u32, state: TaskState, written_by: &str) -> Task {
    Task {
        info: TaskInfo {
            key: format!("SHOP-{number}"),
            title: format!("Thing number {number}"),
            team: "shop".parse().unwrap(),
            state,
            marks: vec![],
            worker: None,
            reviewer: None,
            since: 900,
            sent: true,
        },
        text: "In Plane".into(),
        written_by: written_by.into(),
        module: None,
        url: None,
        result: String::new(),
        rounds: 0,
        steps: vec![],
        id: Some(in_plane(number)),
    }
}

/// Says that an act is in Plane, as the machine that asks it does.
pub fn carry(engine: &mut Engine, entry: EntryId, task: Option<TaskId>, now: u64) -> EntryId {
    let refused = None;
    let act = TaskAct::Carried {
        entry,
        task,
        refused,
    };
    engine
        .act_alone(Author::Somebody, act, vec![], now)
        .unwrap()
}

pub fn seen(engine: &Engine) -> Vec<EntryId> {
    let versions = engine.versions();
    let of = |machine: MachineId| EntryId {
        author: machine,
        sequence: versions.seen(machine),
    };
    engine.machines().iter().map(|(id, _)| of(*id)).collect()
}

/// What an entry says, for a machine that does not keep to the rules.
pub fn entry(by: Author, act: TaskAct) -> TaskEntry {
    TaskEntry {
        by,
        saw: None,
        sure: false,
        after: None,
        murmur: false,
        act,
    }
}
