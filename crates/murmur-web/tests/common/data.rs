//! A believable session: four machines, one of them asleep.

use std::time::{SystemTime, UNIX_EPOCH};

use murmur_core::{Address, Label, MachineId, Policy, PolicySource, Resolved, Timestamp};
use murmur_proto::{
    AgentInfo, AgentStatus, Attachment, Delivery, Direction, EntryId, Event, Item, MachineInfo,
    Message, Moving, Sender, Status, TeamInfo, Transfer,
};

use super::World;

pub const MINUTE: u64 = 60_000;
/// The size of the file whose hash is all `cd`.
pub const LARGE: usize = 64 * 1024 * 1024;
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

/// The content of a received file, by its hash.
pub fn file(hash: &[u8; 32]) -> (&'static str, Vec<u8>) {
    if *hash == [0xcd; 32] {
        return ("large.bin", vec![7; LARGE]);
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
        facts: None,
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
            team: None,
            text: text.into(),
            attachments: Vec::new(),
            reply_to: None,
            hops: 2,
        }),
        state: Some(Delivery::AwaitingApproval),
        reason: None,
    }
}

pub fn event(n: u64, author: (u8, &str), minutes: u64, event: Event) -> Item {
    let mut item = message(n, (author.0, author.1, ""), (1, "a@b"), minutes, "");
    (item.event, item.state) = (event, None);
    item
}

pub fn transfer(done: u64) -> Transfer {
    Transfer {
        picture: None,
        id: 71,
        direction: Direction::Receiving,
        what: Moving::File,
        machine: label("build-box"),
        name: "murmur-0.1.0-x86_64.tar.zst".into(),
        done,
        total: 48_300_000,
        failed: false,
    }
}

pub fn set_team(status: &mut Status, team: &Label, agent: &Address, member: bool) {
    let known = status.teams.iter().any(|t| t.name == *team);
    if member && !known {
        status.teams.push(TeamInfo {
            name: team.clone(),
            members: Vec::new(),
        });
    }
    for found in status.teams.iter_mut().filter(|t| t.name == *team) {
        found.members.retain(|m| m != agent);
        if member {
            found.members.push(agent.clone());
        }
    }
    status.teams.retain(|t| !t.members.is_empty());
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
    let teams = [
        ("frontend", vec!["docs@laptop", "design@studio"]),
        (
            "release",
            vec![
                "release-notes@station",
                "nightly@build-box",
                "bench@build-box",
            ],
        ),
    ];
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
            Event::TeamChanged {
                team: label("release"),
                machine: id(2),
                agent: label("bench"),
                member: true,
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
            session: Some(label("home")),
            machines,
            teams: teams
                .into_iter()
                .map(|(name, members)| TeamInfo {
                    name: label(name),
                    members: members.iter().map(|m| m.parse().unwrap()).collect(),
                })
                .collect(),
            approvals: vec![first, second],
            transfers: vec![transfer(30_100_000)],
            web: None,
            phones: Vec::new(),
            pin_set: false,
            problems: Vec::new(),
            orchestrator: None,
            questions: vec![],
            popups: Default::default(),
            fast_sending: false,
            net: None,
            visits: Vec::new(),
        },
        history,
        asked: Vec::new(),
        pin: None,
        storage: super::storage(),
        taken: Vec::new(),
        refuse: None,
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

pub const PASSWORD: &str = "correct horse battery";

/// The session is on `home`, where this machine is not.
pub fn nets() -> murmur_proto::Nets {
    let net = |name: &str, machines: &[&str]| murmur_proto::NetInfo {
        name: name.parse().unwrap(),
        id: murmur_proto::NetId {
            server: format!("https://{name}.example"),
            tailnet: format!("{name}.net"),
        },
        machines: machines.iter().map(|name| name.parse().unwrap()).collect(),
    };
    let trusted = vec![net("home", &["desk"]), net("work", &["desk"])];
    murmur_proto::Nets {
        session: Some("home".parse().unwrap()),
        active: Some(trusted[1].id.clone()),
        found: Vec::new(),
        trusted,
    }
}
