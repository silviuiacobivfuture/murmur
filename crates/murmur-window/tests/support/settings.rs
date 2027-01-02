//! What the agents of a room do, and in which projects.

use murmur_proto::{Lack, PlaneId, ProjectInfo, RoomSettings, Status, Work, WorkRole};

fn project(id: &str, key: &str, name: &str) -> ProjectInfo {
    ProjectInfo {
        missing: Vec::new(),
        off: Vec::new(),
        program: None,
        level: murmur_proto::Level::default(),
        id: PlaneId(id.into()),
        key: key.into(),
        name: name.into(),
        review: None,
        open: 0,
    }
}

/// Three agents of the website, one of the shop, and two without a project.
pub fn busy() -> RoomSettings {
    use WorkRole::{Reviewer, Worker};
    let work = |agent: &str, roles: &[WorkRole], project: Option<&str>| Work {
        agent: agent.parse().unwrap(),
        roles: roles.to_vec(),
        project: project.map(Into::into),
        counts: true,
    };
    RoomSettings {
        agents: vec![
            work("api-refactor@desk", &[], None),
            work("docs@desk", &[], None),
            work("reviewer@desk", &[Reviewer], Some("WEB")),
            work("release@build-box", &[Worker], Some("SHOP")),
            work("design-tokens@laptop", &[Worker], Some("WEB")),
            work("frontend@laptop", &[Worker], Some("WEB")),
        ],
        projects: vec![
            project("p1", "SHOP", "Shop"),
            project("p2", "WEB", "Website"),
        ],
        lacks: vec![Lack::Lead],
        ..RoomSettings::default()
    }
}

/// Only agents of this Human have roles and a project here.
pub fn own_only(status: &mut Status) {
    let machines = &status.machines;
    let is_own = |one: &Work| {
        let mut machines = machines.iter().filter(|machine| !machine.is_foreign);
        let machine = machines.find(|machine| machine.name == one.agent.machine);
        machine.is_some_and(|m| m.agents.iter().any(|agent| agent.name == one.agent.agent))
    };
    status.settings.agents.retain(is_own);
    let agents = &status.settings.agents;
    let has_agent = |project: &ProjectInfo| {
        agents
            .iter()
            .any(|a| a.project.as_ref() == Some(&project.key))
    };
    status.settings.projects.retain(has_agent);
}
