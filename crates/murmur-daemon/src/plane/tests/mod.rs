#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub(super) mod log;

#[path = "../../../tests/common/mod.rs"]
mod common;
#[path = "../../../../murmur-plane/tests/common/mod.rs"]
pub(crate) mod server;

mod accounts;
mod afar;
mod allowed;
mod before;
mod daemons;
mod desk;
mod engine;
mod fields;
mod goals;
mod kept;
mod lease;
mod lists;
mod one_account;
mod outages;
mod own;
mod setup;
mod stories;
mod strangers;

use murmur_core::MachineId;
use murmur_proto::{
    AgentRef, Author, EntryId, PlaneKey, PlanePerson, Secret, TaskAct, TaskDraft, TaskEntry,
    TaskId, TaskState,
};
use serde_json::{Value, json};
use std::time::Duration;

use self::server::{Fake, PROJECT, id, plane::state};
use super::{
    desk::{Desk, Done},
    orders::Orders,
    port::Given,
    shelf::{plane_id, task_id},
};
use crate::PlaneTiming;

/// Long enough between two looks that only `at_once` causes one.
fn timing() -> PlaneTiming {
    PlaneTiming {
        answer: Duration::from_secs(5),
        per_minute: 100_000,
        lease: Duration::from_millis(600),
        ..PlaneTiming::USUAL
    }
}

/// A Plane whose project has a state for each of murmur's.
fn plane() -> Fake {
    let fake = Fake::start();
    let mut world = fake.world.lock().unwrap();
    world.states = vec![
        state(26, "Backlog", "backlog", 1.0),
        state(20, "Todo", "unstarted", 2.0),
        state(23, "Doing", "started", 3.0),
        state(24, "In Review", "started", 4.0),
        state(21, "Done", "completed", 5.0),
        state(25, "Cancelled", "cancelled", 6.0),
    ];
    drop(world);
    fake
}

/// Somebody who asks at once gets a full look at a project that lacks something.
fn lacks_nothing(fake: &Fake) {
    let point = json!({"id": id(60), "key": 0, "value": "1", "description": ""});
    fake.world.lock().unwrap().points = vec![point];
}

/// The clock of that Plane shows this day, since what ended long ago is left out.
pub(crate) fn is_today(fake: &Fake) {
    let now = i64::try_from(crate::hub::now()).unwrap() * 1_000;
    let today = murmur_plane::Moment::from_micros(now).to_string();
    fake.world.lock().unwrap().day = today[..10].into();
}

fn given() -> Given {
    Given {
        id: id(PROJECT),
        key: "SHOP".into(),
        name: "Shop".into(),
        review: Some(id(24).to_string()),
    }
}

fn person(number: u32, name: &str) -> PlanePerson {
    PlanePerson {
        id: plane_id(id(number)),
        name: name.into(),
    }
}

fn key(fake: &Fake) -> PlaneKey {
    PlaneKey {
        address: fake.address.clone(),
        workspace: "team".into(),
        key: Secret(fake.key.clone()),
        account: Some(person(10, "murmur")),
        you: Some(person(11, "Ann")),
    }
}

fn entry(sequence: u64) -> EntryId {
    EntryId {
        author: MachineId([1; 32]),
        sequence,
    }
}

fn agent(name: &str) -> AgentRef {
    AgentRef {
        machine: MachineId([1; 32]),
        agent: name.parse().unwrap(),
    }
}

fn act(saw: Option<TaskState>, act: TaskAct) -> TaskEntry {
    TaskEntry {
        by: Author::Agent("api".parse().unwrap()),
        saw,
        sure: false,
        after: None,
        murmur: false,
        text: None,
        free: false,
        act,
    }
}

fn draft(title: &str) -> TaskDraft {
    TaskDraft {
        title: title.into(),
        why: "People ask for it".into(),
        done_when: "it works".into(),
        not: String::new(),
    }
}

fn new_task(title: &str) -> TaskEntry {
    let new = TaskAct::New {
        team: None,
        project: None,
        draft: draft(title),
        module: None,
        later: false,
    };
    act(None, new)
}

fn begin(task: &TaskId) -> TaskEntry {
    act(Some(TaskState::ToDo), TaskAct::Begin { task: task.clone() })
}

fn finish(task: &TaskId) -> TaskEntry {
    let finish = TaskAct::Finish {
        task: task.clone(),
        result: "One can log in".into(),
        checked: "tried it".into(),
    };
    act(Some(TaskState::InWork), finish)
}

fn give(task: &TaskId, to: &str) -> TaskEntry {
    let give = TaskAct::Give {
        task: task.clone(),
        to: agent(to),
        note: "please".into(),
    };
    act(Some(TaskState::ToDo), give)
}

fn orders(acts: &[(EntryId, TaskEntry)]) -> Orders {
    Orders {
        given: vec![given()],
        acts: acts.to_vec(),
        pause: Duration::from_secs(600),
        reads: true,
        ..Orders::default()
    }
}

fn desk(fake: &Fake) -> Desk {
    Desk::new(&key(fake), timing()).unwrap()
}

/// Works until nothing is due, as the asker does, and returns what became of acts.
fn work(desk: &mut Desk, orders: &mut Orders) -> Vec<Done> {
    let mut all = Vec::new();
    for _ in 0..200 {
        let step = desk.step(orders).unwrap();
        orders.at_once = false;
        let wishes = desk.wishes.clone();
        desk.keep(&wishes);
        if let Some(done) = step.done {
            orders.acts.retain(|(id, _)| *id != done.entry);
            all.push(done);
        } else if !step.next.is_zero() {
            return all;
        }
    }
    panic!("it never ends: {all:?}");
}

/// Reads everything once.
fn ready(fake: &Fake) -> Desk {
    let mut desk = desk(fake);
    work(&mut desk, &mut orders(&[]));
    desk
}

fn of(item: murmur_plane::Id) -> TaskId {
    task_id(id(PROJECT), item)
}

/// The names of the labels that a work item has in Plane.
fn labels(fake: &Fake, item: murmur_plane::Id) -> Vec<String> {
    let mut world = fake.world.lock().unwrap();
    let wanted = world.item(item)["labels"].clone();
    let has = |label: &&Value| wanted.as_array().unwrap().contains(&label["id"]);
    let names = world.labels.iter().filter(has);
    names
        .map(|label| label["name"].as_str().unwrap().to_owned())
        .collect()
}

fn state_in(fake: &Fake, item: murmur_plane::Id) -> Value {
    fake.world.lock().unwrap().item(item)["state"].clone()
}

fn is_state(fake: &Fake, item: murmur_plane::Id, number: u32) -> bool {
    state_in(fake, item) == json!(id(number))
}
