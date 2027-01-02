//! The Claudes that murmur started here, which outlast a restart of the daemon.

use murmur_engine::{Engine, EngineError};
use murmur_proto::StartedAgent;
use serde::{Deserialize, Serialize};

use crate::DaemonError;

/// Where a Claude runs. Each has a list of its own: a murmur up to 0.6.0 takes all
/// in the first one for Claudes without a terminal, and wakes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Background,
    Window,
}

impl Place {
    const BOTH: [Self; 2] = [Self::Background, Self::Window];

    fn key(self) -> &'static str {
        match self {
            Self::Background => "started",
            Self::Window => "started_windows",
        }
    }

    pub(super) fn of(window: bool) -> Self {
        match window {
            true => Self::Window,
            false => Self::Background,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Started {
    pub(super) claude_session: String,
    pub(super) folder: String,
    /// It ended, rather than being put to sleep. Only the Human starts it again.
    #[serde(default)]
    pub(super) ended: bool,
    /// Of the texts in the system prompt with which it began, see `CONTEXT_MARKS`.
    #[serde(default)]
    pub(super) marks: String,
}

/// Those at one place that are still agents of this room.
pub(super) fn all(engine: &Engine, place: Place) -> Vec<Started> {
    let stored = engine.setting(place.key()).ok().flatten();
    // If this is damaged, their terminals ask, as for any other Claude.
    let stored: Option<Vec<Started>> = stored.and_then(|json| serde_json::from_slice(&json).ok());
    let mut all = stored.unwrap_or_default();
    all.retain(|one| {
        !engine
            .agents_where(|id| id == one.claude_session)
            .is_empty()
    });
    all
}

fn save(engine: &Engine, place: Place, all: &[Started]) -> Result<(), DaemonError> {
    let json = serde_json::to_vec(all).map_err(|_| EngineError::Internal)?;
    Ok(engine.set_setting(place.key(), &json)?)
}

/// Where a Claude that murmur started is, or was.
pub(super) fn place_of(engine: &Engine, session: &str) -> Option<Place> {
    let is_in = |place: &Place| {
        let mut all = all(engine, *place).into_iter();
        all.any(|one| one.claude_session == session)
    };
    Place::BOTH.into_iter().find(is_in)
}

/// See `Started::marks`.
pub(super) fn marks_of(engine: &Engine, session: &str) -> String {
    let mut all = Place::BOTH.into_iter().flat_map(|place| all(engine, place));
    let found = all.find(|one| one.claude_session == session);
    found.map(|one| one.marks).unwrap_or_default()
}

/// It is at this place from now on, and at no other.
pub(super) fn add(engine: &Engine, place: Place, one: Started) -> Result<(), DaemonError> {
    forget(engine, &one.claude_session)?;
    let mut known = all(engine, place);
    known.push(one);
    save(engine, place, &known)
}

pub(super) fn set_ended(engine: &Engine, session: &str, ended: bool) -> Result<(), DaemonError> {
    let Some(place) = place_of(engine, session) else {
        return Ok(());
    };
    let mut known = all(engine, place);
    for one in &mut known {
        if one.claude_session == session && one.ended != ended {
            one.ended = ended;
            return save(engine, place, &known);
        }
    }
    Ok(())
}

/// The same agent in a new conversation of the same Claude.
pub(crate) fn carry(engine: &Engine, from: &str, to: &str) -> Result<(), DaemonError> {
    for place in Place::BOTH {
        let stored = engine.setting(place.key())?;
        let stored = stored.and_then(|json| serde_json::from_slice::<Vec<Started>>(&json).ok());
        let mut known = stored.unwrap_or_default();
        if let Some(one) = known.iter_mut().find(|one| one.claude_session == from) {
            to.clone_into(&mut one.claude_session);
            save(engine, place, &known)?;
        }
    }
    Ok(())
}

pub(super) fn forget(engine: &Engine, session: &str) -> Result<(), DaemonError> {
    if let Some(place) = place_of(engine, session) {
        let mut known = all(engine, place);
        known.retain(|one| one.claude_session != session);
        save(engine, place, &known)?;
    }
    Ok(())
}

/// All of them, for screens.
pub(super) fn agents(engine: &Engine) -> Vec<StartedAgent> {
    let mut found = Vec::new();
    for place in Place::BOTH {
        for one in all(engine, place) {
            let names = engine.agents_where(|id| id == one.claude_session);
            found.extend(names.into_iter().map(|agent| StartedAgent {
                agent,
                window: place == Place::Window,
            }));
        }
    }
    found
}
