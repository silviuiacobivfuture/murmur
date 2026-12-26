//! Asks this user's other machines which sessions they offer.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use murmur_core::MachineId;
use murmur_net::NetError;
use murmur_proto::{FoundSession, HostMessage, JoinerMessage, Reply};
use tokio::{task::JoinSet, time::timeout};

use crate::{
    DaemonError,
    host::{hear, say},
    hub::{Hub, Net},
    join::{PROBE_TIMEOUT, open},
};

/// The other computer first asks its Tailscale who this one is, and the first
/// packets may take a detour.
const SEARCH_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) async fn find(hub: &Arc<Hub>, net: &Net) -> Result<Reply, DaemonError> {
    let own = net.port().local_address()?;
    let mut probes = JoinSet::new();
    for address in hub.network.candidates().await? {
        if address != own {
            let net = net.clone();
            probes.spawn(async move {
                match timeout(SEARCH_TIMEOUT, describe(&net, address)).await {
                    Ok(Ok(sessions)) => Ok(sessions),
                    Ok(Err(DaemonError::NotOffered)) => Ok(Vec::new()),
                    _ => Err(address),
                }
            });
        }
    }
    let (mut sessions, mut silent) = (Vec::new(), Vec::new());
    for answer in probes.join_all().await {
        match answer {
            Ok(session) => sessions.extend(session),
            Err(address) => silent.push(address),
        }
    }
    sessions.sort_by(|a, b| (&a.name, &a.machine).cmp(&(&b.name, &b.machine)));
    silent.sort();
    Ok(Reply::Sessions { sessions, silent })
}

/// The sessions that a machine offers.
pub(crate) async fn describe(
    net: &Net,
    address: SocketAddr,
) -> Result<Vec<FoundSession>, DaemonError> {
    let found = |(id, name, machine)| FoundSession {
        id,
        name,
        machine,
        address,
    };
    match ask(net, address, &JoinerMessage::DescribeAll).await {
        Ok(HostMessage::Offers(offers)) if !offers.is_empty() => {
            return Ok(offers.into_iter().map(found).collect());
        }
        Ok(HostMessage::Offers(_)) => return Err(DaemonError::NotOffered),
        // A version that knows of one session does not understand the question.
        Err(error @ DaemonError::Net(NetError::Unreachable)) => return Err(error),
        _ => {}
    }
    match ask(net, address, &JoinerMessage::Describe).await? {
        HostMessage::Offer {
            session,
            name,
            machine,
        } => Ok(vec![found((session, name, machine))]),
        _ => Err(DaemonError::NotOffered),
    }
}

async fn ask(
    net: &Net,
    address: SocketAddr,
    question: &JoinerMessage,
) -> Result<HostMessage, DaemonError> {
    let peer = net.connect_to_pair(address, None).await?;
    let (mut send, mut receive) = open(&peer).await?;
    say(&mut send, question).await?;
    let answer = hear(&mut receive).await;
    peer.connection.close(0_u32.into(), b"");
    answer
}

/// Finds out which machine is at an address, whether or not it has a session.
pub(crate) async fn identify(
    net: &Net,
    address: SocketAddr,
    session: Option<&[u8; 16]>,
) -> Option<MachineId> {
    let peer = timeout(PROBE_TIMEOUT, net.connect_to_pair(address, session)).await;
    let peer = peer.ok()?.ok()?;
    peer.connection.close(0_u32.into(), b"");
    Some(peer.id)
}
