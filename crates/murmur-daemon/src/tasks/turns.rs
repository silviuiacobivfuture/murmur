//! How the last turn of agents ended, as their hooks saw it. It is kept, so that
//! nobody is called silent after a restart who only waits for something.

use std::collections::BTreeMap;

use murmur_core::Label;
use murmur_engine::{Engine, EngineError};
use murmur_proto::TurnEnd;

/// In the settings of the room, by Claude session.
const TURNS: &str = "task_turns";
/// Of the kind of an error, in characters.
const MAX_KIND: usize = 60;

type Turns = BTreeMap<String, TurnEnd>;

fn load(engine: &Engine) -> Result<Turns, EngineError> {
    let stored = engine.setting(TURNS)?;
    let read = |json: Vec<u8>| serde_json::from_slice(&json).ok();
    Ok(stored.and_then(read).unwrap_or_default())
}

/// Notes a report. An end that says nothing leaves what was known, and with the
/// next turn all of it is over.
pub(crate) fn note(
    engine: &mut Engine,
    session: &str,
    working: bool,
    end: Option<TurnEnd>,
) -> Result<(), EngineError> {
    let before = load(engine)?;
    let mut turns = before.clone();
    if working {
        turns.remove(session);
    } else if let Some(end) = end {
        let end = match end {
            TurnEnd::Error { kind } => TurnEnd::Error {
                kind: kind.chars().take(MAX_KIND).collect(),
            },
            end => end,
        };
        turns.insert(session.to_owned(), end);
    }
    if turns == before {
        return Ok(());
    }
    turns.retain(|session, _| !engine.agents_where(|one| one == session).is_empty());
    let json = serde_json::to_vec(&turns).unwrap_or_default();
    engine.set_setting(TURNS, &json)
}

/// Its Claude ended, and with it whatever ran in the background.
pub(crate) fn claude_ended(
    engine: &mut Engine,
    session: &str,
    now: u64,
) -> Result<(), EngineError> {
    engine.agent_offline(session, now)?;
    note(engine, session, true, None)
}

/// For `Facts::turns`.
pub(crate) fn own(engine: &Engine) -> BTreeMap<Label, TurnEnd> {
    let turns = load(engine).unwrap_or_default().into_iter();
    let named = turns.filter_map(|(session, end)| {
        let names = engine.agents_where(|one| one == session);
        Some((names.into_iter().next()?, end))
    });
    named.collect()
}
