//! What the Human sets and looks at.

use murmur_core::Address;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    Author, Change, LimitAsk, LimitKind, LimitOf, LimitRefused, Refused, Reply, Used,
};

use super::{all_reached, used};
use crate::{
    DaemonError, changes,
    clients::By,
    hub::{Hub, now},
};

pub(crate) fn handle(hub: &Hub, ask: LimitAsk, by: &By) -> Result<Reply, DaemonError> {
    let change = match ask {
        LimitAsk::Used => return look(hub),
        LimitAsk::Set { of, limits } => Change::Limit {
            of,
            limits,
            at: now(),
        },
        LimitAsk::GoOn { agent, limit } => {
            let since = since(hub, &agent, limit)?;
            Change::GoOn {
                agent,
                limit,
                since,
            }
        }
        LimitAsk::Seen { rule } => Change::TimedSeen { rule },
    };
    hub.update(|engine| {
        // `guard` asked for the login. This is the one check that also holds for a program
        // which an agent started.
        if by.is_agent {
            return Err(EngineError::from(Refused::Limit(LimitRefused::ByHand)).into());
        }
        let loosens = !matches!(change, Change::TimedSeen { .. });
        changes::check_human(engine, by, loosens)?;
        let change = later(engine, engine.meant(change)?);
        match engine.preview(&change) {
            Err(EngineError::Refused(Refused::ChangeNothing)) => Ok(()),
            _ => Ok::<_, DaemonError>(engine.make_change(Author::Human, change, now())?),
        }
    })?;
    Ok(Reply::Done)
}

/// A limit for all rooms replaces the one that is there, whatever its clock said.
fn later(engine: &Engine, change: Change) -> Change {
    match change {
        Change::Limit {
            of: LimitOf::All,
            limits,
            at,
        } => {
            let held = engine.limits_of_all().map_or(0, |(_, at)| at);
            Change::Limit {
                of: LimitOf::All,
                limits,
                at: at.max(held.saturating_add(1)),
            }
        }
        change => change,
    }
}

/// Since when an agent waits at a limit, as its machine said it.
fn since(hub: &Hub, agent: &Address, limit: LimitKind) -> Result<u64, DaemonError> {
    hub.with(|active| {
        let mut all = all_reached(hub, &active.engine).into_iter();
        let found = all.find(|one| one.agent == *agent && one.reached.limit == limit);
        let found = found.ok_or(Refused::Limit(LimitRefused::NotReached));
        Ok::<_, DaemonError>(found.map_err(EngineError::from)?.reached.since)
    })
}

fn look(hub: &Hub) -> Result<Reply, DaemonError> {
    let machines = hub.with(|active| {
        let engine = &active.engine;
        let own = engine.machines().into_iter();
        let own = own.filter(|(id, _)| engine.is_same_human(*id));
        let facts = own.map(|(id, name)| {
            let used = match id == engine.id() {
                true => Some(used::facts(engine)),
                // What it said last, also while it is away.
                false => hub.fleet.of(id).and_then(|facts| facts.used),
            };
            (name, used)
        });
        Ok::<_, DaemonError>(facts.collect())
    })?;
    Ok(Reply::Used(Used::of(machines)))
}
