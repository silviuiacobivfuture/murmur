//! The start of a Claude as it sees it: its hook shows the key, and it becomes what
//! the Human asked for.

use std::path::Path;

use murmur_core::Recipient;
use murmur_engine::{Draft, Engine, EngineError};
use murmur_proto::{
    AgentRef, AgentRoles, Author, Change, Failure, NewAgent, RoomPatch, Sender, StartStep,
};

use super::{
    State,
    claude::is_id,
    known::{self, Place, Started},
    options::LEAD,
    state::{Attempt, What},
    summary,
};
use crate::{
    DaemonError, RoleError,
    handover::Handed,
    house::House,
    hub::{Active, now},
};

/// Claude Code moves longer text from hooks to a file. The hook adds who the new
/// one is and whom it can work with.
const HANDOVER: usize = 7_000;

/// What a Claude that starts gets.
#[derive(Default)]
pub(crate) struct Joined {
    /// What a lead has to know.
    pub(crate) text: String,
    pub(crate) handed: Option<Handed>,
    /// It is an agent now that does not lead.
    pub(crate) is_agent: bool,
}

/// Nothing unless murmur started it here, which its key shows. It becomes an agent
/// with this. Until a lead confirms that it has its summary, it can ask again, also
/// without the key, but only while it leads.
pub(crate) fn handover(
    house: &House,
    claude_session: &str,
    key: &str,
) -> Result<Joined, DaemonError> {
    if let Some(room) = house.room_with(claude_session)
        && !room.hub.is_removed()
    {
        let unread = |active: &mut Active| summary::unread(&mut active.engine, claude_session);
        if let Some(text) = room.hub.with(unread)? {
            return Ok(Joined {
                text,
                handed: Some(Handed::summary(&room.hub, claude_session)),
                is_agent: false,
            });
        }
    }
    let starts = &house.first().hub.fleet.starts;
    let Some((id, machine)) = starts.with_key(key).filter(|_| is_id(claude_session)) else {
        return Ok(Joined::default());
    };
    let mut rooms = house.rooms().into_iter();
    let Some(room) = rooms.find(|room| room.hub.key.id() == machine) else {
        return Ok(Joined::default());
    };
    let taken = room
        .hub
        .update(|engine| take(engine, starts, claude_session, &id));
    match taken {
        Ok(Taken::Nothing) => Ok(Joined::default()),
        Ok(Taken::Agent) => Ok(Joined {
            is_agent: true,
            ..Joined::default()
        }),
        Ok(Taken::Lead(text)) => Ok(Joined {
            text,
            handed: Some(Handed::summary(&room.hub, claude_session)),
            is_agent: false,
        }),
        Err(error) => {
            starts.fail(&id, Failure::from(&error));
            room.hub.changed();
            Err(error)
        }
    }
}

enum Taken {
    Nothing,
    Agent,
    Lead(String),
}

fn take(
    engine: &mut Engine,
    starts: &State,
    claude_session: &str,
    id: &str,
) -> Result<Taken, DaemonError> {
    // Held to the end, so that it cannot be given up meanwhile.
    let taken = starts.with(id, |one| {
        let folder = one.folder.clone();
        let (place, marks) = (Place::of(one.window), one.marks.clone());
        let taken = match one.what.clone() {
            What::Lead { replaces, .. } => {
                if engine.last_lead().map(|lead| lead.chosen) != replaces {
                    return Err(RoleError::StartOutdated.into());
                }
                take_over(engine, claude_session, &folder, place, &marks).map(Taken::Lead)
            }
            What::New(agent) => join(engine, claude_session, &folder, place, &agent, one),
            // Its other hook tells it who it is, as at every start.
            What::Again {
                claude_session: own,
                ..
            } if own == claude_session => {
                add(engine, claude_session, &folder, place, &marks).map(|()| Taken::Nothing)
            }
            What::Again { .. } | What::Show { .. } => return Ok(Taken::Nothing),
        }?;
        if one.step != StartStep::Joined {
            one.joined();
        }
        Ok(taken)
    });
    taken.unwrap_or(Ok(Taken::Nothing))
}

fn add(
    engine: &Engine,
    session: &str,
    folder: &Path,
    place: Place,
    marks: &str,
) -> Result<(), DaemonError> {
    let one = Started {
        claude_session: session.to_owned(),
        folder: folder.to_string_lossy().into_owned(),
        ended: false,
        marks: marks.to_owned(),
    };
    known::add(engine, place, one)
}

/// Makes it an agent. That it lacks a role or its project is no reason to end it.
fn join(
    engine: &mut Engine,
    session: &str,
    folder: &Path,
    place: Place,
    wanted: &NewAgent,
    attempt: &mut Attempt,
) -> Result<Taken, DaemonError> {
    let title = folder.file_name().map(|name| name.to_string_lossy());
    let title = match &wanted.name {
        Some(name) => Some(name.as_str()),
        None => title.as_deref(),
    };
    let named = engine.enable_agent(session, wanted.name.clone(), title, folder, now());
    let address = match named {
        // Somebody else took the name since. It gets another one like it.
        Err(EngineError::Name(_)) => engine.enable_agent(session, None, title, folder, now())?,
        named => named?,
    };
    if let Err(error) = add(engine, session, folder, place, &attempt.marks) {
        let _ = engine.disable_agent(session, now());
        return Err(error);
    }
    let agent = AgentRef {
        machine: engine.id(),
        agent: address.agent.clone(),
    };
    let mut set = Ok(());
    if !wanted.roles.is_empty() {
        let patch = RoomPatch {
            roles: vec![AgentRoles {
                agent: agent.clone(),
                roles: wanted.roles.clone(),
            }],
            ..RoomPatch::default()
        };
        set = engine.set_room(Author::Human, patch, now()).map(|_| ());
    }
    if let Some(project) = &wanted.project {
        let change = Change::Work {
            agent,
            project: Some(project.clone()),
        };
        set = set.and(engine.make_change(Author::Human, change, now()));
    }
    // Screens and messages use the name that it really has.
    attempt.what = What::New(Box::new(NewAgent {
        name: Some(address.agent),
        ..wanted.clone()
    }));
    attempt.joined();
    if let Err(error) = set {
        attempt.note(Failure::from(&DaemonError::from(error)));
    }
    Ok(Taken::Agent)
}

/// Without a handover nobody becomes the lead.
fn take_over(
    engine: &mut Engine,
    session: &str,
    folder: &Path,
    place: Place,
    marks: &str,
) -> Result<String, DaemonError> {
    let text = engine.handover(HANDOVER)?;
    summary::save(engine, session, &text)?;
    let old = engine.lead();
    let new = engine.enable_lead(session, LEAD, folder, now())?;
    if let Err(error) = add(engine, session, folder, place, marks) {
        let _ = engine.disable_agent(session, now());
        return Err(error);
    }
    if let Some(old) = old {
        let draft = Draft {
            text: format!(
                "{new} is the lead now, since you were away. Stop coordinating the \
                 others. If you know something about open work that is not in murmur's history, \
                 send it to {new}."
            ),
            ..Draft::default()
        };
        // If it is gone for good, there is nobody to tell.
        let _ = engine.send(Sender::User, &Recipient::Agent(old), draft, now());
    }
    Ok(text)
}
