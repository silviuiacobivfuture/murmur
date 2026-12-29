//! What a new lead has to know, kept until it surely has it. The hook that
//! fetches it can be stopped before Claude has read it, and the daemon can end.

use murmur_engine::{Engine, EngineError};
use serde::{Deserialize, Serialize};

use crate::DaemonError;

const SUMMARY: &str = "handover";

/// Kept as it was made, since it tells what the lead before did.
#[derive(Serialize, Deserialize)]
struct Summary {
    claude_session: String,
    text: String,
}

fn load(engine: &Engine) -> Option<Summary> {
    let stored = engine.setting(SUMMARY).ok().flatten()?;
    serde_json::from_slice(&stored).ok()
}

/// To be called before the new one is chosen. One that leads without a summary
/// would be worse than a summary for nobody.
pub(super) fn save(engine: &Engine, claude_session: &str, text: &str) -> Result<(), DaemonError> {
    let summary = Summary {
        claude_session: claude_session.into(),
        text: text.into(),
    };
    let json = serde_json::to_vec(&summary).map_err(|_| EngineError::Internal)?;
    Ok(engine.set_setting(SUMMARY, &json)?)
}

/// For the Claude that did not confirm it yet, while it leads.
pub(super) fn unread(
    engine: &mut Engine,
    claude_session: &str,
) -> Result<Option<String>, DaemonError> {
    tidy(engine)?;
    let summary = load(engine).filter(|one| one.claude_session == claude_session);
    Ok(summary.map(|one| one.text))
}

fn leads(engine: &mut Engine, claude_session: &str) -> bool {
    let lead = engine.lead();
    lead.is_some() && engine.address(claude_session).ok() == lead
}

/// The Claude has it.
pub(crate) fn confirm(engine: &Engine, claude_session: &str) -> Result<(), DaemonError> {
    match load(engine).is_some_and(|one| one.claude_session == claude_session) {
        true => Ok(engine.set_setting(SUMMARY, &[])?),
        false => Ok(()),
    }
}

/// Forgets it once somebody else leads, also if that one is chosen again.
pub(super) fn tidy(engine: &mut Engine) -> Result<(), DaemonError> {
    match load(engine) {
        Some(one) if !leads(engine, &one.claude_session) => Ok(engine.set_setting(SUMMARY, &[])?),
        _ => Ok(()),
    }
}
