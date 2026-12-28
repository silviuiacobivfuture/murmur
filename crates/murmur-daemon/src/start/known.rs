//! The Claudes that murmur started here, which outlast a restart of the daemon.

use murmur_engine::{Engine, EngineError};
use serde::{Deserialize, Serialize};

use crate::DaemonError;

const STARTED: &str = "started";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Started {
    pub(super) claude_session: String,
    pub(super) folder: String,
    /// It ended, rather than being put to sleep. Only the Human starts it again.
    #[serde(default)]
    pub(super) ended: bool,
}

/// Those that are still agents of this session.
pub(super) fn all(engine: &Engine) -> Vec<Started> {
    let stored = engine.setting(STARTED).ok().flatten();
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

fn save(engine: &Engine, all: &[Started]) -> Result<(), DaemonError> {
    let json = serde_json::to_vec(all).map_err(|_| EngineError::Internal)?;
    Ok(engine.set_setting(STARTED, &json)?)
}

pub(super) fn add(engine: &Engine, one: Started) -> Result<(), DaemonError> {
    let mut known = all(engine);
    known.retain(|other| other.claude_session != one.claude_session);
    known.push(one);
    save(engine, &known)
}

/// Returns whether murmur started it.
pub(super) fn set_ended(engine: &Engine, session: &str, ended: bool) -> Result<bool, DaemonError> {
    let mut known = all(engine);
    let Some(one) = known.iter_mut().find(|one| one.claude_session == session) else {
        return Ok(false);
    };
    if one.ended != ended {
        one.ended = ended;
        save(engine, &known)?;
    }
    Ok(true)
}

pub(super) fn forget(engine: &Engine, session: &str) -> Result<(), DaemonError> {
    let mut known = all(engine);
    known.retain(|one| one.claude_session != session);
    save(engine, &known)
}
