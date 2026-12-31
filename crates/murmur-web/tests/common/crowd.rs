//! Few and many agents, in one room and in eight, for the map; and moving them.

use murmur_core::Label;
use murmur_proto::{
    AgentStatus, ArrangeAsk, ControlAsk, ControlReply, Delivery, Failure, Reply, Request,
    RoomAgent, RoomInfo, RoomMachine, Status, WaitingChange,
};

use super::{
    World,
    data::{self, id, label},
    people,
};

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
fn fill(status: &mut Status, count: usize) {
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

fn rooms(world: &mut World, count: usize) {
    let shown = RoomInfo {
        id: people::HOME.into(),
        name: label("home"),
        owner: Some(label("dan")),
        is_own: true,
        is_shown: true,
        has_page: true,
        machines: world.status.machines.len(),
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
        let members = members(&world.status, place);
        let is_own = place != 0;
        RoomInfo {
            id: format!("{:032x}", 0xffee_0000 + place),
            name: label(name),
            owner: Some(label(if is_own { "dan" } else { "ann" })),
            is_own,
            is_shown: false,
            has_page: false,
            machines: members.len(),
            online: members.iter().filter(|one| one.online).count(),
            waiting: usize::from(place == 1) * 2,
            members,
            ..shown.clone()
        }
    });
    world.status.rooms = std::iter::once(shown.clone()).chain(others).collect();
}

/// One agent told another one something, just now.
pub fn talk(world: &mut World, from: (usize, usize), to: (usize, usize), minutes: u64) {
    let machines = &world.status.machines;
    let (author, receiver) = (&machines[from.0], &machines[to.0]);
    let number = 5000 + u64::try_from(world.history.len()).unwrap();
    let to = format!("{}@{}", receiver.agents[to.1].name, receiver.name);
    let sender = author.agents[from.1].name.clone();
    let mut item = data::message(
        number,
        (author.id.0[0], author.name.as_str(), sender.as_str()),
        (receiver.id.0[0], &to),
        minutes,
        "The new build is ready. Can you look at the first page?",
    );
    item.state = Some(Delivery::Delivered);
    world.history.insert(0, item);
}

fn wait(world: &mut World) {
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
        machine: label("studio"),
        room: None,
        change: Request::Arrange(ArrangeAsk::MoveAgent {
            agent: label(agent),
            to: format!("{:032x}", 0xffee_0001_u32),
        }),
        since: data::now() - 3 * 60 * data::MINUTE,
        needs_pin,
        problem,
    };
    world.status.waiting = states.into_iter().chain([failed]).map(change).collect();
}

pub fn play(command: &str, world: &mut World) -> bool {
    let Some(scene) = command.strip_prefix("map ") else {
        return false;
    };
    let words: Vec<_> = scene.split(' ').collect();
    match words[..] {
        ["agents", count] => {
            let count = count.parse().unwrap();
            if count < 4 {
                world.status.machines.truncate(1);
            }
            fill(&mut world.status, count);
        }
        ["rooms", count] => rooms(world, count.parse().unwrap()),
        ["talk"] => talk(world, (2, 0), (0, 0), 0),
        ["talks"] => {
            for (from, to, minutes) in [
                ((0, 0), (1, 0), 1),
                ((1, 1), (0, 1), 2),
                ((2, 0), (1, 2), 3),
                ((0, 1), (0, 0), 3),
            ] {
                talk(world, from, to, minutes);
            }
        }
        ["lead"] => {
            let machine = &world.status.machines[0];
            let lead = format!("{}@{}", machine.agents[0].name, machine.name);
            world.status.lead = Some(lead.parse().unwrap());
        }
        ["waits"] => wait(world),
        _ => return false,
    }
    true
}

/// Moves an agent, as the daemon does it.
pub fn answer(request: &Request, world: &mut World) -> Option<Reply> {
    let (machine, change) = match request {
        Request::Control(ControlAsk::TakeBack { id }) => {
            world.asked.push(request.clone());
            world.status.waiting.retain(|one| one.id != *id);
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
    world.asked.push(request.clone());
    if let Some(failure) = &world.refuse {
        return Some(Reply::Failed(failure.clone()));
    }
    let status = &mut world.status;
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
            id: id(1),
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
