//! The way of a task with the log of the engine, on two machines: `web@beta` works,
//! and `api@alpha` leads. Plane is changed by hand in between.

use std::sync::{Arc, Mutex};

use murmur_engine::Engine;
use murmur_proto::{
    AgentRoles, Change, NamedChange, ProjectRef, Request, RoomPatch, Status, Task, WorkRole,
};
use tokio::{sync::oneshot, time::timeout};

use super::{
    common::{Machine, PATIENCE, raw::Raw},
    daemons::{ask, connect, pair, somebody_asks},
    log::Log,
    *,
};
use crate::hub::lock;

/// What the Human does in the settings of the room, with their yes.
pub(super) fn yes(engine: &mut Engine, change: NamedChange) {
    let now = crate::hub::now();
    let change = engine.meant(change).unwrap();
    let id = engine.ask_change(Author::Human, change, "", now).unwrap();
    let shown = engine.change_asked(id).unwrap();
    let seen = engine.outcome(&shown).unwrap().seen;
    engine.answer_change(id, true, &seen, now).unwrap();
}

fn works(agent: &str, does: bool) -> NamedChange {
    let given = given();
    Change::Work {
        agent: agent.parse().unwrap(),
        project: does.then(|| ProjectRef {
            id: plane_id(given.id),
            key: given.key,
            review: Some(plane_id(id(24))),
        }),
    }
}

/// `api` reviews in the project, and `web` works.
pub(super) fn set_up(engine: &mut Engine) {
    let now = crate::hub::now();
    let mut roles = Vec::new();
    for (name, machine, role) in [
        ("api", "alpha", WorkRole::Reviewer),
        ("web", "beta", WorkRole::Worker),
    ] {
        let machines = engine.machines().into_iter();
        let mut found = machines.filter(|(_, name)| name.as_str() == machine);
        roles.push(AgentRoles {
            agent: AgentRef {
                machine: found.next().unwrap().0,
                agent: name.parse().unwrap(),
            },
            roles: vec![role],
        });
        yes(engine, works(&format!("{name}@{machine}"), true));
    }
    let patch = RoomPatch {
        roles,
        ..RoomPatch::default()
    };
    engine.set_room(Author::Human, patch, now).unwrap();
    yes(engine, Change::RoomTasks { on: true });
}

/// Does something with the engine of a machine.
pub(super) async fn on<T: Send + 'static>(
    log: &Arc<Mutex<Log>>,
    machine: &Machine,
    work: impl FnOnce(&mut Engine) -> T + Send + 'static,
) -> T {
    let (say, heard) = oneshot::channel();
    let todo = Box::new(move |engine: &mut Engine| _ = say.send(work(engine)));
    lock(log).todo.push((Raw::id_of(machine), todo));
    timeout(PATIENCE, heard)
        .await
        .expect("it is not done")
        .unwrap()
}

async fn until_task(
    log: &Arc<Mutex<Log>>,
    machine: &Machine,
    what: &str,
    is_so: impl Fn(&Task) -> bool,
) -> Task {
    let mut last = Vec::new();
    let search = async {
        loop {
            last = on(log, machine, |engine| engine.tasks()).await;
            if let [task] = last.as_slice()
                && is_so(task)
            {
                return task.clone();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let found = timeout(PATIENCE, search).await;
    found.unwrap_or_else(|_| panic!("never happened: {what}; {last:?}"))
}

fn by(name: &str) -> Author {
    Author::Agent(name.parse().unwrap())
}

pub(super) async fn enable(machine: &Machine, name: &str) {
    let enable = Request::EnableAgent {
        claude_session: format!("claude-{name}"),
        name: Some(name.parse().unwrap()),
        title: None,
        folder: "/work".into(),
        switch: false,
    };
    machine.ask(enable).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_goes_from_the_log_to_plane_and_back() {
    let fake = plane();
    let (a, b, log) = pair().await;
    // The first agent leads. The other machine has to know of it before it has one.
    let leads = |s: &Status| {
        s.lead
            .as_ref()
            .is_some_and(|lead| lead.to_string() == "api@alpha")
    };
    enable(&a, "api").await;
    b.until("api leads", leads).await;
    enable(&b, "web").await;
    a.until("web is there", |s| {
        let agents = s.machines.iter().map(|one| one.agents.len());
        agents.sum::<usize>() == 2 && leads(s)
    })
    .await;
    lock(&log).is_real = true;
    on(&log, &a, set_up).await;
    ask(&a, connect(&fake)).await.unwrap();
    b.until("somebody asks", somebody_asks).await;

    // The lead makes it, and gives it before Plane has it.
    let web = AgentRef {
        machine: Raw::id_of(&b),
        agent: "web".parse().unwrap(),
    };
    on(&log, &a, move |engine| {
        let now = crate::hub::now();
        let new = new_task("One can log in").act;
        let made = engine.act(by("api"), new, None, false, now).unwrap();
        let give = TaskAct::Give {
            task: TaskId::New(made),
            to: web,
            note: String::new(),
        };
        engine.act(by("api"), give, None, false, now).unwrap();
    })
    .await;
    let is_listed = |task: &Task| task.info.sent && task.info.key.starts_with("SHOP-");
    for machine in [&a, &b] {
        let task = until_task(&log, machine, "Plane has it", is_listed).await;
        assert_eq!(task.info.worker.unwrap().to_string(), "web@beta");
        assert!(task.info.marks.is_empty(), "it is ours");
        assert!(matches!(task.id, Some(TaskId::Plane { .. })));
    }
    let item = fake.world.lock().unwrap().items[0]["id"].clone();
    let item: murmur_plane::Id = item.as_str().unwrap().parse().unwrap();
    assert_eq!(labels(&fake, item), ["murmur/web"]);

    // The worker begins and finishes on the other machine.
    on(&log, &b, move |engine| {
        let now = crate::hub::now();
        let begin = begin(&of(item)).act;
        engine.act_alone(by("web"), begin, vec![], now).unwrap();
        engine
            .act(by("web"), finish(&of(item)).act, None, false, now)
            .unwrap();
    })
    .await;
    let is_sent = |state| move |task: &Task| task.info.sent && task.info.state == state;
    let is_review = is_sent(TaskState::Review);
    until_task(&log, &b, "it is reviewed", is_review).await;
    assert!(is_state(&fake, item, 24));

    // The Human takes it back in Plane, and moves the label to nobody.
    {
        let mut world = fake.world.lock().unwrap();
        world.edit(item, "state", json!(id(23)));
        world.edit(item, "labels", json!([]));
    }
    until_task(&log, &b, "it is in work again", is_sent(TaskState::InWork)).await;
    let is_repaired = async {
        while labels(&fake, item) != ["murmur/web"] {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, is_repaired).await.expect("no label");
    // Whoever still believes that it is in review is told no by the engine.
    let is_refused = on(&log, &a, move |engine| {
        let accept = TaskAct::Accept { task: of(item) };
        let saw = Some(TaskState::Review);
        engine
            .act(by("api"), accept, saw, false, crate::hub::now())
            .is_err()
    })
    .await;
    assert!(is_refused);
    assert_eq!(fake.world.lock().unwrap().items.len(), 1);
    // The steps of a short time are told together, so that comment comes a moment later.
    let count = || {
        let comments = &fake.world.lock().unwrap().comments;
        let is_told = |comment: &&serde_json::Value| {
            let text = comment["comment_html"].as_str().unwrap();
            text.contains("Who did what")
        };
        let told = comments.iter().filter(is_told).count();
        (told, comments.len() - told)
    };
    let is_told = async {
        while count().0 == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, is_told).await.expect("nobody told it");
    assert_eq!(count(), (1, 1));

    // It ends there, since an agent keeps its project while it works on a task.
    let in_use = on(&log, &a, |engine| {
        let change = engine.meant(works("web@beta", false)).unwrap();
        engine.preview(&change).is_err()
    });
    assert!(in_use.await);
    is_today(&fake);
    let cancelled = json!(id(25));
    fake.world.lock().unwrap().edit(item, "state", cancelled);
    let is_over = |task: &Task| task.info.state == TaskState::Cancelled;
    until_task(&log, &a, "it is cancelled", is_over).await;

    // The Human takes the project from its agents, so nobody asks for it any more.
    let take = |engine: &mut Engine| {
        for agent in ["api@alpha", "web@beta"] {
            yes(engine, works(agent, false));
        }
    };
    on(&log, &a, take).await;
    let is_quiet = async {
        loop {
            fake.seen();
            tokio::time::sleep(Duration::from_millis(600)).await;
            if fake.seen().is_empty() {
                return;
            }
        }
    };
    timeout(PATIENCE, is_quiet).await.expect("it still asks");

    // Without Plane there are no tasks from there.
    ask(&a, murmur_proto::PlaneAsk::Disconnect { account: None })
        .await
        .unwrap();
    b.until("it is over", |s| s.plane.is_none()).await;
    let left = on(&log, &b, |engine| engine.tasks()).await;
    assert!(left.is_empty(), "{left:?}");
}
