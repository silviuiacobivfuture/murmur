//! The log of two machines: one is here, and the battery of the other one was empty.

use murmur_proto::{
    Gone, LogAsk, LogLevel, LogLook, LogPart, LogRecord, LookNote, MachineLog, MachineLook,
    ReachCell, Reached, Reply, Signs, SignsGap, SignsPoint, WhyGone,
};

use super::{data, failure};

pub struct Logs {
    pub records: Vec<(&'static str, LogRecord)>,
    /// Why the other machine does not answer.
    pub is_away: bool,
    pub look: LogLook,
    pub is_open: bool,
}

impl Default for Logs {
    fn default() -> Self {
        let now = data::now();
        let stopped = LogRecord {
            level: LogLevel::Error,
            why: "The connection ended.".into(),
            fix: "Connect `laptop` to power.".into(),
            code: "net.closed".into(),
            about: "file:1".into(),
            ..record(1, now - 90_000, "plan.pdf stopped")
        };
        Self {
            records: vec![
                ("desk", record(1, now - 120_000, "murmur started")),
                ("laptop", stopped),
                ("desk", record(2, now - 60_000, "A file arrived")),
            ],
            is_away: false,
            look: look(now),
            is_open: false,
        }
    }
}

pub fn record(number: u64, at: u64, text: &str) -> LogRecord {
    LogRecord {
        number,
        at,
        level: LogLevel::Info,
        part: LogPart::Files,
        code: String::new(),
        text: text.into(),
        why: String::new(),
        fix: String::new(),
        about: String::new(),
        room: None,
        peer: None,
        times: 1,
    }
}

fn cell(to: &str, how: Reached) -> ReachCell {
    ReachCell {
        to: to.parse().unwrap(),
        how,
    }
}

fn reached(reached: bool, since: u64) -> Reached {
    Reached {
        machine: data::BUILD,
        reached,
        micros: reached.then_some(24_000),
        direct: reached.then_some(true),
        loss: 0,
        since,
        code: String::new(),
    }
}

fn look(now: u64) -> LogLook {
    let since = now - 60_000;
    let signs = Signs {
        at: now,
        cpu: 340,
        memory: 410,
        disk: 930,
        heat: Some(610),
        ..Signs::default()
    };
    let point = SignsPoint {
        at: now - 120_000,
        cpu: 340,
        memory: 410,
        disk: 930,
        heat: Some(610),
        battery: None,
    };
    let desk = MachineLook {
        machine: "desk".parse().unwrap(),
        level: LogLevel::Info,
        says: "It is here. The computer is on for 4 days.".into(),
        away: None,
        why: None,
        at: Some(now),
        signs: Some(signs.clone()),
        points: vec![point.clone(), SignsPoint { at: now, ..point }],
        gaps: Vec::new(),
        to: vec![cell("laptop", reached(false, since))],
        is_old: false,
    };
    let why = WhyGone {
        machine: "laptop".parse().unwrap(),
        gone: Some(Gone::BatteryEmpty),
        since,
        what: "laptop does not answer".into(),
        means: "Probably its battery is empty.".into(),
        next: "Connect laptop to power.".into(),
        facts: vec!["Its last signs: battery 4 %.".into()],
    };
    let laptop = MachineLook {
        machine: "laptop".parse().unwrap(),
        level: LogLevel::Warning,
        says: "laptop does not answer. Probably its battery is empty.".into(),
        away: Some(since),
        why: Some(why),
        at: Some(since),
        signs: Some(Signs {
            at: since,
            heat: None,
            battery: Some(4),
            ..signs
        }),
        points: Vec::new(),
        gaps: vec![SignsGap {
            from: since,
            until: now,
            away: true,
        }],
        to: vec![cell("desk", reached(true, 0))],
        is_old: true,
    };
    LogLook {
        from: now - 3_600_000,
        until: now,
        machines: vec![desk, laptop],
        notes: vec![LookNote {
            level: LogLevel::Warning,
            title: "laptop does not answer".into(),
            text: "Probably its battery is empty.".into(),
            since,
        }],
    }
}

impl Logs {
    pub fn answer(&mut self, ask: &LogAsk) -> Reply {
        match ask {
            LogAsk::Open { password } if password.0 == data::PASSWORD => self.is_open = true,
            LogAsk::Open { .. } => {
                let message = "that is not the password";
                return failure("pair.rejected", message, "it differs", "try again");
            }
            LogAsk::Close => self.is_open = false,
            LogAsk::Read { .. } if !self.is_open => {
                let message = "this needs your murmur password";
                return failure("login.password", message, "it is yours", "enter it");
            }
            LogAsk::Read {
                machines, wanted, ..
            } => {
                let names = ["desk", "laptop"].into_iter();
                let names = names.filter(|name| {
                    machines.is_empty() || machines.iter().any(|one| one.as_str() == *name)
                });
                let one = |name: &str| {
                    let fits = |one: &LogRecord| {
                        one.at >= wanted.since
                            && (wanted.until == 0 || one.at <= wanted.until)
                            && wanted.level.is_none_or(|level| one.level >= level)
                            && one.text.contains(&wanted.text)
                    };
                    let all = self.records.iter().filter(|(of, _)| *of == name);
                    let all: Vec<_> = all.map(|(_, one)| one.clone()).filter(fits).collect();
                    let first = all.len().saturating_sub(wanted.limit);
                    let is_away = name == "laptop" && self.is_away;
                    MachineLog {
                        machine: name.parse().unwrap(),
                        records: all[first..].to_vec(),
                        ahead: 0,
                        why: is_away.then(|| {
                            let message = "laptop does not answer";
                            data::failure("net.unreachable", message, "it is away", "wait")
                        }),
                    }
                };
                return Reply::Log {
                    machines: names.map(one).collect(),
                };
            }
            LogAsk::Look { .. } => return Reply::LogLook(self.look.clone()),
            _ => {}
        }
        Reply::Done
    }
}
