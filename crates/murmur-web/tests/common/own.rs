//! The password of the Human and their machines, as the real daemon answers about them.

#[path = "backups.rs"]
pub mod backups;
#[path = "net_list.rs"]
pub mod nets;

use std::net::SocketAddr;

use murmur_core::Label;
use murmur_proto::{
    Failure, ForgottenInfo, FoundHuman, Guessed, LoginAsk, LoginInfo, LoginReply, OwnMachine,
    Reply, Request, RoomState, RoomThere, Status,
};

fn label(text: &str) -> Label {
    text.parse().unwrap()
}

/// Two more machines, and nothing wrong. The name of this one is that in the room.
pub fn calm(status: &mut Status) {
    let this = status.machines.iter().find(|machine| machine.is_this);
    let machine = |name, is_this, online| OwnMachine {
        name,
        is_this,
        online,
    };
    status.login = Some(LoginInfo {
        has_password: true,
        logged_in: true,
        machines: vec![
            machine(this.unwrap().name.clone(), true, true),
            machine(label("laptop"), false, true),
            machine(label("tablet"), false, false),
        ],
        ..LoginInfo::default()
    });
}

/// All that can need a look, at once.
pub fn worries(status: &mut Status, counts_at: u64) {
    calm(status);
    let login = status.login.as_mut().unwrap();
    login.is_behind = true;
    login.others = vec![label("tablet")];
    login.forgotten = vec![ForgottenInfo {
        machine: label("laptop"),
        counts_at,
    }];
    login.guessed = Some(Guessed {
        machine: label("laptop"),
        from: [192, 0, 2, 7].into(),
        at: counts_at - 1000 * 60 * 60 * 24,
    });
}

fn room(id: u8, name: &str, is_own: bool, state: RoomState) -> RoomThere {
    RoomThere {
        id: [id; 16],
        name: label(name),
        is_own,
        machines: vec![label("laptop"), label("tablet")],
        state,
    }
}

fn refused(code: &str, message: &str, why: &str, fix: &str) -> Reply {
    Reply::Failed(Failure {
        code: code.into(),
        message: message.into(),
        why: why.into(),
        fix: fix.into(),
    })
}

fn wrong() -> Reply {
    refused(
        "pair.rejected",
        "that is not the password",
        "it does not match your murmur password",
        "try again",
    )
}

pub fn answer(ask: &LoginAsk, status: &mut Status, right: &str) -> Reply {
    let login = status.login.get_or_insert_default();
    let is_wrong = match ask {
        LoginAsk::In { password, .. }
        | LoginAsk::Join { password, .. }
        | LoginAsk::Enter { password, .. }
        | LoginAsk::Remove { password, .. } => password.0 != right,
        _ => false,
    };
    if is_wrong {
        return wrong();
    }
    let reply = match ask {
        LoginAsk::In { .. } => {
            (login.logged_in, login.is_behind) = (true, false);
            LoginReply::State(login.clone())
        }
        LoginAsk::Out { .. } => {
            login.logged_in = false;
            LoginReply::State(login.clone())
        }
        LoginAsk::Find => LoginReply::Found {
            humans: vec![FoundHuman {
                group: [3; 16],
                name: None,
                machines: vec![label("laptop"), label("tablet")],
                address: SocketAddr::from(([100, 64, 0, 7], 47800)),
            }],
            silent: vec![SocketAddr::from(([100, 64, 0, 9], 47800))],
        },
        LoginAsk::Rooms => LoginReply::Rooms {
            rooms: vec![
                room(1, "home", true, RoomState::Here),
                room(2, "shop", true, RoomState::Open),
                room(3, "client", false, RoomState::Open),
                room(4, "garden", true, RoomState::Away),
            ],
        },
        LoginAsk::Enter { rooms, .. } => {
            let state = |id: u8, open| match rooms.contains(&[id; 16]) {
                true => RoomState::Here,
                false => open,
            };
            let until = 1_900_000_000_000;
            let garden = match state(4, RoomState::Away) {
                RoomState::Here => RoomState::Waits { until },
                other => other,
            };
            LoginReply::Rooms {
                rooms: vec![
                    room(1, "home", true, RoomState::Here),
                    room(2, "shop", true, state(2, RoomState::Open)),
                    room(3, "client", false, state(3, RoomState::Open)),
                    room(4, "garden", true, garden),
                ],
            }
        }
        LoginAsk::Remove { machine, .. } => {
            login.machines.retain(|one| one.name != *machine);
            LoginReply::Removed {
                missed: vec![label("client")],
            }
        }
        LoginAsk::Stop => {
            login.forgotten.clear();
            LoginReply::State(login.clone())
        }
        LoginAsk::Nets | LoginAsk::IgnoreNet { .. } => LoginReply::Nets(nets::list()),
        LoginAsk::NetPreview { stay, .. } => LoginReply::NetPreview(nets::preview(stay)),
        _ => LoginReply::State(login.clone()),
    };
    Reply::Login(reply)
}

/// What needs the password of murmur, and not the PIN of a room.
pub fn reply(request: &Request, status: &mut Status, password: &str) -> Reply {
    match request {
        Request::Login(ask) => answer(ask, status, password),
        Request::Backup(ask) => backups::answer(ask, password),
        _ => Reply::Done,
    }
}
