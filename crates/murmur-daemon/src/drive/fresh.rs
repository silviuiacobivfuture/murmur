//! A new conversation in the Claude of an agent, which stays the same agent.
//!
//! Claude Code gives a new conversation a new ID, and nobody enabled that one. So the agent
//! goes along only if murmur itself asked for it: the order has an ID that nobody can guess,
//! the module in the Claude shows it before it begins (`Freshed` without anything) and again
//! with the new session, and both only for the session that the order was for.

use murmur_core::Address;
use murmur_engine::EngineError;
use murmur_proto::{
    Activity, AgentStatus, DriveOrder, DriveReply, FreshAsk, LogLevel, LogPart, MAX_RUN_WORDS,
    RunState,
};

use super::{Who, find, kept, mark, no_way};
use crate::{
    DaemonError, DriveError,
    hub::{Hub, lock, now},
    limits, log, start,
};

/// The longest reason that the module can give.
const MAX_WHY: usize = 400;

/// Asks first, then tells the Claude. It happens when the turn of the agent is over.
pub(super) fn begin(hub: &Hub, agent: &Address, ask: FreshAsk) -> Result<DriveReply, DaemonError> {
    let here = find(hub, &agent.agent)?;
    let name = agent.agent.to_string();
    if ask.conversation != mark(&here.session) {
        return Err(DriveError::Moved(name).into());
    }
    if let Some(error) = no_way(&here, &agent.agent) {
        return Err(error.into());
    }
    let words = ask.words.trim();
    if words.len() > MAX_RUN_WORDS {
        return Err(DriveError::TooLong.into());
    }
    if !ask.sure {
        let works = here.status == AgentStatus::Working;
        let lines = questions(hub, agent, works)?;
        return Ok(DriveReply::Asks {
            lines,
            password: false,
        });
    }
    let id = start::letters::<16>()?;
    hub.with(|active| {
        kept::change(&active.engine, &here.session, |kept| {
            let is_open = |id: &str| {
                let mut runs = kept.runs.iter();
                runs.any(|run| run.id == id && run.state.is_open())
            };
            // One whose Claude ended in the middle does not count any more.
            if kept.fresh.as_ref().is_some_and(|(id, _)| is_open(id)) {
                return Err(DriveError::FreshWaits(name.clone()).into());
            }
            kept.add(kept::begun(&id, "clear", words, Who::Human));
            kept.fresh = Some((id.clone(), false));
            Ok(())
        })
    })?;
    let order = DriveOrder::Fresh {
        id: id.clone(),
        words: words.to_owned(),
    };
    if !hub.fleet.drive.send(&here.session, order) {
        super::listen::lost(hub, &here.session)?;
    }
    hub.fleet.drive.touch(&here.session);
    hub.changed();
    Ok(DriveReply::Began { id })
}

/// What stays and what goes.
fn questions(hub: &Hub, agent: &Address, works: bool) -> Result<Vec<String>, DaemonError> {
    let (leads, helpers) = hub.with(|active| {
        let engine = &active.engine;
        let helpers = engine.subagents().remove(&agent.agent);
        let count = helpers.map_or(0, |all| all.len());
        Ok::<_, DaemonError>((engine.lead().is_some_and(|lead| lead == *agent), count))
    })?;
    let mut lines = vec![
        format!("{agent} forgets this conversation and begins an empty one."),
        "It keeps its name, its room, its roles, its tasks and its notes.".to_owned(),
    ];
    if leads {
        lines.push("It stays the lead of the room.".into());
    }
    if helpers > 0 {
        lines.push("The work of its running subagents is lost.".into());
    }
    lines.push("The chat in murmur stays as it is.".into());
    if works {
        lines.push("It works now, so murmur does this when its turn is over.".into());
    }
    Ok(lines)
}

/// What the module says about an order. With nothing, it asks whether it may begin.
pub(super) fn done(
    hub: &Hub,
    session: &str,
    id: &str,
    (to, why): (Option<String>, &str),
) -> Result<(), DaemonError> {
    let is_there = hub.fleet.drive.is_listening(session);
    hub.with(|active| {
        active.engine.address(session)?;
        kept::change(&active.engine, session, |kept| {
            let begun = match &kept.fresh {
                // Without its Claude it was lost before it began, and that stays so.
                Some((wanted, begun)) if wanted == id && (*begun || is_there) => *begun,
                _ => return Err(DriveError::FreshGone.into()),
            };
            if to.is_some() {
                return match begun {
                    true => Ok(()),
                    false => Err(DriveError::FreshGone.into()),
                };
            }
            let is_over = !why.is_empty();
            kept.fresh = (!is_over).then(|| (id.to_owned(), true));
            let state = match is_over {
                true => {
                    let why = why[..why.floor_char_boundary(MAX_WHY)].to_owned();
                    let command = "clear".to_owned();
                    kept::failed(&DriveError::Failed { command, why }.into())
                }
                false => RunState::Works,
            };
            kept.end(id, state);
            Ok(())
        })
    })?;
    if let Some(to) = to {
        carry(hub, session, &to, id)?;
    }
    hub.fleet.drive.touch(session);
    hub.changed();
    hub.tell(Activity::HistoryChanged);
    Ok(())
}

/// From here on the agent is the Claude session `to`.
fn carry(hub: &Hub, from: &str, to: &str, id: &str) -> Result<(), DaemonError> {
    let is_taken = hub.with(|active| Ok::<_, DaemonError>(active.engine.address(to).is_ok()))?;
    if !start::is_id(to) || is_taken {
        return Err(DriveError::FreshGone.into());
    }
    let name = hub.update(|engine| {
        engine.carry_agent(from, to, now())?;
        limits::carry(engine, from, to)?;
        Ok::<_, EngineError>(engine.agents_where(|one| one == to).pop())
    })?;
    hub.with(|active| {
        start::carry(&active.engine, from, to)?;
        kept::carry(&active.engine, from, to, |kept| {
            kept.fresh = None;
            let text = "The agent is in a new conversation.".to_owned();
            let (is_cut, at) = (false, now());
            kept.end(id, RunState::Done { text, is_cut, at });
        })
    })?;
    hub.fleet.drive.carry(from, to);
    let mut launched = lock(&hub.fleet.launched);
    if let Some(launcher) = launched.remove(from) {
        launched.insert(to.to_owned(), launcher);
    }
    drop(launched);
    if let Some(name) = name {
        let text = format!("The Human began a new conversation in {name}");
        hub.log(log::record(LogLevel::Info, LogPart::Agents, text));
    }
    Ok(())
}
