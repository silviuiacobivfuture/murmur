//! A believable room: four machines, one of them asleep.

use std::time::{SystemTime, UNIX_EPOCH};

use murmur_core::{Label, MachineId, Policy, PolicySource, Resolved, Timestamp};
use murmur_proto::{
    AgentInfo, AgentStatus, Attachment, Delivery, EntryId, Event, Item, MachineInfo, Message,
    PlaneId, ProjectInfo, RoomSettings, Sender, Status, Work, WorkRole,
};

use super::World;

pub const MINUTE: u64 = 60_000;
/// The size of the file whose hash is all `cd`.
pub const LARGE: usize = 64 * 1024 * 1024;
#[path = "../../../murmur-view/src/samples.rs"]
pub mod samples;
pub const LOG_HASH: [u8; 32] = [0xab; 32];

pub fn now() -> u64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    elapsed.as_millis().try_into().unwrap()
}

pub fn id(n: u8) -> MachineId {
    MachineId([n; 32])
}

pub fn label(text: &str) -> Label {
    text.parse().unwrap()
}

pub fn save(hash: &[u8; 32], folder: &std::path::Path) -> murmur_proto::Reply {
    let (name, content) = file(hash);
    std::fs::write(folder.join(name), content).unwrap();
    let path = folder.join(name);
    murmur_proto::Reply::Saved { path }
}

/// The content of a received file, by its hash.
pub fn file(hash: &[u8; 32]) -> (&'static str, Vec<u8>) {
    if *hash == [0xcd; 32] {
        return ("large.bin", vec![7; LARGE]);
    }
    if *hash == [0xa1; 32] {
        return ("plan.pdf", samples::pdf(2, 200.0, 100.0));
    }
    assert_eq!(*hash, LOG_HASH, "unknown file");
    (
        "bench results <1>.html",
        b"<script>bad()</script>".repeat(20_000),
    )
}

fn agent(name: &str, title: &str, status: AgentStatus, minutes: u64, activity: &str) -> AgentInfo {
    AgentInfo {
        name: label(name),
        title: title.into(),
        status,
        policy: Resolved {
            policy: Policy::Ask,
            source: PolicySource::Default,
        },
        folder: format!("~/code/{name}"),
        activity: activity.into(),
        since: now() - minutes * MINUTE,
    }
}

fn machine(n: u8, name: &str, online: bool, agents: Vec<AgentInfo>) -> MachineInfo {
    MachineInfo {
        id: id(n),
        name: label(name),
        is_this: n == 1,
        online,
        round_trip_micros: (online && n != 1).then_some(u64::from(n) * 6_100),
        queued: if online { 0 } else { 2 },
        agents,
        facts: Some(super::machines::present()),
        human: None,
        is_foreign: false,
    }
}

pub fn message(n: u64, from: (u8, &str, &str), to: (u8, &str), minutes: u64, text: &str) -> Item {
    let (author, author_name, sender) = from;
    Item {
        id: EntryId {
            author: id(author),
            sequence: n,
        },
        machine: label(author_name),
        timestamp: Timestamp {
            millis: now() - minutes * MINUTE,
            counter: 0,
        },
        event: Event::Message(Message {
            from: if sender.is_empty() {
                Sender::User
            } else {
                Sender::Agent(label(sender))
            },
            to: to.1.parse().unwrap(),
            machine: id(to.0),
            group: None,
            text: text.into(),
            attachments: Vec::new(),
            reply_to: None,
            hops: 2,
        }),
        state: Some(Delivery::AwaitingApproval),
        reason: None,
        other_human: None,
        by_murmur: false,
        taken_back: false,
    }
}

pub fn event(n: u64, author: (u8, &str), minutes: u64, event: Event) -> Item {
    let mut item = message(n, (author.0, author.1, ""), (1, "a@b"), minutes, "");
    (item.event, item.state) = (event, None);
    item
}

pub fn project(id: &str, key: &str, name: &str, open: usize) -> ProjectInfo {
    ProjectInfo {
        program: None,
        level: murmur_proto::Level::default(),
        id: PlaneId(id.into()),
        key: key.into(),
        name: name.into(),
        review: Some("In Review".into()),
        open,
    }
}

fn settings() -> RoomSettings {
    use WorkRole::{Reviewer, Worker};
    let agents = [
        ("docs@laptop", Worker, Some("WEB")),
        ("design@studio", Reviewer, Some("WEB")),
        ("release-notes@station", Worker, Some("SHOP")),
        ("nightly@build-box", Worker, Some("SHOP")),
        ("bench@build-box", Reviewer, Some("SHOP")),
        ("api-review@station", Worker, None),
    ];
    let work = |(agent, role, project): (&str, _, Option<&str>)| Work {
        agent: agent.parse().unwrap(),
        roles: vec![role],
        project: project.map(Into::into),
        counts: true,
    };
    RoomSettings {
        agents: agents.into_iter().map(work).collect(),
        projects: vec![
            project("p1", "SHOP", "Shop", 0),
            project("p2", "WEB", "Website", 0),
        ],
        lacks: vec![murmur_proto::Lack::Lead],
        ..RoomSettings::default()
    }
}

pub fn world() -> World {
    use AgentStatus::{Idle, Offline, Working};
    let mut reviewer = agent(
        "api-review",
        "API review",
        Working,
        47,
        "Checking that every handler in routes.rs returns the documented error codes, then writing up what differs",
    );
    reviewer.policy = Resolved {
        policy: Policy::Auto,
        source: PolicySource::Agent,
    };
    let machines = vec![
        machine(
            1,
            "station",
            true,
            vec![
                reviewer,
                agent(
                    "release-notes",
                    "Release notes for 0.1",
                    Idle,
                    12,
                    "Drafted the changelog. Two entries need a decision.",
                ),
            ],
        ),
        machine(
            2,
            "build-box",
            true,
            vec![
                agent(
                    "nightly",
                    "",
                    Working,
                    184,
                    "Running the cross-compile matrix: 7 of 12 targets done",
                ),
                agent(
                    "bench",
                    "Benchmarks",
                    Working,
                    3,
                    "Comparing QUIC stream limits against the baseline",
                ),
                agent(
                    "flaky-hunt",
                    "Flaky test hunt",
                    Offline,
                    1_500,
                    "Bisecting the resume test",
                ),
            ],
        ),
        machine(
            3,
            "laptop",
            true,
            vec![agent("docs", "Docs", Idle, 66, "Finished the install page")],
        ),
        machine(
            4,
            "studio",
            false,
            vec![agent(
                "design",
                "Icon and window design",
                Working,
                340,
                "Exporting icons",
            )],
        ),
    ];
    let mut first = message(
        41,
        (2, "build-box", "bench"),
        (1, "release-notes@station"),
        6,
        "The new stream limit is 18% faster on large files and no slower on small ones. Can you add it to the 0.1 notes? Numbers are attached.",
    );
    if let Event::Message(message) = &mut first.event {
        message.attachments.push(Attachment {
            hash: LOG_HASH,
            size: 440_000,
            name: "bench results <1>.html".into(),
            media_type: "text/html".into(),
        });
    }
    let second = message(
        17,
        (3, "laptop", "docs"),
        (4, "design@studio"),
        52,
        "The install page needs a dark version of the wire diagram. Same size as the light one, please.",
    );
    let mut delivered = message(
        16,
        (1, "station", ""),
        (2, "nightly@build-box"),
        190,
        "Please run the full matrix tonight, and stop if more than one target fails.",
    );
    delivered.state = Some(Delivery::Delivered);
    let mut rejected = message(
        39,
        (2, "build-box", "nightly"),
        (3, "docs@laptop"),
        1_460,
        "<img src=x onerror=alert(1)> Is \u{202e}gnihtyna\u{202c} still using the old target list?",
    );
    rejected.state = Some(Delivery::Rejected);
    let mut history = vec![
        first.clone(),
        second.clone(),
        delivered,
        rejected,
        event(
            43,
            (3, "laptop"),
            30,
            Event::ClipText("cargo test -p murmur-net -- --nocapture resume_after_sleep".into()),
        ),
        event(
            15,
            (1, "station"),
            200,
            Event::PolicySet {
                machine: id(1),
                agent: Some(label("api-review")),
                policy: Some(Policy::Auto),
            },
        ),
        event(
            14,
            (3, "laptop"),
            1_500,
            Event::Decision {
                message: EntryId {
                    author: id(2),
                    sequence: 39,
                },
                allow: false,
            },
        ),
        event(
            13,
            (1, "station"),
            1_600,
            Event::AgentDismissed {
                machine: id(2),
                agent: label("bench"),
            },
        ),
        event(
            12,
            (1, "station"),
            1_700,
            Event::MachineRenamed {
                machine: id(2),
                name: label("build-box"),
            },
        ),
        event(
            11,
            (1, "station"),
            2_900,
            Event::MachineJoined {
                machine: id(4),
                name: label("studio"),
            },
        ),
    ];
    for n in 0..90 {
        let mut item = message(
            100 + n,
            (3, "laptop", "docs"),
            (1, "release-notes@station"),
            3_000 + n * 7,
            &format!("Earlier note {n}"),
        );
        item.state = Some(Delivery::Delivered);
        history.push(item);
    }
    history.sort_by_key(|item| std::cmp::Reverse(item.timestamp));
    World {
        status: Status {
            version: "0.1.0".into(),
            room: Some(label("home")),
            machines,
            settings: settings(),
            approvals: vec![first, second],
            transfers: vec![super::chat::transfer(30_100_000)],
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
            humans: vec![],
            invitations: vec![],
            paste: None,
            roles: murmur_proto::Roles::default(),
            role_requests: Vec::new(),
            dialogs: Vec::new(),
            ..Status::default()
        },
        history,
        asked: Vec::new(),
        pin: None,
        storage: super::nets::storage(),
        taken: Vec::new(),
        refuse: None,
        elsewhere: Vec::new(),
        work: super::work::Work::default(),
        defaults: (None, None),
        router: Default::default(),
        starting: super::starts::Starting::on("station"),
    }
}

/// One white pixel.
pub fn picture() -> murmur_proto::Picture {
    murmur_proto::Picture {
        width: 1,
        height: 1,
        data: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAG7buVgAAAABJRU5ErkJggg==".into(),
    }
}
