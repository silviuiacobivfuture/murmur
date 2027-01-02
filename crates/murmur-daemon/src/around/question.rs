//! One question to a machine on the net, and its answer.

use std::net::SocketAddr;

use murmur_core::MachineId;
use murmur_engine::EngineError;
use murmur_net::NetError;
use murmur_proto::{HostMessage, JoinerMessage, NetAnswer, NetQuestion};
use tokio::time::timeout;

use crate::{
    DaemonError,
    find::SEARCH_TIMEOUT,
    host::{hear, say},
    hub::Net,
    join::open,
};

/// Nothing is sent before the other machine has shown that it is the expected one.
pub(super) async fn question(
    net: &Net,
    (address, expected): (SocketAddr, Option<MachineId>),
    question: &NetQuestion,
) -> Result<(MachineId, NetAnswer), DaemonError> {
    let asked = async {
        let peer = net.connect_to_pair(address, None).await?;
        if expected.is_some_and(|expected| expected != peer.id) {
            return Err(NetError::WrongMachine.into());
        }
        let text = serde_json::to_string(question).map_err(|_| EngineError::Internal)?;
        let (mut send, mut receive) = open(&peer).await?;
        say(&mut send, &JoinerMessage::Net(text)).await?;
        let answer = hear(&mut receive).await;
        peer.connection.close(0_u32.into(), b"");
        let said = match answer? {
            HostMessage::Net(text) => {
                serde_json::from_str(&text).map_err(|_| NetError::Incompatible)?
            }
            // It shows nothing, or nothing any more.
            _ => NetAnswer::Gone,
        };
        Ok::<_, DaemonError>((peer.id, said))
    };
    let answer = timeout(SEARCH_TIMEOUT, asked).await;
    answer.map_err(|_| NetError::Unreachable)?
}
