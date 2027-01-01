//! What lets the Human steer agents, added to the sample room.

use std::collections::BTreeMap;

use murmur_core::Address;
use murmur_proto::{
    Event, Facts, Failure, Question, Reason, Status, Subagent, Update, Warning, WarningKind,
};

use super::data::{MINUTE, event, label, now};

/// Reasons, a question, a lead, versions, subagents and a restart.
pub fn steering(status: &mut Status) {
    status.approvals[0].reason = Some(Reason {
        why: "The login test fails since its change to the token format".into(),
        next: "I merge once it confirms".into(),
        task: None,
        together: false,
    });
    status.questions = vec![event(
        81,
        (2, "build-box"),
        3,
        Event::Question(Question {
            from: label("nightly"),
            text: "Which SDK should the Windows build use?".into(),
            why: "The newer one drops Windows 10".into(),
            options: vec!["Keep the old one".into(), "Use the newer one".into()],
        }),
    )];
    let agent = status.machines[0].agents[0].name.clone();
    status.lead = Some(Address {
        agent: agent.clone(),
        machine: status.machines[0].name.clone(),
    });
    let one = |id: &str, kind: &str| Subagent {
        id: id.into(),
        kind: kind.into(),
        since: now() - 2 * MINUTE,
        ..Subagent::default()
    };
    let facts = |update| Facts {
        version: "0.1.2".into(),
        update,
        subagents: BTreeMap::new(),
        restartable: Vec::new(),
        policy: None,
        ..Facts::default()
    };
    let mut own = facts(Some(Update::Current));
    let running = vec![one("1", "Explore"), one("2", "Explore"), one("3", "Plan")];
    own.subagents.insert(agent.clone(), running);
    own.restartable.push(agent);
    status.machines[0].facts = Some(own);
    status.machines[1].facts = Some(facts(Some(Update::Running)));
}

/// What the first machine warns of: `disk`, `hot` or `memory`. It is in its facts too.
pub fn warn(what: &str, status: &mut Status) -> Option<Failure> {
    let (kind, about, message, fix) = match what {
        "disk" => (
            WarningKind::DiskFull,
            "/",
            "the disk / on station is almost full",
            "run `murmur machines disk` to see what fills it",
        ),
        "hot" => (
            WarningKind::TooHot,
            "Processor",
            "the processor of station is too hot: 101 °C (limit 100 °C)",
            "close programs that work hard, and keep its air openings free. \
             `murmur machines show` names the busy programs",
        ),
        "memory" => (
            WarningKind::MemoryShort,
            "",
            "station has almost no memory left",
            "close programs. `murmur machines show` names the largest",
        ),
        _ => return None,
    };
    let facts = status.machines[0].facts.as_mut().unwrap();
    facts.warnings.push(Warning {
        kind,
        about: about.into(),
        since: now(),
        heat: None,
        limit: None,
    });
    let code = match kind {
        WarningKind::DiskFull => "machine.disk_full",
        WarningKind::TooHot => "machine.too_hot",
        _ => "machine.memory_short",
    };
    Some(Failure {
        code: code.into(),
        message: message.into(),
        why: "it is so for some minutes".into(),
        fix: fix.into(),
    })
}
