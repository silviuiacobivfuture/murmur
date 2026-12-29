//! Asking for changes and saying yes, as the daemon does it for the Human.

use murmur_core::Policy;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    AgentRef, ApprovalOf, Author, Change, EntryId, NamedChange, Outcome, TeamPatch,
};

use super::key;

pub fn at(seed: u8, agent: &str) -> AgentRef {
    AgentRef {
        machine: key(seed).id(),
        agent: agent.parse().unwrap(),
    }
}

pub fn team(name: &str, policy: Option<Policy>) -> NamedChange {
    Change::Approval {
        of: ApprovalOf::Team(name.parse().unwrap()),
        policy,
    }
}

pub fn member_of(name: &str, agent: &str, policy: Option<Policy>) -> NamedChange {
    Change::Approval {
        of: ApprovalOf::Member {
            team: name.parse().unwrap(),
            agent: agent.parse().unwrap(),
        },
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

pub fn join(name: &str, agent: &str, member: bool) -> NamedChange {
    Change::Member {
        team: name.parse().unwrap(),
        agent: agent.parse().unwrap(),
        member,
        settings: Vec::new(),
    }
}

pub fn end(name: &str) -> NamedChange {
    Change::Team {
        team: name.parse().unwrap(),
        patch: TeamPatch {
            deleted: true,
            ..TeamPatch::default()
        },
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

/// What decides about a message, such as "auto Team shop".
pub fn why(engine: &Engine, from: &str, to: &str) -> String {
    use murmur_core::Line;
    let verdict = engine.why(&from.parse().unwrap(), &to.parse().unwrap());
    let verdict = verdict.unwrap();
    let line = match verdict.because {
        Line::Member { team } => format!("member of {team}"),
        Line::Agent => "agent".into(),
        Line::Team { team } => format!("team {team}"),
        Line::Machine => "machine".into(),
        Line::Default => "default".into(),
    };
    format!("{:?} {line}", verdict.policy).to_lowercase()
}

/// Everything about teams that must be the same on all machines of a Human. The
/// time at which something arrived is not.
pub fn view(engine: &Engine) -> String {
    let mut teams = engine.teams();
    for settings in teams.iter_mut().filter_map(|team| team.settings.as_mut()) {
        for text in [
            &mut settings.purpose,
            &mut settings.done,
            &mut settings.rules,
        ] {
            text.at = 0;
        }
    }
    let mut changes = engine.changes();
    for change in &mut changes {
        change.at = 0;
        // Depends on which agents of other machines are known.
        change.outcome = None;
    }
    changes.sort_by_key(|change| change.id);
    format!("{teams:#?} {changes:#?}")
}
