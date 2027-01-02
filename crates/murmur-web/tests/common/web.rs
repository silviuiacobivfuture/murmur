//! The page itself, as the daemon tells it: where it is, and who signed in.

use murmur_proto::{
    Failure, PageAsk, PageInfo, PageMachine, PhoneId, Reply, Request, SignIn, Status,
};

use super::{
    World,
    data::{MINUTE, label, now},
    nets::PASSWORD,
};

/// station serves it. laptop could, studio is off.
pub fn page(status: &mut Status) {
    let machine = |name: &str, host: &str, online| PageMachine {
        name: label(name),
        is_this: name == "station",
        online,
        url: Some(format!("http://{host}:47801/")),
        able: true,
        never: false,
    };
    status.roles.page = Some(PageInfo {
        on: true,
        machine: Some(label("station")),
        is_here: true,
        since: Some(now() - 90 * MINUTE),
        picked: None,
        machines: vec![
            machine("station", "station.example.ts.net", true),
            machine("laptop", "100.64.0.2", true),
            machine("studio", "100.64.0.4", false),
        ],
        new: Vec::new(),
    });
}

/// Somebody signed in a moment ago.
pub fn new_device(status: &mut Status) {
    if status.roles.page.is_none() {
        page(status);
    }
    let Some(page) = &mut status.roles.page else {
        return;
    };
    page.new.push(SignIn {
        at: now() - 2 * MINUTE,
        device: PhoneId([9; 16]),
        name: label("tablet"),
        from: "100.64.0.77".parse().unwrap(),
        machine: label("laptop"),
    });
}

pub fn answer(ask: &PageAsk, world: &mut World) -> Reply {
    if let PageAsk::SignIn { password, .. } = ask {
        if password.0 == PASSWORD {
            return Reply::Done;
        }
        return Reply::Failed(Failure {
            code: "pair.rejected".into(),
            message: "that is not the password of murmur".into(),
            why: "the page opens only with it".into(),
            fix: "type it again".into(),
        });
    }
    world.asked.push(Request::Page(ask.clone()));
    let Some(page) = &mut world.status.roles.page else {
        return Reply::Done;
    };
    match ask {
        PageAsk::SignIn { .. } => {}
        PageAsk::Move { to } => {
            page.picked.clone_from(to);
            if let Some(to) = to {
                page.is_here = to.as_str() == "station";
                page.machine = Some(to.clone());
            }
        }
        PageAsk::Never { machine, never } => {
            for one in page.machines.iter_mut().filter(|one| one.name == *machine) {
                one.never = *never;
            }
        }
        PageAsk::Known { device } => page.new.retain(|one| one.device != *device),
        PageAsk::EndAll { .. } => page.new.clear(),
    }
    Reply::Done
}
