//! The model and the effort of an agent and of its subagents.

use murmur_core::Address;
use murmur_proto::{
    AgentStatus, Area, DriveOrder, DriveReply, DriveWay, Effort, MODEL_NOTE, RunState, SetAsk,
    Tune, TuneOf,
};

use super::{Who, find, kept};
use crate::{
    DaemonError, DriveError, StartError, fleet,
    house::House,
    hub::{Hub, now},
    human, start,
};

/// `/model opus` and `/effort high`, which murmur sets itself. In the terminal they would
/// also change what every new Claude of the Human begins with, and can ask something.
pub(super) async fn choose(
    house: &House,
    hub: &Hub,
    agent: &Address,
    (name, words): (&str, &str),
    who: Who<'_>,
) -> Result<DriveReply, DaemonError> {
    let session = find(hub, &agent.agent)?.session;
    let kept = hub.with(|active| kept::of(&active.engine, &session))?;
    let mut tune = kept.tunes.agent;
    match (name, words) {
        (_, "") => {
            let why = "Add the one that you want.".into();
            let command = name.to_owned();
            return Err(DriveError::WordsNeeded { command, why }.into());
        }
        ("model", "default") => tune.model = None,
        ("model", model) => tune.model = Some(model.to_owned()),
        (_, "auto") => tune.effort = None,
        (_, effort) => {
            let known = Effort::from_word(effort);
            tune.effort = Some(known.ok_or_else(|| DriveError::Effort(effort.to_owned()))?);
        }
    }
    let wanted = SetAsk {
        of: TuneOf::Agent,
        tune: tune.clone(),
        sure: false,
    };
    let reply = set(house, hub, agent, wanted, who).await?;
    if reply != DriveReply::Set {
        return Ok(reply);
    }
    let text = match tune.is_empty() {
        true => "The agent uses its own model and effort again, from its next step on.".into(),
        false => format!("The agent uses {} from its next step on.", tune.words()),
    };
    let id = start::letters::<8>()?;
    let mut run = kept::begun(&id, name, words, who);
    run.state = RunState::Done {
        text,
        is_cut: false,
        at: now(),
    };
    hub.with(|active| {
        kept::change(&active.engine, &session, |kept| {
            kept.add(run);
            Ok(())
        })
    })?;
    hub.fleet.drive.touch(&session);
    hub.changed();
    Ok(DriveReply::Began { id })
}

/// Sets the model and the effort: live if the Claude can, else with a new start that keeps
/// the conversation, and that only after a yes and while the agent does not work.
pub(crate) async fn set(
    house: &House,
    hub: &Hub,
    agent: &Address,
    ask: SetAsk,
    who: Who<'_>,
) -> Result<DriveReply, DaemonError> {
    let SetAsk { of, tune, sure } = ask;
    check(&tune)?;
    let here = find(hub, &agent.agent)?;
    let name = agent.agent.to_string();
    if let TuneOf::Subagent(id) = &of {
        let running = hub.with(|active| Ok::<_, DaemonError>(active.engine.subagents()))?;
        let all = running.get(&agent.agent);
        if !all.is_some_and(|all| all.iter().any(|one| one.id == *id)) {
            return Err(DriveError::SubagentGone(id.clone()).into());
        }
    }
    let is_live = here.way == DriveWay::Live;
    if !is_live {
        match here.way {
            _ if of != TuneOf::Agent => return Err(DriveError::OnlyLive.into()),
            _ if who.is_guest() => return Err(DriveError::NotThere(name).into()),
            DriveWay::Terminal => return Err(DriveError::OnlyThere(name).into()),
            _ if here.status == AgentStatus::Working => {
                return Err(DriveError::Working(name).into());
            }
            _ if here.status == AgentStatus::Idle && !sure => {
                let lines = vec![
                    format!("{agent} starts again for this. It keeps its conversation."),
                    MODEL_NOTE.into(),
                ];
                return Ok(DriveReply::Restarts { lines });
            }
            _ => {}
        }
    }
    let tunes = hub.with(|active| {
        kept::change(&active.engine, &here.session, |kept| {
            match of {
                TuneOf::Agent => {
                    kept.tunes.agent = tune;
                    kept.by_restart = !is_live;
                }
                TuneOf::Subagents => kept.tunes.subagents = tune,
                TuneOf::Subagent(id) if tune.is_empty() => _ = kept.tunes.each.remove(&id),
                TuneOf::Subagent(id) => _ = kept.tunes.each.insert(id, tune),
            }
            Ok(kept.tunes.clone())
        })
    })?;
    hub.fleet.drive.touch(&here.session);
    if is_live {
        // One that ended just now gets it when it is back.
        hub.fleet.drive.send(&here.session, DriveOrder::Tune(tunes));
    } else if here.status != AgentStatus::Offline {
        again(house, hub, agent, here.session).await?;
    }
    hub.changed();
    Ok(DriveReply::Set)
}

/// Starts it again in its conversation, where it runs.
async fn again(
    house: &House,
    hub: &Hub,
    agent: &Address,
    session: String,
) -> Result<(), DaemonError> {
    if fleet::restart_here(hub, &agent.agent).is_none() {
        return Ok(());
    }
    // No program is around one in the background, so murmur ends and wakes it.
    human::require(hub, Area::Starts)?;
    start::stop(house, hub, agent).await?;
    start::wake(hub, session);
    Ok(())
}

/// For the router of the Human, if its Claude is one here: at once if that one can, and
/// else when its plugin connects. One of an old Claude Code never does, and murmur does not
/// start it again in its conversation: it would come back with the tools of an agent.
pub(crate) fn of_router(hub: &Hub, tune: &Tune) -> Result<(), DaemonError> {
    let set = hub.with(|active| {
        let engine = &active.engine;
        let lead = engine.last_lead().filter(|one| one.machine == engine.id());
        let Some(session) = lead.and_then(|one| engine.session_named(&one.agent)) else {
            return Ok(None);
        };
        let tunes = kept::change(engine, &session, |kept| {
            kept.tunes.agent = tune.clone();
            Ok(kept.tunes.clone())
        })?;
        Ok::<_, DaemonError>(Some((session, tunes)))
    })?;
    if let Some((session, tunes)) = set {
        hub.fleet.drive.touch(&session);
        hub.fleet.drive.send(&session, DriveOrder::Tune(tunes));
        hub.changed();
    }
    Ok(())
}

pub(super) fn check(tune: &Tune) -> Result<(), StartError> {
    tune.model
        .as_deref()
        .map_or(Ok(()), |model| start::check_model(model).map(|_| ()))
}
