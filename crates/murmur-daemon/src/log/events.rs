//! Records about logging in, updates and Plane, each in one place.

use std::time::Duration;

use murmur_proto::{
    Failure, LogLevel, LogPart, LogRecord, LoginAsk, LoginReply, PlaneLack, Update,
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

/// Which machine has the web page, as far as it is about this one.
pub(crate) fn page(house: &House, serves: bool, stands_in_for: Option<String>) {
    let text = match (serves, stands_in_for) {
        (true, Some(main)) => {
            format!("This machine serves the web page now, because {main} is away")
        }
        (true, None) => "This machine serves the web page now".into(),
        (false, _) => "This machine does not serve the web page any more".into(),
    };
    let record = record(LogLevel::Info, LogPart::Screens, text);
    house.first().hub.fleet.journal.write(record);
}
