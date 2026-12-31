//! What the machines of the Human are open for, made up. Also used by the tests of the
//! window.

use murmur_core::Label;
use murmur_proto::{
    Allowed, Area, ControlAsk, ControlReply, Failure, Permit, Permits, Permitted, Reply, Request,
    Status,
};

use super::{
    afar,
    machines::{self, Gauges},
};

/// What the Human allowed, by the name of the machine.
pub struct Open {
    parts: Vec<(String, Area)>,
    settings: afar::Settings,
}

impl Default for Open {
    fn default() -> Self {
        Self {
            parts: vec![("build-box".into(), Area::Ssh)],
            settings: Default::default(),
        }
    }
}

impl Open {
    pub fn is_open(&self, machine: &Label, part: Area) -> bool {
        self.parts.contains(&(machine.to_string(), part))
    }
}

fn failed(code: &str, message: &str) -> Reply {
    Reply::Failed(Failure {
        code: code.into(),
        message: message.into(),
        why: "only you know it".into(),
        fix: "type the password of the room".into(),
    })
}

pub fn reply(
    open: &mut Open,
    gauges: &mut Gauges,
    status: &mut Status,
    request: &Request,
) -> Reply {
    match request {
        Request::Control(ask) => answer(open, status, ask),
        Request::Ssh(ask) => machines::ssh(gauges, open, ask),
        _ => Reply::Control(ControlReply::Warns { lines: vec![] }),
    }
}

pub fn answer(open: &mut Open, status: &mut Status, ask: &ControlAsk) -> Reply {
    let own = |status: &Status| {
        let machines = status.machines.clone().into_iter();
        machines.filter(|one| !one.is_foreign).collect::<Vec<_>>()
    };
    let reply = match ask {
        ControlAsk::Permits => ControlReply::Permits {
            machines: own(status)
                .into_iter()
                .map(|one| {
                    let state = |part| {
                        let is_open = open.is_open(&one.name, part);
                        if is_open { Allowed::Yes } else { Allowed::No }
                    };
                    let part = |part| Permit::new(one.name.as_str(), part, state(part));
                    Permits {
                        parts: Area::ALL.into_iter().map(part).collect(),
                        is_this: one.is_this,
                        machine: one.name,
                        problem: None,
                    }
                })
                .collect(),
        },
        ControlAsk::Permit {
            machine,
            allowed,
            parts,
            password,
            ..
        } => {
            let is_this = own(status)
                .iter()
                .any(|one| one.is_this && one.name == *machine);
            match password.as_ref().map(|password| password.0.as_str()) {
                None if *allowed && !is_this => {
                    return failed("proof.password", "this needs the password of the room");
                }
                Some("wrong") => {
                    return failed("proof.wrong_password", "that is not the password");
                }
                _ => {}
            }
            let mut done = Vec::new();
            for part in Area::ALL {
                if parts.is_empty() || parts.contains(&part) {
                    let place = (machine.to_string(), part);
                    open.parts.retain(|one| *one != place);
                    if *allowed {
                        open.parts.push(place);
                    }
                    done.push(Permitted {
                        part,
                        problem: None,
                    });
                }
            }
            if is_this {
                status.offers_permits = false;
            }
            ControlReply::Permitted { parts: done }
        }
        ControlAsk::NotNow => {
            status.offers_permits = false;
            return Reply::Done;
        }
        _ => {
            let parts = open.parts.clone();
            afar::answer(&mut open.settings, status, ask, |machine, part| {
                let is_open = parts.contains(&(machine.to_string(), part));
                if is_open { Allowed::Yes } else { Allowed::No }
            })
        }
    };
    Reply::Control(reply)
}
