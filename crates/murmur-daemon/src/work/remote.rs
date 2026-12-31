//! Asks the machine of an agent for its work, over `PeerAsk::Work`. Machines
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

pub(super) async fn ask(
    hub: &Hub,
    machine: MachineId,
    agent: &Address,
    ask: &PeerWork,
) -> Result<PeerWorkReply, DaemonError> {
    match exchange(hub, (machine, &agent.machine), ask).await? {
        WorkAnswer::Given(reply) => {
            serde_json::from_str(&reply).map_err(|_| NetError::Incompatible.into())
        }
        WorkAnswer::Refused(WorkRefusal::Unknown) => {
            Err(EngineError::UnknownAgent(agent.clone()).into())
        }
        WorkAnswer::Refused(WorkRefusal::PinNeeded) => Err(WorkError::PinNeeded.into()),
        WorkAnswer::Refused(WorkRefusal::Busy) => Err(WorkError::Busy.into()),
    }
}

/// Asks a machine for anything that `PeerWork` has.
pub(crate) async fn exchange(
    hub: &Hub,
    (machine, name): (MachineId, &Label),
    ask: &PeerWork,
) -> Result<WorkAnswer, DaemonError> {
    versions::require_same(hub, machine)?;
    let away = || DaemonError::from(WorkError::Away(name.clone()));
    let peer = lock(&hub.links).get(&machine).map(|link| link.peer.clone());
    let peer = peer.ok_or_else(away)?;
    let protocol = link::protocol(hub, &peer).await.map_err(|_| away())?;
    if protocol < WORK_PROTOCOL {
        return Err(WorkError::Outdated(name.clone()).into());
    }
    let ask = serde_json::to_string(ask).map_err(|_| EngineError::Internal)?;
    let exchange = async {
        let (mut send, mut receive) = peer.connection.open_bi().await.map_err(NetError::from)?;
        say(&mut send, &PeerAsk::Work(ask)).await?;
        let _ = send.finish();
        hear::<WorkAnswer>(&mut receive).await
    };
    let answer = timeout(PATIENCE, exchange).await.map_err(|_| away())?;
    answer.map_err(|_| away())
}
