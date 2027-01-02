//! Reading the log of this machine and of the others of the same Human. Nothing is asked
//! through rooms, so neither guests nor other people get any of it.

use std::{sync::Arc, time::Duration};

use murmur_core::{Label, MachineId};
use murmur_engine::EngineError;
use murmur_net::NetError;
use murmur_proto::{
    Failure, LogAsk, LogRecord, LogWanted, MachineLog, PeerAnswer, PeerAsked, PeerOwn,
    PeerOwnAnswer, Reply,
};
use tokio::{task::JoinSet, time::timeout};

use super::{agents, events};
use crate::{
    DaemonError,
    clients::By,
    house::House,
    hub::{Hub, lock},
    human::{self, Unheard},
    vitals,
};

/// A machine that does not answer must not hold up the others.
const PATIENCE: Duration = Duration::from_secs(10);
/// Two clocks are never the same, and the way between them takes time.
const SAME_CLOCK: i64 = 2000;

pub(crate) async fn reply(house: &House, ask: LogAsk, by: &By) -> Result<Reply, DaemonError> {
    let (machines, wanted, reader) = match ask {
        LogAsk::Read {
            machines, wanted, ..
        } => (machines, wanted, None),
        LogAsk::ByAgent {
            claude_session,
            machines,
            wanted,
        } => {
            let who = agents::reader(house, &claude_session, by)?;
            (machines, wanted, Some(who))
        }
        LogAsk::SetAgents { allowed } => {
            agents::set(house, allowed)?;
            return Ok(Reply::Done);
        }
        LogAsk::Reaches { claude_session } => {
            if let Some(session) = claude_session {
                let who = agents::reader(house, &session, by)?;
                agents::note(house, format!("{who} read how the machines are"));
            }
            return vitals::table(house);
        }
        LogAsk::Why { machine } => return vitals::why(house, &machine).map(Reply::WhyGone),
        LogAsk::Look { day } => return vitals::look(house, day).map(Reply::LogLook),
        // The connection itself keeps that, see `clients::seat`.
        LogAsk::Open { .. } | LogAsk::Close => return Err(EngineError::Internal.into()),
        LogAsk::NotShown { failure } => {
            events::not_shown(house, "A pop-up was not shown", &failure);
            crate::machine::notices(house, false);
            return Ok(Reply::Done);
        }
        LogAsk::CanShow => {
            crate::machine::notices(house, true);
            return Ok(Reply::Done);
        }
        LogAsk::Clipboard(used) => {
            events::clipboard(house, &used);
            if used.untold.is_some() {
                crate::machine::notices(house, false);
            }
            return Ok(Reply::Done);
        }
    };
    let group = house.own.group();
    // Without a password there is no group, and nobody else to ask.
    let hub = group.unwrap_or_else(|| house.first().hub.clone());
    let all = own(&hub)?;
    for name in &machines {
        if !all.iter().any(|(_, known)| known == name) {
            return Err(EngineError::UnknownMachine(name.clone()).into());
        }
    }
    if let Some(who) = &reader {
        let of = match machines.as_slice() {
            [] => "all machines".into(),
            some => some
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
        };
        agents::note(house, format!("{who} read the log of {of}"));
    }
    let by_agent = reader.is_some();
    let mut asked = JoinSet::new();
    for (id, name) in all {
        if machines.is_empty() || machines.contains(&name) {
            let (hub, wanted) = (hub.clone(), wanted.clone());
            asked.spawn(async move { of(&hub, id, name, wanted, by_agent).await });
        }
    }
    let mut machines = asked.join_all().await;
    machines.sort_by(|one, other| one.machine.cmp(&other.machine));
    Ok(Reply::Log { machines })
}

fn own(hub: &Hub) -> Result<Vec<(MachineId, Label)>, DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        let mut all = engine.machines();
        all.retain(|(id, _)| engine.is_same_human(*id));
        Ok::<_, DaemonError>(all)
    })
}

async fn of(
    hub: &Arc<Hub>,
    id: MachineId,
    machine: Label,
    wanted: LogWanted,
    by_agent: bool,
) -> MachineLog {
    let ahead = ahead(hub, id);
    let wanted = by_its_clock(wanted, ahead);
    let found = match id == hub.key.id() {
        true => hub.fleet.journal.read(wanted.clone()),
        false => far(hub, id, wanted.clone(), by_agent).await,
    };
    let (records, why) = match found {
        Ok(mut records) => {
            // An older murmur does not know of `until`.
            records.retain(|one| wanted.until == 0 || one.at <= wanted.until);
            (records, None)
        }
        Err(error) => {
            let why = Failure::from(&error.about(Some(machine.clone())));
            let kept = hub.fleet.journal.copies.read(id, &wanted);
            (kept.unwrap_or_default(), Some(why))
        }
    };
    MachineLog {
        machine,
        records,
        ahead,
        why,
    }
}

/// The times of a question are by the clock here, and those of the records are not.
fn by_its_clock(mut wanted: LogWanted, ahead: i64) -> LogWanted {
    for time in [&mut wanted.since, &mut wanted.until] {
        if *time > 0 {
            *time = time.saturating_add_signed(ahead);
        }
    }
    wanted
}

async fn far(
    hub: &Hub,
    id: MachineId,
    wanted: LogWanted,
    by_agent: bool,
) -> Result<Vec<LogRecord>, DaemonError> {
    let asked = PeerAsked::Own(match by_agent {
        true => PeerOwn::AgentLog(wanted),
        false => PeerOwn::Log(wanted),
    });
    let answer = timeout(PATIENCE, human::ask(hub, id, &asked, None)).await;
    let answer = answer.unwrap_or(Err(Unheard::Away));
    match answer.map_err(|error| error.or_away(NetError::Unreachable))? {
        PeerAnswer::Own(PeerOwnAnswer::Log(records)) => Ok(records),
        _ => Err(NetError::Incompatible.into()),
    }
}

fn ahead(hub: &Hub, id: MachineId) -> i64 {
    let links = lock(&hub.links);
    let ahead = links.get(&id).and_then(|link| link.ahead());
    ahead.filter(|it| it.abs() > SAME_CLOCK).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_times_of_a_question_follow_the_clock_of_the_other_machine() {
        let asked = LogWanted {
            since: 10_000,
            until: 20_000,
            ..LogWanted::default()
        };
        let there = by_its_clock(asked, -4_000);
        assert_eq!((there.since, there.until), (6_000, 16_000));
        let open = by_its_clock(LogWanted::default(), 4_000);
        assert_eq!((open.since, open.until), (0, 0), "no limit stays none");
    }
}
