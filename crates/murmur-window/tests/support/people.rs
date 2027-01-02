//! Two rooms: one of this Human, whose name is dan and who has invited bob,
//! and one of ann, to which dan was invited.

use murmur_proto::{
    Delivery, HumanInfo, Invitation, InvitationInfo, Reply, Request, RoomBrief, RoomInfo,
    RoomSettings, Secret,
};

use super::{
    State,
    data::{self, Letter, MINUTE, letter},
    settings,
};

pub const HOME: &str = "00112233445566778899aabbccddeeff";
pub const OFFICE: &str = "ffeeddccbbaa99887766554433221100";

fn rooms(shown: &str) -> Vec<RoomInfo> {
    let one = |id: &str, name: &str, owner: &str, agents: &[&str], waiting| RoomInfo {
        id: id.into(),
        name: name.parse().unwrap(),
        owner: Some(owner.parse().unwrap()),
        is_own: owner == "dan",
        is_shown: id == shown,
        has_page: false,
        has_plane: false,
        machines: 3,
        online: 2,
        waiting,
        agents: agents.iter().map(|name| name.parse().unwrap()).collect(),
        pin_set: Some(false),
        is_ready: (owner == "dan").then_some(false),
        brief: Some(RoomBrief {
            lead: Some("reviewer@desk".parse().unwrap()),
            approval: None,
            tasks: false,
            net: None,
        }),
        members: Vec::new(),
    };
    vec![
        one(
            HOME,
            "home",
            "dan",
            &["api-refactor", "reviewer", "docs"],
            2,
        ),
        one(OFFICE, "office", "ann", &["reports"], 1),
    ]
}

fn human(name: &str, is_owner: bool, machines: &[&str]) -> HumanInfo {
    HumanInfo {
        name: Some(name.parse().unwrap()),
        is_owner,
        is_you: name == "dan",
        machines: machines.iter().map(|name| name.parse().unwrap()).collect(),
        chat: None,
    }
}

/// Gives a machine to somebody, and marks what they wrote.
fn give(state: &mut State, machine: &str, human: &str) {
    for known in &mut state.status.machines {
        if known.name.as_str() == machine {
            known.human = Some(human.parse().unwrap());
            known.is_foreign = human != "dan";
        }
    }
    if human == "dan" {
        return;
    }
    let theirs = state.history.iter_mut().chain(&mut state.status.approvals);
    for item in theirs.filter(|item| item.machine.as_str() == machine) {
        item.other_human = Some(human.into());
    }
}

/// Shown first: the room of this Human, where bob has the laptop.
pub fn shared() -> State {
    let mut state = data::busy();
    state.status.rooms = rooms(HOME);
    let hello = letter(
        980,
        MINUTE,
        &Letter {
            from: None,
            on: "laptop",
            to: "reviewer@desk",
            group: None,
            text: "Hello, bob here. Can your reviewer look at the login page?",
            state: Delivery::Delivered,
        },
    );
    state.history.insert(0, hello);
    for name in ["desk", "build-box"] {
        give(&mut state, name, "dan");
    }
    give(&mut state, "laptop", "bob");
    settings::own_only(&mut state.status);
    state.status.humans = vec![
        human("dan", true, &["build-box", "desk"]),
        human("bob", false, &["laptop"]),
    ];
    state.status.invitations = vec![InvitationInfo {
        human: Some("carol".parse().unwrap()),
        expires: data::now() + 20 * 60 * MINUTE,
    }];
    state.elsewhere = vec![(OFFICE.into(), office())];
    state
}

/// Everything but the desk belongs to ann.
fn office() -> State {
    let mut state = data::busy();
    state.status.room = Some("office".parse().unwrap());
    state.status.rooms = rooms(OFFICE);
    state.status.lead = Some("frontend@laptop".parse().unwrap());
    state.status.machines[0].agents.truncate(1);
    state.status.machines[0].agents[0].name = "reports".parse().unwrap();
    state.status.machines[0].agents[0].title = "Monthly reports".into();
    state.status.settings = RoomSettings {
        agents: vec![murmur_proto::Work {
            agent: "reports@desk".parse().unwrap(),
            roles: Vec::new(),
            project: None,
            counts: true,
        }],
        ..RoomSettings::default()
    };
    state.status.approvals.truncate(1);
    state.history.truncate(1);
    give(&mut state, "desk", "dan");
    give(&mut state, "laptop", "ann");
    give(&mut state, "build-box", "ann");
    state.status.humans = vec![
        human("ann", true, &["build-box", "laptop"]),
        human("dan", false, &["desk"]),
    ];
    state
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

pub fn invited(password: Option<&Secret>) -> Reply {
    if password.is_some_and(|given| given.0 != data::PASSWORD) {
        return Reply::Failed(data::failure(
            "pair.rejected",
            "that is not the password",
            "it differs",
            "try again",
        ));
    }
    Reply::Invited {
        code: invitation().code(),
        expires: data::now() + 24 * 60 * MINUTE,
    }
}

impl State {
    /// The room that a connection is with.
    pub fn at(&mut self, place: &Option<String>) -> &mut Self {
        let known = |(id, _): &(String, Self)| Some(id) == place.as_ref();
        match self.elsewhere.iter().position(known) {
            Some(index) => &mut self.elsewhere[index].1,
            None => self,
        }
    }

    pub fn select(&mut self, room: &str, place: &mut Option<String>) -> Reply {
        let is_here = self.elsewhere.iter().any(|(id, _)| id == room);
        let own = self.status.rooms.iter();
        let is_own = own.filter(|one| one.is_shown).any(|one| one.id == room);
        if !is_here && !is_own {
            return Reply::Failed(data::failure(
                "room.unknown",
                "this machine is in no room called that",
                "it is the name of a room, or the beginning of its ID",
                "run `murmur room list` to see them",
            ));
        }
        *place = is_here.then(|| room.to_owned());
        Reply::Done
    }

    /// The connection is with the new room afterwards.
    pub fn join(&mut self, request: &Request, place: &mut Option<String>) -> Reply {
        self.seen.push(request.clone());
        *place = self.elsewhere.last().map(|(id, _)| id.clone());
        Reply::Done
    }
}
