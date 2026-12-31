//! What lets the Human steer agents, added to the sample room.

use std::collections::BTreeMap;

use murmur_core::Address;
use murmur_proto::{Event, Facts, Question, Reason, Status, Subagent, Update};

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
