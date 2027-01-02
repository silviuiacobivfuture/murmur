//! The one list of nets, and what a move of the room does, as the real daemon says it.

use murmur_core::Label;
use murmur_proto::{
    MoveFate, MoveMachine, MovePreview, NetCondition, NetId, NetLine, NetList, NetMachine,
    NetsRoom, NewNet, SignedIn,
};

fn label(text: &str) -> Label {
    text.parse().unwrap()
}

/// The room is on `home`. Of `flat.net` nobody knows the server.
pub fn list() -> NetList {
    let machine = |name: &str, state| NetMachine {
        name: label(name),
        is_this: name == "desk",
        online: name != "tablet",
        state,
        seen: (name == "tablet").then_some(1_700_000_000_000),
        is_off: false,
    };
    let net = |name: &str, states: [NetCondition; 3], rooms| NetLine {
        name: label(name),
        id: NetId {
            server: format!("https://{name}.example"),
            tailnet: format!("{name}.net"),
        },
        rooms,
        machines: ["desk", "laptop", "tablet"]
            .into_iter()
            .zip(states)
            .map(|(name, state)| machine(name, state))
            .collect(),
    };
    let room = NetsRoom {
        id: "a".repeat(32),
        name: label("home"),
        is_here: true,
    };
    let (active, signed_in) = (NetCondition::Active, NetCondition::SignedIn);
    let new = |server: Option<&str>, tailnet: &str| NewNet {
        net: SignedIn {
            server: server.map(str::to_owned),
            tailnet: tailnet.into(),
        },
        machines: vec![label("laptop")],
        is_ignored: false,
    };
    NetList {
        nets: vec![
            net("home", [active, active, signed_in], vec![room]),
            net(
                "work",
                [signed_in, signed_in, NetCondition::Silent],
                Vec::new(),
            ),
        ],
        new: vec![
            new(Some("https://club.example"), "club.net"),
            new(None, "flat.net"),
        ],
        ..NetList::default()
    }
}

pub fn preview(stay: &[Label]) -> MovePreview {
    let laptop = match stay.is_empty() {
        true => MoveFate::Moves,
        false => MoveFate::Stays,
    };
    let machine = |name: &str, fate| MoveMachine {
        name: label(name),
        is_this: name == "desk",
        human: None,
        agents: vec![label("api")],
        fate,
        loses: match (name, fate) {
            ("laptop", MoveFate::Moves) => vec![label("shop")],
            _ => Vec::new(),
        },
        seen: None,
    };
    MovePreview {
        room: label("home"),
        id: "a".repeat(32),
        from: Some(label("home")),
        to: label("work"),
        machines: vec![
            machine("desk", MoveFate::Moves),
            machine("laptop", laptop),
            machine("tablet", MoveFate::Off),
        ],
        blocked: None,
        mark: format!("m{}", stay.len()),
    }
}
