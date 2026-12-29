//! Two machines with agents and a team.

use super::{super::give, *};

pub(super) fn project() -> PlaneId {
    PlaneId("11111111-0000-4000-8000-000000000001".into())
}

pub(super) fn team() -> Label {
    "shop".parse().unwrap()
}

/// What the Human changes in the team by themselves.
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

/// The team `shop` with these members, a project, and tasks on.
pub(super) fn set_team(machine: &Machine, members: &[(&str, &[TeamRole])]) {
    set_team_with(machine, members, project());
}

fn set_team_with(machine: &Machine, members: &[(&str, &[TeamRole])], project: PlaneId) {
    for (agent, roles) in members {
        let address = agent.parse().unwrap();
        let agent = |engine: &mut Engine| give::agent_ref(engine, &address);
        let agent = machine.hub.update(agent).unwrap();
        let member = Change::Member {
            team: team(),
            agent: agent.clone(),
            member: true,
            settings: vec![],
        };
        change(machine, member);
        let roles = roles.to_vec();
        let patch = TeamPatch {
            roles: vec![MemberRoles { agent, roles }],
            ..TeamPatch::default()
        };
        change(
            machine,
            Change::Team {
                team: team(),
                patch,
            },
        );
    }
    let project = Change::Project {
        team: team(),
        project,
        key: "SHOP".into(),
        on: true,
        review: None,
    };
    change(machine, project);
    let on = true;
    change(machine, Change::Tasks { team: team(), on });
}

/// `one` on alpha leads, `api` on beta works and `eye` there reviews. Messages
/// arrive without a question.
pub(super) async fn shop(timing: Timing) -> (Machine, Machine, FalsePlane) {
    let (a, b) = room(&Addresses::default(), timing).await;
    let plane = FalsePlane::start(&a, &b);
    make_team(&a, &b, project()).await;
    (a, b, plane)
}

/// The same machines and agents, without a team and without Plane.
pub(super) async fn room(addresses: &Addresses, timing: Timing) -> (Machine, Machine) {
    let a = Machine::start(addresses, timing).await;
    let b = Machine::start(addresses, timing).await;
    let password = || Secret(PASSWORD.into());
    let create = Request::CreateRoom {
        room: "home".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: password(),
        another: false,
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
    a.policy("alpha", Policy::Auto).await;
    b.policy("beta", Policy::Auto).await;
    (a, b)
}

/// The team of these three, with a project of Plane.
pub(super) async fn make_team(a: &Machine, b: &Machine, project: PlaneId) {
    let members: [(&str, &[TeamRole]); 3] = [
        ("one@alpha", &[]),
        ("api@beta", &[TeamRole::Worker]),
        ("eye@beta", &[TeamRole::Reviewer]),
    ];
    set_team_with(a, &members, project);
    let has_tasks = |status: &Status| {
        let mut teams = status.teams.iter();
        teams.any(|team| team.settings.as_ref().is_some_and(|of| of.tasks))
    };
    b.until("the team", has_tasks).await;
}
