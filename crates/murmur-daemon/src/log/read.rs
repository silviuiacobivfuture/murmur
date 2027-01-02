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

use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock},
    human::{self, Unheard},
};

/// A machine that does not answer must not hold up the others.
const PATIENCE: Duration = Duration::from_secs(10);
/// Two clocks are never the same, and the way between them takes time.
const SAME_CLOCK: i64 = 2000;

pub(crate) async fn reply(house: &House, ask: LogAsk) -> Result<Reply, DaemonError> {
    let LogAsk::Read { machines, wanted } = ask;
    let group = house.own.group();
    // Without a password there is no group, and nobody else to ask.
    let hub = group.unwrap_or_else(|| house.first().hub.clone());
    let all = own(&hub)?;
    for name in &machines {
        if !all.iter().any(|(_, known)| known == name) {
            return Err(EngineError::UnknownMachine(name.clone()).into());
        }
    }
    let mut asked = JoinSet::new();
    for (id, name) in all {
        if machines.is_empty() || machines.contains(&name) {
            let (hub, wanted) = (hub.clone(), wanted.clone());
            asked.spawn(async move { of(&hub, id, name, wanted).await });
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

async fn of(hub: &Arc<Hub>, id: MachineId, machine: Label, wanted: LogWanted) -> MachineLog {
    let found = match id == hub.key.id() {
        true => hub.fleet.journal.read(wanted.clone()),
        false => far(hub, id, wanted.clone()).await,
    };
    let (records, why) = match found {
        Ok(records) => (records, None),
        Err(error) => {
            let why = Failure::from(&error.about(Some(machine.clone())));
            let kept = hub.fleet.journal.copies.read(id, &wanted);
            (kept.unwrap_or_default(), Some(why))
        }
    };
    MachineLog {
        machine,
        records,
        ahead: ahead(hub, id),
        why,
    }
}

async fn far(hub: &Hub, id: MachineId, wanted: LogWanted) -> Result<Vec<LogRecord>, DaemonError> {
    let asked = PeerAsked::Own(PeerOwn::Log(wanted));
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
