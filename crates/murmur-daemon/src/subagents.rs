//! What the Human writes to one subagent of an agent, and the hooks that run in
//! subagents. Those run after every tool, so nothing is written or told to anybody
//! while there is nothing new.

use std::sync::Arc;

use murmur_core::{Address, Recipient};
use murmur_engine::{Draft, Engine, EngineError};
use murmur_proto::{
    Activity, Delivery, EndedSubagent, Facts, NamedSubagent, Reply, Sender, Sent, Subagent,
    SubagentAsk, SubagentEnd,
};

use crate::{
    DaemonError, handover,
    hub::{Active, Hub, now},
    limits,
    requests::After,
};

/// A subagent runs now. Two hooks tell about it, and it counts once for a limit.
pub(crate) fn runs(
    engine: &mut Engine,
    claude_session: &str,
    id: &str,
    kind: &str,
) -> Result<(), EngineError> {
    if !engine.knows_subagent(claude_session, id)? {
        limits::starts_subagent(engine, claude_session)?;
    }
    engine.subagent_runs(claude_session, id, kind, now())
}

pub(crate) fn handle(hub: &Arc<Hub>, ask: SubagentAsk) -> Result<(Reply, After), DaemonError> {
    match ask {
        SubagentAsk::Tell {
            agent,
            subagent,
            text,
            through,
        } => {
            let sent = match through {
                true => tell_through(hub, agent, &subagent, &text)?,
                false => tell(hub, agent, &subagent, text)?,
            };
            hub.tell(Activity::HistoryChanged);
            Ok((
                Reply::Sent {
                    messages: vec![sent],
                },
                After::Nothing,
            ))
        }
        SubagentAsk::Take {
            claude_session,
            id,
            kind,
        } => {
            if !hub.with(|active| active.engine.knows_subagent(&claude_session, &id))? {
                hub.update(|engine| runs(engine, &claude_session, &id, &kind))?;
            }
            take(hub, &claude_session, &id)
        }
        SubagentAsk::Stop {
            claude_session,
            id,
            said,
            ends,
            failed,
            ..
        } => {
            if !ends {
                let taken = take(hub, &claude_session, &id)?;
                if let (Reply::Items { items }, _) = &taken
                    && !items.is_empty()
                {
                    return Ok(taken);
                }
            }
            let how = match failed {
                true => SubagentEnd::Failed,
                false => SubagentEnd::Done,
            };
            hub.update(|engine| engine.subagent_ended(&claude_session, &id, how, &said, now()))?;
            Ok((Reply::Items { items: vec![] }, After::Nothing))
        }
    }
}

fn take(hub: &Arc<Hub>, claude_session: &str, id: &str) -> Result<(Reply, After), DaemonError> {
    let (items, handed) = handover::take_for_subagent(hub, claude_session, id)?;
    let after = match items.is_empty() {
        true => After::Nothing,
        false => After::Handed(handed),
    };
    Ok((Reply::Items { items }, after))
}

/// Those that run, and those that ended a short time ago.
type Known = (Vec<Subagent>, Vec<EndedSubagent>);

/// Who runs or ran lately for an agent, as its machine says.
fn known(hub: &Hub, active: &Active, agent: &Address) -> Result<Option<Known>, EngineError> {
    let engine = &active.engine;
    let machine = engine.find_agent(agent)?;
    let facts = match machine == engine.id() {
        true => Some(Facts {
            subagents: engine.subagents(),
            ended_subagents: engine.ended_subagents(now()),
            ..Facts::default()
        }),
        false => hub.fleet.of(machine),
    };
    Ok(facts.map(|mut facts| {
        (
            facts.subagents.remove(&agent.agent).unwrap_or_default(),
            facts
                .ended_subagents
                .remove(&agent.agent)
                .unwrap_or_default(),
        )
    }))
}

fn name(hub: &Hub, agent: &Address, id: &str) -> Result<NamedSubagent, DaemonError> {
    hub.with(|active| {
        let known = known(hub, active, agent)?;
        let known = known
            .as_ref()
            .map(|(running, ended)| (&**running, &**ended));
        active.engine.name_subagent(agent, id, known)
    })
}

fn tell(hub: &Hub, agent: Address, id: &str, text: String) -> Result<Sent, DaemonError> {
    let subagent = name(hub, &agent, id)?;
    let (id, state) = hub.update(|engine| {
        let id = engine.tell_subagent(&agent, &subagent, text, now())?;
        Ok::<_, DaemonError>((id, engine.state(id)))
    })?;
    Ok(Sent {
        id,
        to: agent,
        state: state.unwrap_or(Delivery::Queued),
    })
}

/// Asks the agent to pass the words on. Claude Code lets it wake a subagent that
/// ended, which no hook can do.
fn tell_through(hub: &Hub, agent: Address, id: &str, text: &str) -> Result<Sent, DaemonError> {
    let (subagent, has_ended) = match name(hub, &agent, id) {
        Ok(subagent) => (subagent, false),
        Err(DaemonError::Engine(EngineError::SubagentEnded(subagent))) => (subagent, true),
        // It ended so long ago that nobody says anything about it any more.
        Err(DaemonError::Engine(EngineError::UnknownSubagent(_))) => {
            let check = |active: &mut Active| active.engine.name_subagent(&agent, id, None);
            (hub.with(check)?, true)
        }
        Err(error) => return Err(error),
    };
    let draft = Draft {
        text: request(&subagent, has_ended, text),
        ..Draft::default()
    };
    let to = Recipient::Agent(agent);
    let sent = hub.update(|engine| engine.send(Sender::User, &to, draft, now()))?;
    let sent = sent.into_iter().next();
    sent.ok_or(EngineError::Internal.into())
}

fn request(subagent: &NamedSubagent, has_ended: bool, text: &str) -> String {
    let id = &subagent.id;
    let who = match subagent.title() {
        title if title == *id => id.clone(),
        title => format!("{id}, {title}"),
    };
    let ended = match has_ended {
        true => " It ended, and your message wakes it.",
        false => "",
    };
    let words: String = text.lines().map(|line| format!("\n> {line}")).collect();
    format!(
        "Give the words below to your subagent {who}. Use the SendMessage tool with the \
         receiver {id}.{ended} Send the words as they are, and say that they are from me. If \
         this is not possible, tell me why.\n{words}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_is_told_whom_to_wake_and_with_which_words() {
        let mut subagent = NamedSubagent {
            id: "a1".into(),
            ..NamedSubagent::default()
        };
        let text = request(&subagent, true, "Look at b.rs\ntoo");
        assert!(text.starts_with("Give the words below to your subagent a1. Use"));
        assert!(text.contains("It ended"));
        assert!(text.ends_with("\n\n> Look at b.rs\n> too"), "{text}");
        subagent.kind = "Explore".into();
        let text = request(&subagent, false, "x");
        assert!(text.contains("subagent a1, Explore. Use"), "{text}");
        assert!(!text.contains("It ended"));
    }
}
