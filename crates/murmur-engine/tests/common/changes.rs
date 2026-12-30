//! Asking for changes and saying yes, as the daemon does it for the Human.

use murmur_core::Policy;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    AgentRef, ApprovalOf, Author, Change, EntryId, NamedChange, Outcome, PlaneId, ProjectRef,
};

use super::key;

pub fn at(seed: u8, agent: &str) -> AgentRef {
    AgentRef {
        machine: key(seed).id(),
        agent: agent.parse().unwrap(),
    }
}

pub fn room(policy: Option<Policy>) -> NamedChange {
    Change::Approval {
        of: ApprovalOf::Room,
        policy,
    }
}

pub fn agent(agent: &str, policy: Option<Policy>) -> NamedChange {
    Change::Approval {
        of: ApprovalOf::Agent(agent.parse().unwrap()),
        policy,
    }
}

pub fn on(machine: &str, policy: Option<Policy>) -> NamedChange {
    Change::Approval {
        of: ApprovalOf::Machine(machine.parse().unwrap()),
        policy,
    }
}

/// Lets the room's setting count for an agent that came later.
pub fn include(agent: &str) -> NamedChange {
    Change::Include {
        agent: agent.parse().unwrap(),
        settings: Vec::new(),
    }
}

/// Gives an agent the project with this key, or none.
pub fn work(agent: &str, key: Option<&str>) -> NamedChange {
    Change::Work {
        agent: agent.parse().unwrap(),
        project: key.map(|key| ProjectRef {
            id: PlaneId(format!("id-{key}")),
            key: key.into(),
            review: None,
        }),
    }
}

pub fn outcome(engine: &Engine, change: NamedChange) -> Outcome {
    let change = engine.meant(change).unwrap();
    engine.outcome(&change).unwrap()
}

pub fn ask(engine: &mut Engine, by: Author, change: NamedChange) -> Result<EntryId, EngineError> {
    let change = engine.meant(change)?;
    engine.ask_change(by, change, "because", 1_000)
}

/// Says yes to what is shown now.
pub fn accept(engine: &mut Engine, id: EntryId) -> Result<(), EngineError> {
    let shown = engine.change_asked(id)?;
    let seen = engine.outcome(&shown)?.seen;
    engine.answer_change(id, true, &seen, 1_000)
}

/// What the Human does by themselves.
pub fn yes(engine: &mut Engine, change: NamedChange) {
    let id = ask(engine, Author::Human, change).unwrap();
    accept(engine, id).unwrap();
}

/// What decides about a message, such as "auto room".
pub fn why(engine: &Engine, from: &str, to: &str) -> String {
    use murmur_core::Line;
    let verdict = engine.why(&from.parse().unwrap(), &to.parse().unwrap());
    let verdict = verdict.unwrap();
    let line = match verdict.because {
        Line::Agent => "agent",
        Line::Room => "room",
        Line::Machine => "machine",
        Line::Default => "default",
        Line::Kept => "kept",
    };
    format!("{:?} {line}", verdict.policy).to_lowercase()
}

/// Everything about how the room works that must be the same on all machines of a
/// Human. The time at which something arrived is not.
pub fn view(engine: &Engine) -> String {
    let mut settings = engine.room_settings();
    for text in [
        &mut settings.purpose,
        &mut settings.done,
        &mut settings.rules,
    ] {
        text.at = 0;
    }
    // Which others are there is known from the machines, and not from the log.
    settings.agents.retain(|one| one.project.is_some());
    settings.lacks.clear();
    let mut changes = engine.changes();
    for change in &mut changes {
        change.at = 0;
        // Depends on which agents of other machines are known.
        change.outcome = None;
    }
    changes.sort_by_key(|change| change.id);
    format!("{settings:#?} {changes:#?}")
}
