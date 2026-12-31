//! The texts that tell agents how to work: the requests about them. What they are
//! and who may write them is the engine's part.

pub(crate) mod help;
pub(crate) mod prompt;
pub(crate) mod spread;
mod writer;

use murmur_core::Address;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    CONTEXT_BUDGET, ContextAsk, ContextInfo, ContextOf, ContextRead, ContextReply, ContextWish,
    EntryId, Reply, Waiting,
};

use crate::{
    DaemonError, changes,
    clients::By,
    house::House,
    hub::{Active, Hub, now},
};

/// In units. All texts together are never longer.
const WHOLE: usize = 60_000;

pub(crate) async fn handle(
    house: &House,
    hub: &Hub,
    ask: ContextAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    let reply = match ask {
        ContextAsk::Show { of } => ContextReply::Text(hub.with(|active| show(&active.engine, of))?),
        ContextAsk::AsRead { agent, whole } => {
            ContextReply::Read(hub.with(|active| as_read(active, &agent, whole))?)
        }
        ContextAsk::Proposals => ContextReply::Proposals {
            proposals: hub
                .with(|active| Ok::<_, DaemonError>(active.engine.context_proposals(now())))?,
        },
        ContextAsk::Set {
            from,
            of,
            text,
            over,
        } => {
            let by = changes::sender(from, by);
            let asked = hub.update(|engine| engine.set_context(by, of, text, over, now()))?;
            return waits(hub, asked);
        }
        ContextAsk::Propose {
            from,
            of,
            way,
            text,
            why,
        } => {
            let by = changes::sender(from, by);
            let wish = ContextWish { way, text, why };
            let id = hub.update(|engine| engine.propose_context(by, of, wish, now()))?;
            return waits(hub, Some(id));
        }
        ContextAsk::Help(ask) => ContextReply::Help(help::ask(house, hub, ask, by).await?),
        ContextAsk::StopHelp { id } => {
            hub.fleet.helps.stop(&id);
            return Ok(Reply::Done);
        }
        ask => return change(hub, ask, by),
    };
    Ok(Reply::Context(reply))
}

/// What only a Human does.
fn change(hub: &Hub, ask: ContextAsk, by: &By) -> Result<Reply, DaemonError> {
    let author = changes::author(by);
    hub.update(|engine| match ask {
        ContextAsk::Back { of, version } => {
            engine.put_context_back(author, of, version.as_deref(), now())
        }
        ContextAsk::Accept {
            id,
            over,
            text,
            note,
        } => engine.accept_context(author, id, &over, text, &note, now()),
        ContextAsk::Refuse { id, note } => engine.refuse_context(id, &note, now()),
        ContextAsk::Withdraw { id } => engine.withdraw_context(id, now()),
        ContextAsk::Seen { id } => engine.context_answer_seen(id, now()),
        ContextAsk::Share { agent, shared } => engine.share_context(agent, shared, now()),
        ContextAsk::Subagents { on } => engine.set_subagents_read(author, on, now()),
        // `handle` answers the others.
        _ => Err(EngineError::Internal),
    })?;
    Ok(Reply::Done)
}

/// Says that something only waits for the Human, if it does.
pub(crate) fn waits(hub: &Hub, asked: Option<EntryId>) -> Result<Reply, DaemonError> {
    let Some(id) = asked else {
        return Ok(Reply::Done);
    };
    let proposal = hub.with(|active| active.engine.context_proposal(id))?;
    Ok(Reply::Context(ContextReply::Waits { proposal }))
}

fn show(engine: &Engine, of: ContextOf) -> Result<ContextInfo, EngineError> {
    let mut info = engine.context(of)?;
    if info.may_write && !matches!(info.of, ContextOf::Room) {
        info.notes = notes(engine);
    }
    Ok(info)
}

fn as_read(active: &Active, agent: &Address, whole: bool) -> Result<ContextRead, EngineError> {
    let engine = &active.engine;
    let max = if whole { WHOLE } else { CONTEXT_BUDGET };
    let mut read = engine.context_read(agent, active.room_name(), max, now())?;
    let machine = engine.find_agent(agent)?;
    if engine.has_other_version(machine) {
        read.notes = notes_on(&agent.machine.to_string());
    }
    Ok(read)
}

fn notes_on(machine: &str) -> Vec<String> {
    vec![format!(
        "{machine} has another version of murmur, so its agents may not get these texts yet."
    )]
}

/// Own machines on which a text may not count yet.
fn notes(engine: &Engine) -> Vec<String> {
    let machines = engine.machines().into_iter();
    let own = machines.filter(|(id, _)| engine.is_same_human(*id));
    let behind = own.filter(|(id, _)| engine.has_other_version(*id));
    behind
        .flat_map(|(_, name)| notes_on(name.as_str()))
        .collect()
}

/// What the Human has to answer, and the answers of others that they did not read.
pub(crate) fn waiting(engine: &Engine) -> impl Iterator<Item = (u64, Waiting)> {
    let all = engine.context_proposals(now()).into_iter();
    // One's own proposal waits for somebody else.
    let mine = all.filter(|one| one.is_yours || one.answer.is_some());
    mine.map(|proposal| {
        let since = proposal.answer.as_ref().map_or(proposal.at, |end| end.at);
        (since, Waiting::Context { proposal })
    })
}
