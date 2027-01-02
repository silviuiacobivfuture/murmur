//! How the last turn of agents ended, as their hooks saw it. It is kept, so that
//! nobody is called silent after a restart who only waits for something.

use std::collections::BTreeMap;

use murmur_core::Label;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Activity, Author, LastTurn, Reply, TurnEnd};

use crate::{
    DaemonError,
    hub::{Hub, now},
    limits,
};

/// In the settings of the room, by Claude session.
const TURNS: &str = "task_turns";
/// Of the kind of an error, in characters.
const MAX_KIND: usize = 60;

type Turns = BTreeMap<String, LastTurn>;

fn load(engine: &Engine) -> Result<Turns, EngineError> {
    let stored = engine.setting(TURNS)?;
    let read = |json: Vec<u8>| serde_json::from_slice(&json).ok();
    Ok(stored.and_then(read).unwrap_or_default())
}

fn save(engine: &Engine, mut turns: Turns) -> Result<(), EngineError> {
    turns.retain(|session, _| !engine.agents_where(|one| one == session).is_empty());
    let json = serde_json::to_vec(&turns).unwrap_or_default();
    engine.set_setting(TURNS, &json)
}

/// A turn began or ended, as the hooks of a Claude say it.
pub(crate) fn report(
    hub: &Hub,
    session: &str,
    (working, by_user): (bool, bool),
    (activity, title, answer): (Option<&str>, Option<&str>, Option<&str>),
    end: Option<TurnEnd>,
) -> Result<Reply, DaemonError> {
    let answered = hub.update(|engine| {
        let answered = match answer.filter(|_| !working) {
            Some(text) => engine.answer(session, text, now())?,
            None => false,
        };
        engine.turn(session, working, by_user, activity, title, now())?;
        if by_user {
            limits::word(engine, session)?;
        }
        note(engine, session, working, end).map(|()| answered)
    })?;
    if answered {
        hub.tell(Activity::HistoryChanged);
    }
    Ok(Reply::Done)
}

/// Notes a report. An end that says nothing leaves what was known, and the next
/// turn ends it. Only an agent that was silent stays so until it acts on a task:
/// else it would be reminded in every turn.
pub(crate) fn note(
    engine: &mut Engine,
    session: &str,
    working: bool,
    end: Option<TurnEnd>,
) -> Result<(), EngineError> {
    let mut turns = load(engine)?;
    let is_silent = turns
        .get(session)
        .is_some_and(|last| last.end == TurnEnd::Silent);
    let end = match end.filter(|_| !working) {
        Some(TurnEnd::Error { kind, until }) => TurnEnd::Error {
            kind: kind.chars().take(MAX_KIND).collect(),
            until: until.map(|until| until.chars().take(MAX_KIND).collect()),
        },
        Some(TurnEnd::Later | TurnEnd::Closed | TurnEnd::Gone) if is_silent => return Ok(()),
        Some(end) => end,
        None => {
            if !working || is_silent || turns.remove(session).is_none() {
                return Ok(());
            }
            return save(engine, turns);
        }
    };
    let last = LastTurn { end, at: now() };
    turns.insert(session.to_owned(), last);
    save(engine, turns)
}

/// The same for whoever did it. The Human has no turns.
pub(super) fn acted_by(engine: &mut Engine, by: &Author) -> Result<(), EngineError> {
    match by {
        Author::Agent(agent) => acted(engine, agent),
        Author::Human | Author::Somebody => Ok(()),
    }
}

/// It did something to a task, so it is not silent any more.
fn acted(engine: &mut Engine, agent: &Label) -> Result<(), EngineError> {
    let Some(session) = engine.session_named(agent) else {
        return Ok(());
    };
    let mut turns = load(engine)?;
    match turns.remove(&session) {
        Some(_) => save(engine, turns),
        None => Ok(()),
    }
}

/// Its Claude ended, and with it whatever ran in the background. `how` is `Closed` if it
/// said so, and else `Gone`.
pub(crate) fn claude_ended(
    engine: &mut Engine,
    session: &str,
    how: TurnEnd,
) -> Result<(), EngineError> {
    engine.agent_offline(session, now())?;
    note(engine, session, false, Some(how))
}

/// For `Facts::turns`.
pub(crate) fn own(engine: &Engine) -> BTreeMap<Label, LastTurn> {
    let turns = load(engine).unwrap_or_default().into_iter();
    let named = turns.filter_map(|(session, last)| {
        let names = engine.agents_where(|one| one == session);
        Some((names.into_iter().next()?, last))
    });
    named.collect()
}
