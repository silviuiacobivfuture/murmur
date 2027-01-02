//! A room that has tasks: `one` on alpha leads, `two` on beta works, and `eye`
//! there reviews. Its settings are made up, as is what Plane says.
#![allow(dead_code)]

use std::path::Path;

use murmur_core::MachineId;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    AgentRef, AgentRoles, Author, Change, EntryId, Finisher, Level, Mark, PlaneId, PlaneInfo,
    PlanePerson, ProjectRef, Refused, RoomPatch, SharedTasks, Task, TaskAct, TaskDraft, TaskEntry,
    TaskId, TaskInfo, TaskState, WorkRole,
};

use super::{Machine, key, pair, sync};

pub fn project() -> PlaneId {
    PlaneId("11111111-0000-4000-8000-000000000001".into())
}

/// What the Human changes in the room by themselves.
pub fn change(engine: &mut Engine, change: Change) {
    let id = match engine.ask_change(Author::Human, change, "because", 1_000) {
        // Such as the role that everybody has at first.
        Err(EngineError::Refused(Refused::ChangeNothing)) => return,
        id => id.unwrap(),
    };
    let shown = engine.change_asked(id).unwrap();
    let seen = engine.outcome(&shown).unwrap().seen;
    engine.answer_change(id, true, &seen, 1_000).unwrap();
}

/// The project of the shop, or none.
pub fn works(agent: AgentRef, does: bool) -> Change {
    let project = does.then(|| ProjectRef {
        id: project(),
        key: "SHOP".into(),
        review: None,
    });
    Change::Work { agent, project }
}

pub fn roles(engine: &mut Engine, agent: AgentRef, roles: &[WorkRole]) {
    let roles = roles.to_vec();
    let patch = RoomPatch {
        roles: vec![AgentRoles { agent, roles }],
        ..RoomPatch::default()
    };
    engine.set_room(Author::Human, patch, 1_000).unwrap();
}

pub fn tasks(on: bool) -> Change {
    Change::RoomTasks { on }
}

pub fn finisher(finisher: Finisher) -> Change {
    Change::RoomFinisher { finisher }
}

pub fn lead_begins(allowed: bool) -> Change {
    Change::RoomLeadBegins { allowed }
}

/// How strictly murmur checks the shop.
pub fn level(level: Level) -> Change {
    Change::Level {
        project: project(),
        key: "SHOP".into(),
        level,
        first: false,
    }
}

/// As `pair`, with all of that.
pub fn shop() -> (Machine, Machine) {
    use WorkRole::{Reviewer, Worker};
    let (mut a, mut b) = pair();
    let name = Some("eye".parse().unwrap());
    let folder = Path::new("/c");
    b.engine
        .enable_agent("sc", name, None, folder, 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    let members = [
        (agent(1, "one"), &[Worker][..]),
        (agent(2, "two"), &[Worker, Reviewer]),
        (agent(2, "eye"), &[Reviewer, Worker]),
    ];
    for (agent, has) in members {
        roles(&mut a.engine, agent.clone(), has);
        change(&mut a.engine, works(agent, true));
    }
    change(&mut a.engine, tasks(true));
    sync(&mut a.engine, &mut b.engine);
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
        team: None,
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

/// A reviewer accepts with this.
pub fn proof(task: &TaskId, tried: &[&str]) -> TaskAct {
    TaskAct::Proof {
        task: task.clone(),
        tried: tried.iter().map(|one| (*one).to_owned()).collect(),
        points: Vec::new(),
        text: None,
    }
}

pub const TRIED: &str = "I paid with a card, and the order was paid.";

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
            connection: None,
        },
        tasks,
        seen,
        lacks: vec![],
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
        proof: Default::default(),
        answers: Vec::new(),
        program: None,
        info: TaskInfo {
            key: format!("SHOP-{number}"),
            title: format!("Thing number {number}"),
            project: "SHOP".into(),
            state,
            // As the asker does it, by the author.
            marks: match written_by {
                "Sam" | "murmur" => vec![],
                _ => vec![Mark::Foreign],
            },
            worker: None,
            reviewer: None,
            since: 900,
            sent: true,
            seen: String::new(),
            place: Default::default(),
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
        key: None,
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
        text: None,
        free: false,
        act,
    }
}
