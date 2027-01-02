//! Two rooms: one of this Human, whose name is dan and who has invited bob,
//! and one of ann, to which dan was invited.

use murmur_proto::{
    DefaultsAsk, Event, Failure, HumanInfo, Invitation, InvitationInfo, Reply, Request, RoomInfo,
    Secret, Status,
};

use super::{
    World,
    chat::said,
    data::{self, MINUTE, label},
    nets::PASSWORD,
};

pub const HOME: &str = "00112233445566778899aabbccddeeff";
pub const OFFICE: &str = "ffeeddccbbaa99887766554433221100";

fn rooms(shown: &str) -> Vec<RoomInfo> {
    let one = |id: &str, name: &str, owner: &str, agents: &[&str], waiting| RoomInfo {
        id: id.into(),
        name: label(name),
        owner: Some(label(owner)),
        is_own: owner == "dan",
        is_shown: id == shown,
        has_page: id == HOME,
        has_plane: false,
        machines: 4,
        online: 3,
        waiting,
        agents: agents.iter().map(|name| label(name)).collect(),
        pin_set: Some(false),
        is_ready: (owner == "dan").then_some(false),
        brief: None,
        members: Vec::new(),
    };
    vec![
        one(HOME, "home", "dan", &["api-review", "release-notes"], 2),
        one(OFFICE, "office", "ann", &["reports"], 1),
    ]
}

fn human(name: &str, is_owner: bool, machines: &[&str]) -> HumanInfo {
    HumanInfo {
        name: Some(label(name)),
        is_owner,
        is_you: name == "dan",
        machines: machines.iter().map(|name| label(name)).collect(),
        chat: None,
    }
}

/// Gives a machine to somebody, and marks what they wrote.
fn give(world: &mut World, machine: &str, human: &str) {
    for known in &mut world.status.machines {
        if known.name.as_str() == machine {
            known.human = Some(label(human));
            known.is_foreign = human != "dan";
        }
    }
    if human == "dan" {
        return;
    }
    let theirs = world.history.iter_mut().chain(&mut world.status.approvals);
    for item in theirs.filter(|item| item.machine.as_str() == machine) {
        item.other_human = Some(human.into());
    }
}

/// Makes the world one of two rooms, where bob has the laptop.
pub fn share(world: &mut World) {
    world.status.rooms = rooms(HOME);
    let hello = data::message(
        980,
        (3, "laptop", ""),
        (1, "api-review@station"),
        1,
        "Hello, bob here. Can your reviewer look at the login page?",
    );
    world.history.insert(0, hello);
    for name in ["station", "build-box", "studio"] {
        give(world, name, "dan");
    }
    give(world, "laptop", "bob");
    world.status.humans = vec![
        human("dan", true, &["build-box", "station", "studio"]),
        human("bob", false, &["laptop"]),
    ];
    world.status.invitations = vec![InvitationInfo {
        human: Some(label("carol")),
        expires: data::now() + 20 * 60 * MINUTE,
    }];
    world.elsewhere = vec![(OFFICE.into(), office())];
}

/// One chat with the lead, an agent of the Human, one of bo, and the Human.
pub fn looks(world: &mut World, lead: &str) {
    const LEAD: (u8, &str) = (1, "api-review@station");
    let reply = |mut item: murmur_proto::Item, sequence| {
        if let Event::Message(message) = &mut item.event {
            message.reply_to = Some(murmur_proto::EntryId {
                author: data::id(1),
                sequence,
            });
        }
        item
    };
    let docs = (3, "laptop", "docs");
    let nightly = (2, "build-box", "nightly");
    let lead_says = (1, "station", "api-review");
    world.history = vec![
        said(
            901,
            (1, "station", ""),
            LEAD,
            40,
            "Please change the price list. Ask docs@laptop for the words.",
        ),
        said(
            902,
            lead_says,
            LEAD,
            38,
            "I give the numbers to nightly@build-box. The words come from docs@laptop.",
        ),
        said(
            903,
            lead_says,
            (2, "nightly@build-box"),
            36,
            "Please check all prices against the old list.",
        ),
        said(
            904,
            nightly,
            LEAD,
            30,
            "All prices are right. One cup was there two times.",
        ),
        said(
            905,
            docs,
            LEAD,
            24,
            "The words are ready. api-review@station can take them now.",
        ),
        said(
            906,
            lead_says,
            (3, "docs@laptop"),
            20,
            "Thank you. Please make the title shorter.",
        ),
        reply(
            said(
                907,
                lead_says,
                LEAD,
                12,
                "The price list is ready. nightly@build-box found one cup too many.",
            ),
            901,
        ),
        said(908, (1, "station", ""), LEAD, 5, "Good. Then release it."),
    ];
    // To the whole room, from each kind.
    for (n, from) in [
        (910, (1, "station", "")),
        (911, lead_says),
        (912, nightly),
        (913, docs),
    ] {
        let mut item = said(n, from, LEAD, 1, "The release is out. Thank you all.");
        if let Event::Message(message) = &mut item.event {
            message.group = Some(label("all"));
        }
        world.history.push(item);
    }
    world.history.reverse();
    world.status.approvals.truncate(1);
    give(world, "laptop", "bo");
    world.status.lead = Some(lead.parse().unwrap());
}

/// Everything but the station belongs to ann.
fn office() -> World {
    let mut world = data::world();
    let status = &mut world.status;
    status.room = Some(label("office"));
    status.rooms = rooms(OFFICE);
    status.lead = Some("docs@laptop".parse().unwrap());
    status.machines[0].agents.truncate(1);
    status.machines[0].agents[0].name = label("reports");
    status.machines[0].agents[0].title = "Monthly reports".into();
    for work in &mut status.settings.agents {
        if work.agent.agent.as_str() == "api-review" {
            work.agent.agent = label("reports");
        }
    }
    let is_gone = |work: &murmur_proto::Work| work.agent.agent.as_str() == "release-notes";
    status.settings.agents.retain(|work| !is_gone(work));
    status.settings.lacks.clear();
    status.approvals.truncate(1);
    // An entry is in one room only.
    status.approvals[0].id.sequence = 4100;
    status.humans = vec![
        human("ann", true, &["build-box", "laptop", "studio"]),
        human("dan", false, &["station"]),
    ];
    world.history.truncate(1);
    give(&mut world, "station", "dan");
    for name in ["build-box", "laptop", "studio"] {
        give(&mut world, name, "ann");
    }
    world
}

pub fn invitation() -> Invitation {
    Invitation {
        through: "100.64.0.7:47800".parse().unwrap(),
        room: [7; 16],
        id: [3; 8],
        secret: [9; 16],
        is_own: false,
    }
}

fn failure(code: &str, message: &str) -> Reply {
    Reply::Failed(Failure {
        code: code.into(),
        message: message.into(),
        why: "it differs".into(),
        fix: "try again".into(),
    })
}

impl World {
    /// The room that a connection is with.
    pub fn at(&mut self, place: &Option<String>) -> &mut Self {
        let known = |(id, _): &(String, Self)| Some(id) == place.as_ref();
        match self.elsewhere.iter().position(known) {
            Some(index) => &mut self.elsewhere[index].1,
            None => self,
        }
    }
}

/// Answers what moves a connection to another room.
pub fn enter(request: &Request, world: &mut World, place: &mut Option<String>) -> Option<Reply> {
    match request {
        Request::Select { room } => {
            let is_here = world.elsewhere.iter().any(|(id, _)| id == room);
            let own = world.status.rooms.iter();
            let is_own = own.filter(|one| one.is_shown).any(|one| one.id == *room);
            if !is_here && !is_own {
                return Some(failure(
                    "room.unknown",
                    "this machine is in no room called that",
                ));
            }
            *place = is_here.then(|| room.clone());
        }
        // The connection is with the new room afterwards.
        Request::AcceptInvitation { .. } | Request::CreateRoom { .. } | Request::Join { .. } => {
            world.at(place).asked.push(request.clone());
            *place = world.elsewhere.last().map(|(id, _)| id.clone());
        }
        _ => return None,
    }
    Some(Reply::Done)
}

pub fn answer(request: &Request, status: &mut Status) -> Reply {
    match request {
        Request::Invite {
            human, password, ..
        } => {
            if password.as_ref().is_some_and(|given| given.0 != PASSWORD) {
                return failure("pair.rejected", "that is not the password");
            }
            let expires = data::now() + 24 * 60 * MINUTE;
            status.invitations.push(InvitationInfo {
                human: human.clone(),
                expires,
            });
            return Reply::Invited {
                code: invitation().code(),
                expires,
            };
        }
        Request::CancelInvitation { human } => status.invitations.retain(|i| i.human != *human),
        Request::NameHuman { name } => {
            for you in status.humans.iter_mut().filter(|human| human.is_you) {
                you.name = Some(name.clone());
            }
        }
        Request::RemoveHuman { human } => {
            status.humans.retain(|one| one.name.as_ref() != Some(human));
            let theirs = |m: &murmur_proto::MachineInfo| m.human.as_ref() == Some(human);
            status.machines.retain(|machine| !theirs(machine));
        }
        Request::ChangePassword { current, .. }
            if current.as_ref().is_some_and(|given| given.0 != PASSWORD) =>
        {
            return failure("pair.rejected", "that is not the password");
        }
        // A text that the page copied, for the other machines.
        Request::CopyText { .. }
        | Request::Leave
        | Request::ChangePassword { .. }
        | Request::Context(_)
        | Request::Messages(_)
        | Request::Subagents(_)
        | Request::Transfers(_) => {}
        other => panic!("the page must never ask for {other:?}"),
    }
    Reply::Done
}

/// One that is set changes only with the one before.
pub fn defaults(kept: &mut (Option<Secret>, Option<Secret>), ask: &DefaultsAsk) -> Reply {
    let (place, new, current) = match ask {
        DefaultsAsk::Show => {
            return Reply::Defaults {
                password: kept.0.is_some(),
                pin: kept.1.is_some(),
            };
        }
        DefaultsAsk::Windows { .. } => return Reply::Done,
        DefaultsAsk::Password { new, current } => (&mut kept.0, new, current),
        DefaultsAsk::Pin { new, current } => (&mut kept.1, new, current),
    };
    if place.is_some() && place != current {
        return failure("pair.rejected", "that is not the one until now");
    }
    place.clone_from(new);
    Reply::Done
}

/// The daemon knows phones from the log. Here all get the same pass.
pub fn passes() -> murmur_proto::Reply {
    let pass = murmur_proto::Pass {
        machine: super::data::label("laptop"),
        url: "http://100.64.0.2:47801/".into(),
        secure_url: Some("https://100.64.0.2:47801/".into()),
        code: murmur_proto::Secret("c".repeat(64)),
        mark: "d".repeat(64),
        seal: "e".repeat(64),
    };
    murmur_proto::Reply::Passes { passes: vec![pass] }
}
