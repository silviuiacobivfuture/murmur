//! Few and many agents, in one room and in eight, for the map; and moving them. The
//! tests of the window use this too.

use murmur_core::Label;
use murmur_proto::{
    AgentStatus, ArrangeAsk, ControlAsk, ControlReply, Failure, Reply, Request, RoomAgent,
    RoomInfo, RoomMachine, Status, WaitingChange,
};

use super::{data, people};

fn label(name: &str) -> Label {
    name.parse().unwrap()
}

const NAMES: [&str; 8] = [
    "api", "docs", "web", "tests", "search", "mail", "billing", "design",
];
const DOES: [&str; 4] = [
    "Fixing the login of the shop",
    "Reading the new tests",
    "Writing the install page",
    "Running all tests on Windows",
];
const ROOMS: [&str; 7] = [
    "office", "shop", "website", "client-a", "client-b", "lab", "archive",
];

fn look(at: usize) -> AgentStatus {
    match at % 7 {
        0 | 3 => AgentStatus::Working,
        6 => AgentStatus::Offline,
        _ => AgentStatus::Idle,
    }
}

/// `count` agents, as evenly as it goes on the machines that are there.
pub fn fill(status: &mut Status, count: usize) {
    let sample = status.machines[0].agents[0].clone();
    let machines = status.machines.len();
    for (place, machine) in status.machines.iter_mut().enumerate() {
        machine.agents = (0..count)
            .filter(|at| at % machines == place)
            .map(|at| {
                let mut agent = sample.clone();
                let name = NAMES[at % NAMES.len()];
                agent.name = label(&format!("{name}-{}", at + 1));
                agent.title = format!("{}{} {}", name[..1].to_uppercase(), &name[1..], at + 1);
                agent.status = look(at / machines + place);
                agent.activity = DOES[at % DOES.len()].into();
                agent
            })
            .collect();
    }
    status.settings.agents.clear();
    status.settings.lacks.clear();
    status.approvals.clear();
    status.questions.clear();
    status.lead = Some(
        format!("api-1@{}", status.machines[0].name)
            .parse()
            .unwrap(),
    );
}

/// Others see these, so they say no more than a daemon does.
fn members(status: &Status, room: usize) -> Vec<RoomMachine> {
    let machines = status.machines.iter().take(room % 4 + 1);
    let agents = |place: usize| {
        (0..(room * 3 + place) % 6).map(move |at| RoomAgent {
            name: label(&format!("{}-{at}", NAMES[(room + at) % NAMES.len()])),
            title: String::new(),
            status: look(at + room + place),
            is_stopped: room == 2 && at == 1,
            subagents: 0,
        })
    };
    machines
        .enumerate()
        .map(|(place, machine)| RoomMachine {
            id: machine.id,
            name: machine.name.clone(),
            is_this: machine.is_this,
            online: machine.online,
            is_foreign: false,
            human: None,
            agents: agents(place).collect(),
        })
        .collect()
}

pub fn rooms(status: &mut Status, count: usize) {
    let shown = RoomInfo {
        id: people::HOME.into(),
        name: label("home"),
        owner: Some(label("dan")),
        is_own: true,
        is_shown: true,
        has_page: true,
        has_plane: false,
        machines: status.machines.len(),
        online: 3,
        waiting: 0,
        agents: Vec::new(),
        pin_set: Some(false),
        is_ready: Some(true),
        brief: None,
        members: Vec::new(),
    };
    let others = ROOMS.iter().take(count - 1).enumerate();
    let others = others.map(|(place, name)| {
        let members = members(status, place);
        let is_own = place != 0;
        RoomInfo {
            id: format!("{:032x}", 0xffee_0000 + place),
            name: label(name),
            owner: Some(label(if is_own { "dan" } else { "ann" })),
            is_own,
            is_shown: false,
            has_page: false,
            has_plane: false,
            machines: members.len(),
            online: members.iter().filter(|one| one.online).count(),
            waiting: usize::from(place == 1) * 2,
            members,
            ..shown.clone()
        }
    });
    status.rooms = std::iter::once(shown.clone()).chain(others).collect();
}

/// So many messages wait for the Human, and nothing else.
pub fn ask(status: &mut Status, count: usize) {
    let sample = status.approvals[0].clone();
    status.approvals = (0..count)
        .map(|at| {
            let mut item = sample.clone();
            item.id.sequence += at as u64 * 1_000;
            item
        })
        .collect();
    status.changes.clear();
    status.questions.clear();
    status.dialogs.clear();
}

pub fn wait(status: &mut Status) {
    let away = status.machines.iter().find(|one| !one.online);
    let away = away.unwrap().name.clone();
    let failure = Failure {
        code: "agent.not_enabled".into(),
        message: "this agent is not in the room".into(),
        why: "its Claude left while the machine was off".into(),
        fix: "take the move back, or add the agent again".into(),
    };
    let states = [("design", false, None), ("docs", true, None)];
    let failed = ("nightly", false, Some(failure));
    let change = |(agent, needs_pin, problem): (&str, bool, Option<Failure>)| WaitingChange {
        id: format!("move-{agent}"),
        machine: away.clone(),
        room: None,
        change: Request::Arrange(ArrangeAsk::MoveAgent {
            agent: label(agent),
            to: format!("{:032x}", 0xffee_0001_u32),
        }),
        since: data::now() - 3 * 60 * data::MINUTE,
        needs_pin,
        problem,
    };
    status.waiting = states.into_iter().chain([failed]).map(change).collect();
}

pub fn is_move(request: &Request) -> bool {
    let change = match request {
        Request::Control(ControlAsk::TakeBack { .. }) => return true,
        Request::Control(ControlAsk::Do { change, .. }) => change,
        other => other,
    };
    matches!(change, Request::Arrange(ArrangeAsk::MoveAgent { .. }))
}

/// Moves an agent, as the daemon does it.
pub fn answer(request: &Request, status: &mut Status) -> Option<Reply> {
    let (machine, change) = match request {
        Request::Control(ControlAsk::TakeBack { id }) => {
            status.waiting.retain(|one| one.id != *id);
            return Some(Reply::Done);
        }
        Request::Control(ControlAsk::Do {
            machine, change, ..
        }) => (Some(machine.clone()), &**change),
        other => (None, other),
    };
    let Request::Arrange(ArrangeAsk::MoveAgent { agent, to }) = change else {
        return None;
    };
    let is_far = machine.is_some();
    let name = machine.unwrap_or_else(|| status.machines[0].name.clone());
    let there = status.machines.iter_mut().find(|one| one.name == name)?;
    if !there.online {
        status.waiting = vec![WaitingChange {
            id: "0a".into(),
            machine: name,
            room: None,
            change: change.clone(),
            since: data::now(),
            needs_pin: false,
            problem: None,
        }];
        let reply = ControlReply::Waits { id: "0a".into() };
        return Some(Reply::Control(reply));
    }
    let place = there.agents.iter().position(|one| one.name == *agent)?;
    let gone = there.agents.remove(place);
    let machine = there.id;
    let room = status.rooms.iter_mut().find(|room| room.id == *to)?;
    if room.members.is_empty() {
        room.members.push(RoomMachine {
            id: machine,
            name: name.clone(),
            is_this: true,
            online: true,
            is_foreign: false,
            human: None,
            agents: Vec::new(),
        });
    }
    let members = room.members.iter_mut().find(|one| one.id == machine)?;
    members.agents.push(RoomAgent {
        name: Label::clone(&gone.name),
        title: gone.title,
        status: gone.status,
        is_stopped: false,
        subagents: 0,
    });
    let done = ControlReply::Done {
        answer: Box::new(Reply::Done),
    };
    Some(if is_far {
        Reply::Control(done)
    } else {
        Reply::Done
    })
}
