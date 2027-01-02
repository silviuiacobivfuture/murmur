//! Two machines with agents and a project.

use super::{super::agent_ref, *};

pub(super) fn project() -> PlaneId {
    PlaneId("11111111-0000-4000-8000-000000000001".into())
}

/// What the Human changes in the room by themselves.
pub(super) fn change(machine: &Machine, change: Change) {
    let answer = |engine: &mut Engine| {
        let id = match engine.ask_change(Author::Human, change, "because", now()) {
            // Such as the role that everybody has at first.
            Err(EngineError::Refused(Refused::ChangeNothing)) => return Ok(()),
            id => id?,
        };
        let shown = engine.change_asked(id)?;
        let seen = engine.outcome(&shown)?.seen;
        engine.answer_change(id, true, &seen, now())
    };
    machine.hub.update(answer).unwrap();
}

/// Gives these agents their roles and a project, and turns tasks on.
fn set_up(machine: &Machine, agents: &[(&str, &[WorkRole])], project: &PlaneId) {
    for (agent, roles) in agents {
        let address = agent.parse().unwrap();
        let agent = |engine: &mut Engine| agent_ref(engine, &address);
        let agent = machine.hub.update(agent).unwrap();
        let patch = RoomPatch {
            roles: vec![AgentRoles {
                agent: agent.clone(),
                roles: roles.to_vec(),
            }],
            ..RoomPatch::default()
        };
        let set = |engine: &mut Engine| engine.set_room(Author::Human, patch, now());
        machine.hub.update(set).unwrap();
        let project = Some(ProjectRef {
            id: project.clone(),
            key: "SHOP".into(),
            review: None,
        });
        change(machine, Change::Work { agent, project });
    }
    change(machine, Change::RoomTasks { on: true });
}

/// `one` on alpha leads, `api` on beta works and `eye` there reviews. Messages
/// arrive without a question.
pub(super) async fn shop(timing: Timing) -> (Machine, Machine, FalsePlane) {
    let (a, b) = room(&Addresses::default(), timing).await;
    let plane = FalsePlane::start(&a, &b);
    give_project(&a, &b, project()).await;
    (a, b, plane)
}

/// The same machines and agents, without a project and without Plane.
pub(super) async fn room(addresses: &Addresses, timing: Timing) -> (Machine, Machine) {
    let mut both = [
        Machine::start(addresses, timing).await,
        Machine::start(addresses, timing).await,
    ];
    // Of two that can read Plane, the one with the lower id begins.
    both.sort_by_key(|machine| machine.hub.key.id());
    let [a, b] = both;
    let password = || Secret(PASSWORD.into());
    let create = Request::CreateRoom {
        room: "home".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Some(password()),
        another: false,
        pin: murmur_proto::FirstPin::None,
    };
    a.ask(create).await.unwrap();
    let Reply::Rooms { rooms, .. } = b.ask(Request::FindRooms).await.unwrap() else {
        panic!("no rooms");
    };
    let join = Request::Join {
        through: rooms[0].address,
        machine: "beta".parse().unwrap(),
        password: password(),
        room: None,
        another: false,
    };
    b.ask(join).await.unwrap();
    a.enable("s-one", "one").await;
    b.until("the lead", |status| status.lead.is_some()).await;
    b.enable("s-api", "api").await;
    b.enable("s-eye", "eye").await;
    a.until("all agents", |status| {
        let agents = status.machines.iter().map(|machine| machine.agents.len());
        agents.sum::<usize>() == 3
    })
    .await;
    a.policy("alpha", Policy::Auto);
    b.policy("beta", Policy::Auto);
    (a, b)
}

/// Tasks and a project of Plane for the two on beta.
pub(super) async fn give_project(a: &Machine, b: &Machine, project: PlaneId) {
    let agents: [(&str, &[WorkRole]); 2] = [
        ("api@beta", &[WorkRole::Worker]),
        ("eye@beta", &[WorkRole::Reviewer]),
    ];
    set_up(a, &agents, &project);
    let is_set = |status: &Status| {
        let settings = &status.settings;
        settings.tasks
            && settings
                .agents
                .iter()
                .filter(|one| one.project.is_some())
                .count()
                == 2
    };
    b.until("the project", is_set).await;
}
