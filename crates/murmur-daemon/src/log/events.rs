//! Records about logging in, updates and Plane, each in one place.

use std::{net::IpAddr, time::Duration};

use murmur_core::Label;
use murmur_proto::{
    ClipboardUse, Failure, LogLevel, LogPart, LogRecord, LoginAsk, LoginReply, PlaneLack, Update,
};

use super::{fault, record, span};
use crate::{DaemonError, house::House, hub::Hub};

/// Of what a program from outside says.
const MAX_SAID: usize = 300;

/// What a request about a login was for. Its password never comes here.
#[derive(Clone, Copy)]
pub(crate) enum Login {
    In,
    Out,
    /// Nothing worth a record.
    Other,
}

impl Login {
    pub(crate) fn of(ask: &LoginAsk) -> Self {
        match ask {
            LoginAsk::In { .. } => Self::In,
            LoginAsk::Out { .. } => Self::Out,
            _ => Self::Other,
        }
    }
}

pub(crate) fn login(
    house: &House,
    what: Login,
    is_page: bool,
    done: &Result<LoginReply, DaemonError>,
) {
    let place = if is_page {
        "on the page"
    } else {
        "on this machine"
    };
    let record = match (what, done) {
        (Login::Other, _) => return,
        (Login::In, Ok(_)) => {
            let text = format!("The Human typed the password {place}");
            record(LogLevel::Info, LogPart::Login, text)
        }
        (Login::Out, Ok(_)) => record(
            LogLevel::Info,
            LogPart::Login,
            format!("Logged out {place}"),
        ),
        (_, Err(error)) => {
            let fault = fault(&Failure::from(error));
            LogRecord {
                level: LogLevel::Warning,
                part: LogPart::Login,
                text: format!("Logging in {place} did not work. {}", fault.text),
                ..fault
            }
        }
    };
    house.first().hub.fleet.journal.write(record);
}

pub(crate) fn update_began(hub: &Hub) -> Update {
    update(hub, &Update::Running);
    Update::Running
}

pub(crate) fn update(hub: &Hub, update: &Update) {
    hub.log(match update {
        Update::Running => record(LogLevel::Info, LogPart::Update, "An update began".into()),
        Update::Current => record(
            LogLevel::Info,
            LogPart::Update,
            "The newest murmur is installed already".into(),
        ),
        Update::Failed(why) => LogRecord {
            part: LogPart::Update,
            level: LogLevel::Error,
            ..fault(why)
        },
    });
}

pub(crate) fn plane_lost(hub: &Hub, why: &Failure) {
    hub.log(LogRecord {
        level: LogLevel::Warning,
        part: LogPart::Tasks,
        ..fault(why)
    });
}

pub(crate) fn plane_back(hub: &Hub, after: Duration) {
    let text = format!("Plane answers again after {}", span(after));
    hub.log(record(LogLevel::Info, LogPart::Tasks, text));
}

/// Said once, when murmur learns it, and not for each task.
pub(crate) fn plane_leaves_out(hub: &Hub, lack: &PlaneLack) {
    let off: Vec<_> = lack.off.iter().map(|part| part.word()).collect();
    let name: String = lack.name.chars().filter(|c| !c.is_control()).collect();
    let text = format!(
        "{name} has this turned off in Plane, so murmur leaves it out: {}",
        off.join(", ")
    );
    hub.log(record(LogLevel::Info, LogPart::Tasks, text));
}

/// A sound or a pop-up that nobody got.
pub(crate) fn not_shown(house: &House, what: &str, why: &Failure) {
    let mut fault = fault(why);
    fault.text = format!("{what}: {}", fault.text);
    // The desktop says it, and any program could say that it is the desktop.
    fault.text = fault
        .text
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_SAID)
        .collect();
    fault.code = fault.code.chars().take(40).collect();
    house.first().hub.fleet.journal.write(LogRecord {
        level: LogLevel::Warning,
        part: LogPart::Notices,
        ..fault
    });
}

/// A copy or a paste: how much it was, and what the other program offered. Any program could
/// say this, so each part is short and one line.
pub(crate) fn clipboard(house: &House, used: &ClipboardUse) {
    let short = |words: &str, most: usize| -> String {
        let words = words.chars().filter(|c| !c.is_control());
        words.take(most).collect()
    };
    let did = match used.act.as_str() {
        "copy" => "Shared from the clipboard",
        "add" => "Added from the clipboard",
        _ => "Put on the clipboard",
    };
    let names = used.offered.iter().take(20).map(|name| short(name, 60));
    let names: Vec<_> = names.collect();
    let mut text = match used.found.as_str() {
        "" => format!("{did}: nothing"),
        found => format!("{did}: {}", short(found, 80)),
    };
    if !used.through.is_empty() {
        text += &format!(". Read through {}", short(&used.through, 20));
    }
    if !used.keys.is_empty() {
        text += &format!(". Keys: {}", short(&used.keys, 120));
    }
    if !names.is_empty() {
        text += &format!(". The program offered {}", names.join(", "));
    }
    if !used.told.is_empty() {
        text += &format!(". The Human was told {}", short(&used.told, 80));
    }
    let record = match used.failure.as_ref().or(used.untold.as_ref()) {
        Some(why) => LogRecord {
            level: LogLevel::Warning,
            part: LogPart::Clipboard,
            text,
            ..fault(why)
        },
        // Files were on offer, and only text came. The Human most likely wanted the files.
        None if used.offered.iter().any(|name| name.contains("files"))
            && used.found.starts_with("text") =>
        {
            LogRecord {
                why: "the program offered files, but gave none".into(),
                ..record(LogLevel::Warning, LogPart::Clipboard, text)
            }
        }
        None => record(LogLevel::Info, LogPart::Clipboard, text),
    };
    house.first().hub.fleet.journal.write(record);
}

/// Which machine has the web page, as far as it is about this one, and why.
pub(crate) fn page(house: &House, serves: bool, why: &str) {
    let text = match serves {
        true => format!("This machine serves the web page now, because {why}"),
        false => "This machine does not serve the web page any more".into(),
    };
    let record = record(LogLevel::Info, LogPart::Screens, text);
    house.first().hub.fleet.journal.write(record);
}

pub(crate) fn signed_in(hub: &Hub, name: &Label, from: IpAddr) {
    let text = format!("The device {name} signed in on the web page, from {from}");
    hub.log(record(LogLevel::Info, LogPart::Login, text));
}

/// Also if nothing was compared. What was typed never comes here.
pub(crate) fn sign_in_failed(hub: &Hub, name: &Label, from: IpAddr, error: &DaemonError) {
    let fault = fault(&Failure::from(error));
    hub.log(LogRecord {
        level: LogLevel::Warning,
        part: LogPart::Login,
        text: format!(
            "The device {name} at {from} did not get into the web page. {}",
            fault.text
        ),
        ..fault
    });
}

pub(crate) fn ended_all(hub: &Hub, count: usize) {
    let text = format!("The Human ended {count} signed-in devices of the web page");
    hub.log(record(LogLevel::Info, LogPart::Login, text));
}
