//! What the machines of the Human are open for, made up. Also used by the tests of the
//! window.

use murmur_core::Label;
use murmur_proto::{
    Allowed, Area, ControlAsk, ControlReply, Failure, Permit, Permits, Permitted, Reply, Request,
    SshAsk, SshInfo, Status, TerminalAsk, TerminalReply, TerminalSaid,
};

use super::{afar, machines::Gauges};

/// What the Human allowed, by the name of the machine.
pub struct Open {
    parts: Vec<(String, Area)>,
    settings: afar::Settings,
    /// What the machines say about themselves.
    pub gauges: Gauges,
    terminal: String,
}

impl Default for Open {
    fn default() -> Self {
        Self {
            parts: vec![("build-box".into(), Area::Ssh)],
            settings: Default::default(),
            gauges: Default::default(),
            terminal: String::new(),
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

pub fn reply(open: &mut Open, status: &mut Status, request: &Request) -> Reply {
    match request {
        Request::Control(ask) => answer(open, status, ask),
        Request::Ssh(ask) => ssh(open, ask),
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

const HELLO: &str = "\x1b[1;32mann@build-box\x1b[0m:\x1b[1;34m~/code/shop\x1b[0m$ ls --color\r\n\
    \x1b[1;34mcrates\x1b[0m  \x1b[1;34mdocs\x1b[0m  Cargo.toml  \x1b[1;32mbuild.sh\x1b[0m  README.md\r\n\
    \x1b[1;32mann@build-box\x1b[0m:\x1b[1;34m~/code/shop\x1b[0m$ git status -sb\r\n\
    ## \x1b[32mnext\x1b[m...\x1b[31morigin/next\x1b[m\r\n \x1b[31mM\x1b[m crates/api/src/routes.rs\r\n\
    \x1b[1;32mann@build-box\x1b[0m:\x1b[1;34m~/code/shop\x1b[0m$ ";

fn ssh(open: &mut Open, ask: &SshAsk) -> Reply {
    match ask {
        SshAsk::Look { machine } => {
            let is_mac = machine.as_str() == "laptop";
            Reply::Ssh(SshInfo {
                machine: machine.clone(),
                address: None,
                user: "ann".into(),
                port: 22,
                host_keys: Vec::new(),
                server: (!is_mac).then(|| "OpenSSH_10.2".into()),
                system: if is_mac { "macos" } else { "linux" }.into(),
                allowed: open.is_open(machine, Area::Ssh),
                is_paused: false,
                problem: None,
            })
        }
        SshAsk::Terminal { act, .. } => Reply::Terminal(terminal(&mut open.terminal, act)),
        _ => Reply::Done,
    }
}

/// It writes back what is typed, as a shell does.
fn terminal(said: &mut String, act: &TerminalAsk) -> TerminalReply {
    match act {
        TerminalAsk::Open { .. } => {
            *said = HELLO.into();
            return TerminalReply::Opened {
                id: "t".repeat(32),
                user: "ann".into(),
            };
        }
        TerminalAsk::Read { after, .. } => {
            let from = (*after as usize).min(said.len());
            return TerminalReply::Said(TerminalSaid {
                text: said[from..].into(),
                next: said.len() as u64,
                ended: said.ends_with("exit\r\n$ "),
                locked: false,
            });
        }
        TerminalAsk::Write { text, .. } => *said += &text.replace('\r', "\r\n$ "),
        _ => {}
    }
    TerminalReply::Done
}
