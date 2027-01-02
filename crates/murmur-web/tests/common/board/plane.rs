//! What the daemon answers about Plane and its accounts in the tests.

use murmur_proto::{
    AccountId, AccountInfo, PlaneAsk, PlaneCheck, PlaneId, PlaneProject, PlaneState, Reply, Status,
};

use super::{ADDRESS, KEY, OWN_KEY, connect, failure, person};

fn plane_project(id: &str, key: &str, name: &str, writes: bool, connected: bool) -> PlaneProject {
    let state = |id: &str, name: &str| PlaneState {
        id: PlaneId(id.into()),
        name: name.into(),
    };
    PlaneProject {
        id: PlaneId(id.into()),
        key: key.into(),
        name: name.into(),
        writes,
        connected,
        started: vec![state("s1", "In Progress"), state("s2", "In Review")],
        review: Some(PlaneId("s2".into())),
    }
}

pub fn ask_plane(status: &mut Status, ask: &PlaneAsk) -> Reply {
    let is_known = |key: &str| [KEY, OWN_KEY].contains(&key);
    let refused = || {
        Reply::Failed(failure(
            "plane.key",
            "Plane does not accept this key",
            "it was typed wrong, deleted or ran out",
            "make a new key in Plane, and paste it here",
        ))
    };
    match ask {
        PlaneAsk::Check { key, .. } if !is_known(&key.0) => refused(),
        PlaneAsk::Connect { key, .. } if !is_known(&key.0) => refused(),
        PlaneAsk::Check { key, .. } => {
            let is_own = key.0 == OWN_KEY;
            let wide = failure(
                "plane.wide",
                "the key also opens Bookkeeping",
                "agents reach only the projects of their room, but whoever has the key reaches them all",
                "take murmur's account out of the projects that agents do not need, or use an account of its own",
            );
            let own = failure("plane.own_account", "it is your own", "w", "f");
            Reply::PlaneCheck(PlaneCheck {
                version: "1.4.1".into(),
                account: person("u1", if is_own { "Ann Miller" } else { "murmur" }),
                is_own_account: is_own,
                is_admin: is_own,
                projects: vec![
                    plane_project("p1", "SHOP", "Shop", true, false),
                    plane_project("p2", "WEB", "Website", true, false),
                    plane_project("p3", "BOOK", "Bookkeeping", is_own, false),
                ],
                people: vec![person("u2", "Ann"), person("u3", "Bob")],
                findings: if is_own { vec![own, wide] } else { vec![] },
            })
        }
        // One more, or a new key, changes nothing for the room.
        PlaneAsk::Connect { switch: false, .. } if status.plane.is_some() => Reply::Done,
        PlaneAsk::Connect { you, .. } => {
            connect(status);
            if let Some(plane) = &mut status.plane {
                plane.you.clone_from(you);
            }
            Reply::Done
        }
        PlaneAsk::Use {
            account: Some(account),
        } => {
            let found = accounts(status).into_iter().find(|one| one.id == *account);
            if let (Some(plane), Some(found)) = (&mut status.plane, found) {
                plane.workspace = found.workspace;
                plane.connection = Some((found.id, found.name));
            }
            Reply::Done
        }
        PlaneAsk::Disconnect { account: Some(one) } if one.0 != here(status) => Reply::Done,
        PlaneAsk::Disconnect { .. } | PlaneAsk::Use { account: None } => {
            status.plane = None;
            status.tasks.clear();
            Reply::Done
        }
        PlaneAsk::Rename { account, name } => {
            let now = status.plane.as_mut();
            let now = now.and_then(|plane| plane.connection.as_mut());
            if let Some((id, now)) = now
                && id == account
            {
                now.clone_from(name);
            }
            Reply::Done
        }
        PlaneAsk::Accounts => Reply::PlaneAccounts {
            accounts: accounts(status),
        },
        PlaneAsk::Projects { .. } => Reply::PlaneProjects {
            projects: vec![
                plane_project("p1", "SHOP", "Shop", true, true),
                plane_project("p2", "WEB", "Website", true, true),
                plane_project("p3", "BOOK", "Bookkeeping", false, false),
            ],
        },
    }
}

/// The ID of the account that the room uses.
fn here(status: &Status) -> String {
    let now = status.plane.as_ref();
    let now = now.and_then(|plane| plane.connection.as_ref());
    now.map_or_else(String::new, |(id, _)| id.0.clone())
}

/// `shop`, which the room uses first, and `team` on the same server.
fn accounts(status: &Status) -> Vec<AccountInfo> {
    let Some(plane) = &status.plane else {
        return vec![];
    };
    let (used, name) = plane.connection.clone().unwrap();
    let account = |id: &str, usual: &str| {
        let is_here = used.0 == id;
        AccountInfo {
            id: AccountId(id.into()),
            name: match is_here {
                true => name.clone(),
                false => usual.parse().unwrap(),
            },
            address: ADDRESS.into(),
            workspace: usual.into(),
            account: person("u1", "murmur"),
            rooms: match is_here {
                true => vec!["home".parse().unwrap()],
                false => vec![],
            },
            here: is_here,
            machines: plane.keepers.clone(),
            problem: None,
        }
    };
    vec![account("a1", "shop"), account("a2", "team")]
}
