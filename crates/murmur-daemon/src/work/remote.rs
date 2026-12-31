//! Asks another machine about an agent or about itself, over `PeerAsk::Work`. Machines
//! below `WORK_PROTOCOL` are too old for it.

use std::time::Duration;

use murmur_core::{Address, Label, MachineId};
use murmur_engine::EngineError;
use murmur_net::NetError;
use murmur_proto::{
    PeerAsk, PeerWork, PeerWorkReply, WORK_PROTOCOL, WORK_WAIT_MILLIS, WorkAnswer, WorkRefusal,
};
use tokio::time::timeout;

use crate::{
    DaemonError, WorkError,
    host::{hear, say},
    hub::{Hub, lock},
    link, versions,
};

/// Longer than the other machine may wait for something new, and shorter than
/// the page waits for an answer.
const PATIENCE: Duration = Duration::from_millis(WORK_WAIT_MILLIS as u64 + 15_000);

/// Why there was no answer.
pub(crate) enum Silence {
    Away,
    Outdated,
    Other(DaemonError),
}

impl From<DaemonError> for Silence {
    fn from(error: DaemonError) -> Self {
        Self::Other(error)
    }
}

/// One question to another machine, and its answer.
pub(crate) async fn exchange(
    hub: &Hub,
    machine: MachineId,
    ask: &PeerWork,
) -> Result<WorkAnswer, Silence> {
    exchange_within(hub, machine, ask, PATIENCE).await
}

async fn exchange_within(
    hub: &Hub,
    machine: MachineId,
    ask: &PeerWork,
    patience: Duration,
) -> Result<WorkAnswer, Silence> {
    versions::require_same(hub, machine)?;
    let peer = lock(&hub.links).get(&machine).map(|link| link.peer.clone());
    let peer = peer.ok_or(Silence::Away)?;
    let protocol = link::protocol(hub, &peer).await;
    if protocol.map_err(|_| Silence::Away)? < WORK_PROTOCOL {
        return Err(Silence::Outdated);
    }
    let ask = serde_json::to_string(ask).map_err(|_| DaemonError::from(EngineError::Internal))?;
    let exchange = async {
        let (mut send, mut receive) = peer.connection.open_bi().await.map_err(NetError::from)?;
        say(&mut send, &PeerAsk::Work(ask)).await?;
        let _ = send.finish();
        hear::<WorkAnswer>(&mut receive).await
    };
    let answer = timeout(patience, exchange).await;
    answer
        .map_err(|_| Silence::Away)?
        .map_err(|_| Silence::Away)
}

/// Asks the machine of an agent about it.
pub(super) async fn ask(
    hub: &Hub,
    machine: MachineId,
    agent: &Address,
    ask: &PeerWork,
) -> Result<PeerWorkReply, DaemonError> {
    let answer = exchange(hub, machine, ask).await;
    let reply = read(answer, &agent.machine)?;
    reply.ok_or_else(|| EngineError::UnknownAgent(agent.clone()).into())
}

/// Asks a machine for something that is not about one agent.
pub(crate) async fn ask_machine(
    hub: &Hub,
    machine: MachineId,
    name: &Label,
    ask: &PeerWork,
    patience: Duration,
) -> Result<PeerWorkReply, DaemonError> {
    let answer = exchange_within(hub, machine, ask, patience).await;
    Ok(read(answer, name)?.ok_or_else(|| WorkError::Away(name.clone()))?)
}

/// `None` if the machine does not want to say why it refuses.
fn read(
    answer: Result<WorkAnswer, Silence>,
    name: &Label,
) -> Result<Option<PeerWorkReply>, DaemonError> {
    let answer = answer.map_err(|silence| match silence {
        Silence::Away => WorkError::Away(name.clone()).into(),
        Silence::Outdated => WorkError::Outdated(name.clone()).into(),
        Silence::Other(error) => error,
    })?;
    match answer {
        WorkAnswer::Given(reply) => {
            let reply = serde_json::from_str(&reply);
            reply.map(Some).map_err(|_| NetError::Incompatible.into())
        }
        WorkAnswer::Refused(WorkRefusal::Unknown) => Ok(None),
        WorkAnswer::Refused(WorkRefusal::PinNeeded) => Err(WorkError::PinNeeded.into()),
        WorkAnswer::Refused(WorkRefusal::Busy) => Err(WorkError::Busy.into()),
    }
}
