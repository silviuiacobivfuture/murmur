//! Machines, agents and messages as they look in a real room.

use std::time::{SystemTime, UNIX_EPOCH};

use murmur_core::{MachineId, Policy, PolicySource, Resolved, Timestamp};
use murmur_proto::{
    AgentInfo, AgentStatus, Attachment, Delivery, EntryId, Event, Failure, Item, Lack, MachineInfo,
    Message, RoomSettings, Sender, Status,
};

use super::{
    State,
    past::{history, transfers},
    settings,
};

pub const DESK: MachineId = MachineId([1; 32]);
pub const LAPTOP: MachineId = MachineId([2; 32]);
pub const BUILD: MachineId = MachineId([3; 32]);
pub const MINUTE: u64 = 60_000;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

pub fn label(name: &str) -> murmur_core::Label {
    name.parse().unwrap()
}

pub fn failure(code: &str, message: &str, why: &str, fix: &str) -> Failure {
    Failure {
        code: code.into(),
        message: message.into(),
        why: why.into(),
        fix: fix.into(),
    }
}

pub fn file(name: &str, size: u64) -> Attachment {
    let mut hash = [0; 32];
    for (index, byte) in name.bytes().enumerate() {
        hash[index % 32] ^= byte;
    }
    Attachment {
        hash,
        size,
        name: name.into(),
        media_type: if name.ends_with(".png") {
            "image/png"
        } else {
            "text/plain"
        }
        .into(),
    }
}

fn agent(
    name: &str,
    title: &str,
    status: AgentStatus,
    policy: (Policy, PolicySource),
    activity: &str,
    minutes: u64,
) -> AgentInfo {
    AgentInfo {
        name: name.parse().unwrap(),
        title: title.into(),
        status,
        policy: Resolved {
            policy: policy.0,
            source: policy.1,
        },
        folder: format!("/home/dev/projects/{name}"),
        activity: activity.into(),
        since: now() - minutes * MINUTE,
        joined: 0,
        hue: None,
    }
}

fn machine(id: MachineId, name: &str, online: bool, agents: Vec<AgentInfo>) -> MachineInfo {
    MachineInfo {
        id,
        name: name.parse().unwrap(),
        is_this: id == DESK,
        online,
        round_trip_micros: (online && id != DESK).then_some(3_400),
        queued: if online { 0 } else { 3 },
        agents,
        facts: Some(murmur_proto::Facts {
            version: env!("CARGO_PKG_VERSION").into(),
            ..Default::default()
        }),
        human: None,
        is_foreign: false,
    }
}

pub fn item(author: MachineId, machine: &str, n: u64, ago: u64, event: Event) -> Item {
    Item {
        id: EntryId {
            author,
            sequence: n,
        },
        machine: machine.parse().unwrap(),
        timestamp: Timestamp {
            millis: now() - ago,
            counter: 0,
        },
        event,
        state: None,
        reason: None,
        other_human: None,
        by_murmur: false,
        taken_back: false,
        by_guest: None,
    }
}

pub struct Letter<'a> {
    pub from: Option<&'a str>,
    pub on: &'a str,
    pub to: &'a str,
    pub group: Option<&'a str>,
    pub text: &'a str,
    pub state: Delivery,
}

pub fn letter(n: u64, ago: u64, letter: &Letter) -> Item {
    let id = |name: &str| match name {
        "desk" => DESK,
        "laptop" => LAPTOP,
        _ => BUILD,
    };
    let to: murmur_core::Address = letter.to.parse().unwrap();
    let message = Message {
        from: letter
            .from
            .map_or(Sender::User, |name| Sender::Agent(name.parse().unwrap())),
        machine: id(to.machine.as_str()),
        to,
        group: letter.group.map(|group| group.parse().unwrap()),
        text: letter.text.into(),
        attachments: vec![],
        reply_to: None,
        hops: 1,
    };
    let mut item = item(id(letter.on), letter.on, n, ago, Event::Message(message));
    item.state = Some(letter.state);
    item
}

pub fn empty() -> State {
    State {
        status: Status {
            version: "0.1.0".into(),
            room: Some("home".parse().unwrap()),
            machines: vec![machine(DESK, "desk", true, vec![])],
            teams: [],
            approvals: vec![],
            transfers: vec![],
            web: None,
            phones: vec![],
            devices: vec![],
            pin_set: false,
            problems: vec![],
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
            dialogs: Vec::new(),
            settings: RoomSettings {
                lacks: vec![Lack::Lead, Lack::Worker],
                ..RoomSettings::default()
            },
            ..Status::default()
        },
        history: vec![],
        pin: None,
        refuse: None,
        seen: vec![],
        elsewhere: vec![],
        read: vec![],
        work: super::work::Work::default(),
        defaults: super::defaults::Kept::default(),
        login: Default::default(),
        rounds: 0,
        routing: Default::default(),
        logs: Default::default(),
        shares: Default::default(),
        persons: Default::default(),
        starting: super::starts::Starting::on("desk"),
    }
}

fn agents() -> Vec<MachineInfo> {
    use AgentStatus::{Idle, Offline, Working};
    use PolicySource::{Agent, Default, Machine};
    vec![
        machine(
            DESK,
            "desk",
            true,
            vec![
                agent(
                    "api-refactor",
                    "API refactor",
                    Working,
                    (Policy::Ask, Default),
                    "Splitting the login handler into smaller modules",
                    12,
                ),
                agent(
                    "reviewer",
                    "Code reviewer",
                    Idle,
                    (Policy::Auto, Agent),
                    "Reviewed 14 files and left 3 comments",
                    48,
                ),
                agent(
                    "docs",
                    "",
                    Offline,
                    (Policy::Inbox, Agent),
                    "Finished the install guide",
                    1_500,
                ),
            ],
        ),
        machine(
            LAPTOP,
            "laptop",
            true,
            vec![
                agent(
                    "frontend",
                    "Frontend: settings page",
                    Working,
                    (Policy::Ask, Machine),
                    "Running the browser tests for the settings page after the layout change",
                    3,
                ),
                agent(
                    "design-tokens",
                    "Design tokens",
                    Idle,
                    (Policy::Ask, Machine),
                    "",
                    95,
                ),
            ],
        ),
        machine(
            BUILD,
            "build-box",
            false,
            vec![agent(
                "release",
                "Release builds",
                Working,
                (Policy::Block, Agent),
                "Building the 0.9.2 packages",
                200,
            )],
        ),
    ]
}

/// A room in the middle of a working day.
pub fn busy() -> State {
    let mut state = empty();
    state.status.machines = agents();
    state.status.settings = settings::busy();
    let mut first = letter(
        901,
        2 * MINUTE,
        &Letter {
            from: Some("frontend"),
            on: "laptop",
            to: "api-refactor@desk",
            group: None,
            text: "The settings page needs one more field in GET /v1/login: `expires_at`, as Unix \
               milliseconds.\n\nCould you add it next to `created_at`? I attached the failing \
               test and a screenshot of what the page shows without it.",
            state: Delivery::AwaitingApproval,
        },
    );
    if let Event::Message(message) = &mut first.event {
        message.attachments = vec![file("login.test.ts", 4_310), file("settings.png", 184_000)];
    }
    let mut second = letter(
        902,
        7 * MINUTE,
        &Letter {
            from: Some("reviewer"),
            on: "desk",
            to: "design-tokens@laptop",
            group: Some("web"),
            text: "Two greys are nearly identical. Please merge gray-450 into gray-400.",
            state: Delivery::AwaitingApproval,
        },
    );
    if let Event::Message(message) = &mut second.event {
        message.hops = 16;
    }
    state.status.approvals = vec![first.clone(), second.clone()];
    state.status.transfers = transfers();
    state.status.phones = vec!["pixel-9".parse().unwrap()];
    state.status.web = Some("https://desk.tail1234.ts.net:8443".into());
    state.history = history(vec![first, second]);
    state
}

/// Red at the top and blue at the bottom.
pub fn picture() -> murmur_proto::Picture {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    let (width, height) = (480, 300);
    let picture = image::RgbImage::from_fn(width, height, |x, y| {
        let shade = |value: u32, of: u32| (value * 200 / of) as u8;
        image::Rgb([
            230 - shade(y, height),
            90 + shade(x, width) / 3,
            50 + shade(y, height),
        ])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    murmur_proto::Picture {
        width,
        height,
        data: BASE64_STANDARD.encode(png.into_inner()),
    }
}

pub fn storage() -> murmur_proto::Storage {
    murmur_proto::Storage {
        kept: 1240,
        bytes: 18_400_000,
        disk_free: 249_100_000_000,
        disk_total: 501_900_000_000,
        limits: murmur_proto::Limits {
            messages: Some(1000),
            clips: Some(1000),
            bytes: Some(1_000_000_000),
        },
        received: 2_300_000_000,
        files: murmur_proto::FileLimits::default(),
    }
}

pub const PASSWORD: &str = "correct horse battery";

/// The room is on `home`, where this machine is not.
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
        room: Some("home".parse().unwrap()),
        active: Some(trusted[1].id.clone()),
        found: Vec::new(),
        trusted,
    }
}
