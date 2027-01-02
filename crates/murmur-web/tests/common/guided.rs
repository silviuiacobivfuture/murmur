//! A room on its way to work, from an empty one on. Also used by the tests of the window,
//! so that both show the same.

use murmur_core::{Label, MachineId, Policy, PolicySource, Resolved};
use murmur_proto::{
    AgentInfo, AgentStatus, ClaudeThere, Facts, GuideFacts, Lack, MachineInfo, RoomInfo,
    RoomSettings, SetupState, Status, Step, Tools, Work, WorkRole,
};

/// Each has one more than the one before.
pub const STAGES: [&str; 5] = ["empty", "machines", "agents", "talk", "works"];

/// A machine that is in no room: the first one of the Human, one of several, and one that
/// is on no net.
pub const WITHOUT_ROOM: [&str; 3] = ["first", "another", "no net"];

fn label(text: &str) -> Label {
    text.parse().unwrap()
}

fn machine(id: u8, name: &str, claude: ClaudeThere, agents: &[&str]) -> MachineInfo {
    let policy = Resolved {
        policy: Policy::Ask,
        source: PolicySource::Default,
    };
    let agents = agents.iter().map(|name| AgentInfo {
        name: label(name),
        title: String::new(),
        status: AgentStatus::Idle,
        policy,
        folder: format!("~/code/{name}"),
        activity: String::new(),
        since: 1,
        joined: 0,
        hue: None,
    });
    MachineInfo {
        id: MachineId([id; 32]),
        name: label(name),
        is_this: id == 1,
        online: true,
        round_trip_micros: (id != 1).then_some(900),
        queued: 0,
        agents: agents.collect(),
        facts: Some(Facts {
            version: "0.6.0".into(),
            tools: Some(Tools {
                claude,
                keys: Some(id == 1),
            }),
            ..Facts::default()
        }),
        human: None,
        is_foreign: false,
    }
}

fn without_room(stage: &str, status: &mut Status) {
    let net = match stage {
        "no net" => SetupState::SignedOut,
        _ => SetupState::OnNet,
    };
    *status = Status {
        version: "0.6.0".into(),
        web: status.web.take(),
        phones: std::mem::take(&mut status.phones),
        guide: Some(GuideFacts {
            net: Some(net),
            net_name: (stage != "no net").then(|| "ann.example".into()),
            elsewhere: (stage == "another")
                .then(|| label("laptop"))
                .into_iter()
                .collect(),
            looked: stage != "no net",
            ..GuideFacts::default()
        }),
        ..Status::default()
    };
}

/// Puts the room at one of `STAGES`, or the machine at one of `WITHOUT_ROOM`.
pub fn play(stage: &str, status: &mut Status) -> bool {
    if WITHOUT_ROOM.contains(&stage) {
        without_room(stage, status);
        return true;
    }
    let Some(at) = STAGES.iter().position(|one| *one == stage) else {
        return false;
    };
    let [desk, laptop]: [&[&str]; 2] = if at < 2 {
        [&[], &[]]
    } else {
        [&["api"], &["web"]]
    };
    let mut machines = vec![machine(1, "desk", ClaudeThere::Ready, desk)];
    if at > 0 {
        machines.push(machine(2, "laptop", ClaudeThere::NoPlugin, laptop));
    }
    let agents = machines.iter().flat_map(|machine| {
        let agents = machine.agents.iter();
        agents.map(|agent| Work {
            agent: format!("{}@{}", agent.name, machine.name).parse().unwrap(),
            roles: if at > 2 {
                vec![WorkRole::Worker]
            } else {
                Vec::new()
            },
            project: None,
            counts: true,
        })
    });
    let settings = RoomSettings {
        agents: agents.collect(),
        lacks: if at < 3 {
            vec![Lack::Lead, Lack::Worker]
        } else {
            Vec::new()
        },
        approval: (at == 3).then_some(Policy::Ask),
        ..RoomSettings::default()
    };
    *status = Status {
        version: "0.6.0".into(),
        room: Some(label("home")),
        rooms: vec![RoomInfo {
            id: "00112233445566778899aabbccddeeff".into(),
            name: label("home"),
            owner: None,
            is_own: true,
            is_shown: true,
            has_page: true,
            has_plane: false,
            machines: machines.len(),
            online: machines.len(),
            waiting: 0,
            agents: Vec::new(),
            pin_set: Some(false),
            is_ready: Some(at > 2),
            brief: None,
            members: Vec::new(),
        }],
        machines,
        settings,
        lead: (at > 2).then(|| "api@desk".parse().unwrap()),
        web: status.web.take(),
        phones: std::mem::take(&mut status.phones),
        guide: Some(GuideFacts {
            talked: at > 3,
            hidden: false,
            skipped: Vec::<Step>::new(),
            net: Some(SetupState::OnNet),
            ..GuideFacts::default()
        }),
        ..Status::default()
    };
    true
}
