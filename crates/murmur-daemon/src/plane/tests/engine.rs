//! The way of a task with the log of the engine, on two machines: `web@beta` works,
//! and `api@alpha` leads. Plane is changed by hand in between.

use std::sync::{Arc, Mutex};

use murmur_engine::Engine;
use murmur_proto::{
    MemberInfo, ProjectInfo, Request, Status, Task, TeamInfo, TeamRole, TeamSettings,
};
use tokio::{sync::oneshot, time::timeout};

use super::{
    common::{Machine, PATIENCE, raw::Raw},
    daemons::{ask, asks, connect, pair},
    log::Log,
    *,
};
use crate::hub::lock;

fn team() -> TeamInfo {
    let member = |agent: &str, roles: &[TeamRole]| MemberInfo {
        agent: agent.parse().unwrap(),
        roles: roles.to_vec(),
        approval: None,
        counts: true,
    };
    let members = vec![
        member("api@alpha", &[TeamRole::Reviewer]),
        member("web@beta", &[TeamRole::Worker]),
    ];
    let given = given();
    TeamInfo {
        name: given.team,
        members: members.iter().map(|one| one.agent.clone()).collect(),
        settings: Some(TeamSettings {
            members,
            tasks: true,
            projects: vec![ProjectInfo {
                id: plane_id(given.id),
                key: given.key,
                name: given.name,
                review: given.review,
                open: 0,
            }],
            ..TeamSettings::default()
        }),
    }
}

/// Does something with the engine of a machine.
async fn on<T: Send + 'static>(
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

async fn enable(machine: &Machine, name: &str) {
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
    {
        let mut log = lock(&log);
        log.is_real = true;
        log.teams = vec![team()];
    }
    ask(&a, connect(&fake)).await.unwrap();
    b.until("alpha asks", asks("alpha")).await;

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
    assert_eq!(fake.world.lock().unwrap().comments.len(), 1);

    // Without Plane there are no tasks from there.
    ask(&a, murmur_proto::PlaneAsk::Disconnect).await.unwrap();
    b.until("it is over", |s| s.plane.is_none()).await;
    let task = on(&log, &b, |engine| engine.tasks()).await.remove(0);
    assert_eq!(task.url, None);
}
