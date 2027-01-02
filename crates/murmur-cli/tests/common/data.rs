//! A made-up room: desk is this machine, laptop is offline.

use murmur_core::{Label, MachineId, Policy, PolicySource, Resolved, Timestamp};
use murmur_proto::{
    AgentInfo, AgentStatus, Attachment, Delivery, EntryId, Event, Failure, Item, MachineInfo,
    Message, PageInfo, PageMachine, PlaneId, ProjectInfo, Reply, Request, Roles, RoomSettings,
    Sender, Status, Work, WorkRole,
};

pub const NOW: u64 = 1_798_034_400_000;
pub const DESK: MachineId = MachineId([0xaa; 32]);
pub const LAPTOP: MachineId = MachineId([0xbb; 32]);

pub fn label(text: &str) -> Label {
    text.parse().unwrap()
}

pub fn refuse(code: &str) -> Reply {
    Reply::Failed(Failure {
        code: code.into(),
        message: "it was refused".into(),
        why: "a reason".into(),
        fix: "a fix".into(),
    })
}

pub fn agent(name: &str, title: &str, status: AgentStatus, activity: &str) -> AgentInfo {
    AgentInfo {
        name: label(name),
        title: title.into(),
        status,
        policy: Resolved {
            policy: Policy::Ask,
            source: PolicySource::Default,
        },
        folder: "/work/project".into(),
        activity: activity.into(),
        since: NOW - 190_000,
        joined: 0,
        hue: None,
    }
}

pub fn machine(name: &str, id: MachineId, online: bool, agents: Vec<AgentInfo>) -> MachineInfo {
    MachineInfo {
        human: None,
        is_foreign: false,
        id,
        name: label(name),
        is_this: id == DESK,
        online,
        round_trip_micros: online.then_some(4_200),
        queued: u32::from(!online) * 2,
        agents,
        facts: None,
    }
}

pub fn empty() -> Status {
    Status {
        version: env!("CARGO_PKG_VERSION").into(),
        room: None,
        machines: Vec::new(),
        approvals: Vec::new(),
        transfers: Vec::new(),
        web: None,
        phones: Vec::new(),
        devices: Vec::new(),
        pin_set: false,
        problems: Vec::new(),
        lead: None,
        questions: vec![],
        popups: Default::default(),
        fast_sending: false,
        net: None,
        visits: Vec::new(),
        rooms: Vec::new(),
        humans: Vec::new(),
        invitations: Vec::new(),
        paste: None,
        roles: murmur_proto::Roles::default(),
        role_requests: Vec::new(),
        dialogs: Vec::new(),
        ..Status::default()
    }
}

/// builder and reviewer work in the project SHOP, and notes in none.
fn settings() -> RoomSettings {
    let work = |agent: &str, roles: &[WorkRole], project: Option<&str>| Work {
        agent: agent.parse().unwrap(),
        roles: roles.to_vec(),
        project: project.map(str::to_owned),
        counts: true,
    };
    RoomSettings {
        agents: vec![
            work("builder@desk", &[WorkRole::Worker], Some("SHOP")),
            work("notes@desk", &[], None),
            work("reviewer@laptop", &[WorkRole::Reviewer], Some("SHOP")),
        ],
        projects: vec![ProjectInfo {
            missing: Vec::new(),
            off: Vec::new(),
            program: None,
            level: murmur_proto::Level::default(),
            id: PlaneId("id of SHOP".into()),
            key: "SHOP".into(),
            name: "The shop".into(),
            review: Some("Checking".into()),
            open: 3,
        }],
        ..RoomSettings::default()
    }
}

pub fn status() -> Status {
    Status {
        room: Some(label("home")),
        machines: vec![
            machine(
                "desk",
                DESK,
                true,
                vec![
                    agent(
                        "builder",
                        "Build the parser",
                        AgentStatus::Working,
                        "Running tests",
                    ),
                    agent("notes", "", AgentStatus::Idle, "Wrote the summary"),
                ],
            ),
            machine(
                "laptop",
                LAPTOP,
                false,
                vec![agent("reviewer", "Review", AgentStatus::Working, "Reading")],
            ),
        ],
        settings: settings(),
        approvals: vec![message(7, "Please run the \x1b[31mdeploy\x1b[0m script")],
        ..empty()
    }
}

/// The page is served by this one of desk, which is this machine, and laptop.
pub fn page(name: &str) -> PageInfo {
    let machine = |name: &str, url: &str| PageMachine {
        name: label(name),
        is_this: name == "desk",
        online: true,
        url: Some(url.into()),
        able: true,
        never: false,
    };
    PageInfo {
        on: true,
        machine: Some(label(name)),
        is_here: name == "desk",
        since: Some(NOW - 3_600_000),
        picked: None,
        machines: vec![
            machine("desk", "http://100.64.0.1:47801/"),
            machine("laptop", "http://100.64.0.2:47801/"),
        ],
        new: Vec::new(),
    }
}

/// Both machines are there, and desk serves the page.
pub fn with_roles() -> Status {
    let mut state = status();
    state.machines[1].online = true;
    state.web = Some("https://desk.example.ts.net:47801".into());
    state.roles = Roles {
        page: Some(page("desk")),
        ..Roles::default()
    };
    state
}

pub fn item(sequence: u64, event: Event, state: Option<Delivery>) -> Item {
    Item {
        id: EntryId {
            author: LAPTOP,
            sequence,
        },
        machine: label("laptop"),
        timestamp: Timestamp {
            millis: NOW - 600_000 + sequence * 1000,
            counter: 0,
        },
        event,
        state,
        reason: None,
        other_human: None,
        by_murmur: false,
        taken_back: false,
        by_guest: None,
    }
}

/// From reviewer@laptop to builder@desk, waiting for approval.
pub fn message(sequence: u64, text: &str) -> Item {
    let message = Message {
        from: Sender::Agent(label("reviewer")),
        to: "builder@desk".parse().unwrap(),
        machine: DESK,
        group: None,
        text: text.into(),
        attachments: Vec::new(),
        reply_to: None,
        hops: 1,
    };
    item(
        sequence,
        Event::Message(message),
        Some(Delivery::AwaitingApproval),
    )
}

pub fn file(hash: u8, name: &str) -> Attachment {
    Attachment {
        hash: [hash; 32],
        size: 1_400_000,
        name: name.into(),
        media_type: "image/png".into(),
    }
}

/// Answers reads from fixed data and everything else with success.
pub fn daemon(status: Status, items: Vec<Item>) -> impl FnMut(&Request) -> Reply + Send {
    move |request| match request {
        Request::Status => Reply::Status(status.clone()),
        Request::History { before, limit, .. } => Reply::Items {
            items: items
                .iter()
                .filter(|item| before.is_none_or(|before| item.timestamp < before))
                .take((*limit).into())
                .cloned()
                .collect(),
        },
        // As the real one does, and not `Done`.
        Request::Send { .. } => Reply::Sent { messages: vec![] },
        _ => Reply::Done,
    }
}
